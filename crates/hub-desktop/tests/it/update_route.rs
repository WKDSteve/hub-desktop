//! Updates over HTTP, with a session and a runner that stands in for git, gh and the downloaded build: what is run
//! for a web variant and for a native build (never PowerShell or a script), what is refused (a dirty clone, another
//! branch, the workstation, a file that does not match its sums), that "update all" goes on after a failure, and
//! that the runner of the program collects the output, the exit code and ends a step whose time is up together
//! with what it started. The hub itself: the same checks, and its install handed to a process apart from the hub.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use appkit_core::authn::{ManualClock, Secret, CODE_BYTES, TOKEN_BYTES};
use appkit_core::child::Leftovers;
use appkit_hub::{Limits, RunningServer};
use appkit_testkit::wire::{request, Reply};
use hub_desktop::auto_host::{Choice, Desk, SystemHost};
use hub_desktop::auto_update::{self, Report};
use hub_desktop::channel::Channel;
use hub_desktop::detect::Detector;
use hub_desktop::launch::{Browser, LaunchConfig, Launcher};
use hub_desktop::machine::Role;
use hub_desktop::monitor::Monitor;
use hub_desktop::prefs::Prefs;
use hub_desktop::server::{self, ServerConfig};
use hub_desktop::sums;
use hub_desktop::ui::UiFiles;
use hub_desktop::update::{
    Ran, Runner, SelfBuild, Step, SystemRunner, Tools, UpdateConfig, Updater,
};
use serde_json::Value;

use crate::common;
use common::*;

/// What the fake programs answer: by the program (`git`, `gh`, or `build`: the file of the release) and the first
/// argument.
type Answer = dyn Fn(&str, &Step) -> Ran + Send + Sync;

struct FakeRunner {
    tools: Tools,
    answer: Box<Answer>,
    /// Every step, as `<program> <args...>`.
    seen: Mutex<Vec<String>>,
    /// Every step as it was asked for.
    steps: Mutex<Vec<Step>>,
    /// Closed: a pull says a line and then waits until it is open again.
    gate: std::sync::atomic::AtomicBool,
    /// Every step started apart from the hub (`start_apart`).
    apart: Mutex<Vec<Step>>,
    /// Set: a start apart fails, as a program that cannot be started.
    apart_fails: std::sync::atomic::AtomicBool,
}

impl FakeRunner {
    fn name(&self, program: &Path) -> &'static str {
        if Some(program) == self.tools.git.as_deref() {
            "git"
        } else if Some(program) == self.tools.gh.as_deref() {
            "gh"
        } else {
            "build"
        }
    }
}

impl Runner for FakeRunner {
    fn run(&self, step: &Step, _timeout: Duration) -> Result<Ran, String> {
        let name = self.name(&step.program);
        let args: Vec<String> = step
            .args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        self.seen
            .lock()
            .unwrap()
            .push(format!("{name} {}", args.join(" ")));
        self.steps.lock().unwrap().push(step.clone());
        Ok((self.answer)(name, step))
    }

    fn run_lines(
        &self,
        step: &Step,
        timeout: Duration,
        on_line: &(dyn Fn(String) + Send + Sync),
    ) -> Result<Ran, String> {
        if arg(step, 0) == "pull" {
            on_line("said while it runs".to_owned());
            while !self.gate.load(std::sync::atomic::Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        let ran = self.run(step, timeout)?;
        for line in &ran.lines {
            on_line(line.clone());
        }
        Ok(ran)
    }

    fn start_apart(&self, step: &Step) -> Result<(), String> {
        if self.apart_fails.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(format!("could not start {}", step.program.display()));
        }
        self.apart.lock().unwrap().push(step.clone());
        Ok(())
    }
}

fn ok(lines: &[&str]) -> Ran {
    Ran {
        code: Some(0),
        lines: lines.iter().map(|l| (*l).to_owned()).collect(),
        timed_out: false,
    }
}

fn fail(lines: &[&str]) -> Ran {
    Ran {
        code: Some(1),
        lines: lines.iter().map(|l| (*l).to_owned()).collect(),
        timed_out: false,
    }
}

/// A step whose time was up (what `SystemRunner` gives then).
fn timed_out() -> Ran {
    Ran {
        code: None,
        lines: vec!["(ended: the step took too long)".to_owned()],
        timed_out: true,
    }
}

fn arg(step: &Step, i: usize) -> String {
    step.args
        .get(i)
        .map(|a| a.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The answers of a clean clone on `main` whose pull brings a new commit (`moved`) or none.
fn clean_git(name: &str, step: &Step, moved: bool, heads: &Mutex<u32>) -> Option<Ran> {
    if name != "git" {
        return None;
    }
    Some(match arg(step, 0).as_str() {
        "symbolic-ref" => ok(&["main"]),
        "status" => ok(&[]),
        "rev-parse" => {
            let mut n = heads.lock().unwrap();
            *n += 1;
            if moved && *n > 1 {
                ok(&["bbbbbbb"])
            } else {
                ok(&["aaaaaaa"])
            }
        }
        "pull" => ok(&["Fast-forward"]),
        _ => fail(&["unexpected"]),
    })
}

struct Hub {
    server: RunningServer,
    token: String,
    machine: Machine,
    runner: Arc<FakeRunner>,
    /// The choice about updates without a click, in a folder of the test.
    desk: Arc<Desk>,
    /// What the rounds of this hub look and act through (it keeps what GitHub said from round to round).
    host: Arc<SystemHost>,
}

struct Setup {
    role: Role,
    /// The program of tasks is installed (the fake program).
    tasks_native: bool,
    /// The clone of tasks-web with its page and sums.
    tasks_web: bool,
    extra_env: Vec<(&'static str, String)>,
    /// `update.require_attestation` of `config.json`.
    require_attestation: bool,
    /// The release the hub is a build of (a rolling build unless a test says otherwise), and its version.
    channel: Channel,
    version: &'static str,
    /// The commit the hub was built from.
    build: Option<&'static str>,
    /// The releases of the hub may be asked for (a hub of a person; off in a hub of a test).
    ask_releases: bool,
    /// The hub was installed with `--no-path`.
    no_path: bool,
    /// How long a handed-over hub may stay before the install counts as failed.
    hand_over_wait: std::time::Duration,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            role: Role::Private,
            tasks_native: false,
            tasks_web: true,
            extra_env: Vec::new(),
            require_attestation: false,
            channel: Channel::Rolling,
            version: "0.1.0",
            build: None,
            ask_releases: true,
            no_path: false,
            hand_over_wait: std::time::Duration::from_secs(120),
        }
    }
}

const PAGE: &[u8] = b"<!doctype html><title>tasks</title>";

impl Hub {
    async fn new(name: &str, setup: Setup, answer: Box<Answer>) -> Self {
        let machine = Machine::new(name);
        let vault = machine.path("vault");
        std::fs::create_dir_all(&vault).unwrap();
        if setup.tasks_native {
            machine.tasks_program();
        }
        if setup.tasks_web {
            let dir = machine.path("Repos/tasks-web");
            std::fs::create_dir_all(dir.join(".git")).unwrap();
            std::fs::write(dir.join("tasks.html"), PAGE).unwrap();
            std::fs::write(
                dir.join("SHA256SUMS"),
                format!("{}  tasks.html\n", sums::hex_of(PAGE)),
            )
            .unwrap();
        }
        let tools = Tools {
            git: Some(machine.touch("tools/git.exe")),
            gh: Some(machine.touch("tools/gh.exe")),
        };
        let mut env = vec![("TASKS_VAULT", vault.display().to_string())];
        env.extend(setup.extra_env.iter().map(|(k, v)| (*k, v.clone())));
        let detector = Arc::new(Detector::with_ttl(
            machine.env(&env),
            Some(machine.path("Repos")),
            Duration::ZERO,
        ));
        let launcher = Arc::new(Launcher::new(
            Arc::clone(&detector),
            LaunchConfig::new(None, Browser::Log(machine.path("browser.log"))),
        ));
        let runner = Arc::new(FakeRunner {
            tools: tools.clone(),
            gate: std::sync::atomic::AtomicBool::new(true),
            apart: Mutex::new(Vec::new()),
            apart_fails: std::sync::atomic::AtomicBool::new(false),
            answer,
            seen: Mutex::new(Vec::new()),
            steps: Mutex::new(Vec::new()),
        });
        let desk = Arc::new(Desk::new(Some(machine.path("state/appkit-family"))));
        let updater = Arc::new(
            Updater::new(
                Arc::clone(&detector),
                Arc::clone(&launcher),
                UpdateConfig::new(setup.role, tools, Some(machine.path("cfg-hub/updates")))
                    .requiring_attestation(setup.require_attestation)
                    .without_path(setup.no_path)
                    .handing_over_within(setup.hand_over_wait)
                    .asking_releases(setup.ask_releases)
                    .for_hub(SelfBuild {
                        channel: setup.channel,
                        version: setup.version.to_owned(),
                        build: setup.build.map(str::to_owned),
                    }),
                Arc::clone(&runner) as Arc<dyn Runner>,
            )
            .with_desk(Arc::clone(&desk)),
        );
        let control = Secret::generate(TOKEN_BYTES).unwrap();
        let server = server::start(ServerConfig {
            addr: "127.0.0.1:0".parse().unwrap(),
            limits: Limits::default(),
            clock: Arc::new(ManualClock::new()),
            pairing_ttl: Duration::from_secs(60),
            control_secret: control.clone(),
            instance: Secret::generate(CODE_BYTES).unwrap(),
            ui: Arc::new(UiFiles::none()),
            detector: Arc::clone(&detector),
            launcher,
            prefs: Arc::new(Prefs::new(
                Some(machine.path("cfg-hub")),
                Arc::clone(&detector),
            )),
            monitor: Arc::new(Monitor::new(None)),
            updater: Arc::clone(&updater),
            ci: Arc::new(hub_desktop::ciwatch::Watcher::off("a test")),
            releases: hub_desktop::releases::Releases::Github,
        })
        .await
        .unwrap();
        let token = session(&server, &control.to_hex()).await;
        Self {
            server,
            token,
            machine,
            runner,
            host: Arc::new(SystemHost::new(
                updater,
                detector,
                Arc::clone(&desk),
                tokio::runtime::Handle::current(),
            )),
            desk,
        }
    }

    /// One round of the updates without a click, as the loop of the hub runs it: on a thread that may block,
    /// with the detection and the updater of this hub.
    async fn round(&self) -> Report {
        let host = Arc::clone(&self.host);
        let dir = self.desk.dir().unwrap().to_path_buf();
        tokio::task::spawn_blocking(move || auto_update::round(&dir, host.as_ref()))
            .await
            .unwrap()
    }

    async fn get(&self, path: &str) -> Reply {
        let (host, _, auth) = self.headers();
        send(
            self.server.addr(),
            request(
                "GET",
                path,
                &[("Host", host.as_str()), ("Authorization", auth.as_str())],
                b"",
            ),
        )
        .await
    }

    /// How often a step that starts with `what` ran.
    fn count(&self, what: &str) -> usize {
        self.seen().iter().filter(|s| s.starts_with(what)).count()
    }

    fn headers(&self) -> (String, String, String) {
        let host = format!("127.0.0.1:{}", self.server.addr().port());
        let origin = format!("http://{host}");
        let auth = format!("Bearer {}", self.token);
        (host, origin, auth)
    }

    async fn post(&self, path: &str, body: &str) -> Reply {
        let (host, origin, auth) = self.headers();
        let length = body.len().to_string();
        send(
            self.server.addr(),
            request(
                "POST",
                path,
                &[
                    ("Host", host.as_str()),
                    ("Origin", origin.as_str()),
                    ("Authorization", auth.as_str()),
                    ("Content-Type", "application/json"),
                    ("Content-Length", length.as_str()),
                ],
                body.as_bytes(),
            ),
        )
        .await
    }

    async fn updates(&self) -> Value {
        let (host, _, auth) = self.headers();
        let reply = send(
            self.server.addr(),
            request(
                "GET",
                "/api/hub/updates",
                &[("Host", host.as_str()), ("Authorization", auth.as_str())],
                b"",
            ),
        )
        .await;
        assert_eq!(reply.status, 200, "{reply:?}");
        reply.json()
    }

    async fn of(&self, id: &str) -> Value {
        let doc = self.updates().await;
        doc["apps"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["id"] == id)
            .cloned()
            .unwrap_or(Value::Null)
    }

    /// The job of `id` once it is no longer queued or running.
    async fn finished(&self, id: &str) -> Value {
        let end = std::time::Instant::now() + Duration::from_secs(15);
        loop {
            let app = self.of(id).await;
            let state = app["job"]["state"].as_str().unwrap_or("").to_owned();
            if !state.is_empty() && state != "queued" && state != "running" {
                return app["job"].clone();
            }
            assert!(std::time::Instant::now() < end, "{id}: {app}");
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    }

    /// The update of the hub itself once it is no longer queued or running.
    async fn self_finished(&self) -> Value {
        let end = std::time::Instant::now() + Duration::from_secs(15);
        loop {
            let doc = self.updates().await;
            let state = doc["hub"]["job"]["state"].as_str().unwrap_or("").to_owned();
            if !state.is_empty() && state != "queued" && state != "running" {
                return doc["hub"]["job"].clone();
            }
            assert!(std::time::Instant::now() < end, "{doc}");
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    }

    /// The steps started apart from the hub, as `<args...>`, with the name of their program's file.
    fn apart(&self) -> Vec<(String, String)> {
        let steps = self.runner.apart.lock().unwrap();
        steps
            .iter()
            .map(|s| {
                let file = s
                    .program
                    .file_name()
                    .map(|f| f.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let args: Vec<String> = s
                    .args
                    .iter()
                    .map(|a| a.to_string_lossy().into_owned())
                    .collect();
                (file, args.join(" "))
            })
            .collect()
    }

    /// The download folders of updates of the hub itself that are still there.
    fn self_folders(&self) -> Vec<PathBuf> {
        std::fs::read_dir(self.machine.path("cfg-hub/updates"))
            .map(|d| {
                d.flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.file_name()
                            .is_some_and(|n| n.to_string_lossy().starts_with("hub-desktop-"))
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn seen(&self) -> Vec<String> {
        self.runner.seen.lock().unwrap().clone()
    }

    /// The program of every step, as a path of the machine.
    fn programs(&self) -> Vec<String> {
        let steps = self.runner.steps.lock().unwrap();
        steps
            .iter()
            .map(|s| s.program.display().to_string())
            .collect()
    }

    fn leftovers(&self) -> Vec<Leftovers> {
        let steps = self.runner.steps.lock().unwrap();
        steps.iter().map(|s| s.leftovers).collect()
    }
}

fn part<'a>(job: &'a Value, which: &str) -> &'a Value {
    job["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["part"] == which)
        .unwrap_or(&Value::Null)
}

#[tokio::test]
async fn a_clean_clone_on_main_is_pulled_fast_forward_and_its_page_checked() {
    let heads = Mutex::new(0);
    let hub = Hub::new(
        "hub-update-web",
        Setup::default(),
        Box::new(move |name, step| {
            clean_git(name, step, true, &heads).unwrap_or_else(|| fail(&[]))
        }),
    )
    .await;
    assert_eq!(hub.of("tasks").await["web"], "ready");
    // The body is not read: what runs is the catalog's.
    let reply = hub
        .post(
            "/api/hub/apps/tasks/update",
            r#"{"program":"C:/Windows/System32/cmd.exe"}"#,
        )
        .await;
    assert_eq!(reply.status, 200, "{reply:?}");
    assert_eq!(reply.json()["result"], "queued");
    let job = hub.finished("tasks").await;
    assert_eq!(job["state"], "done", "{job}");
    assert_eq!(part(&job, "web")["result"], "updated");
    assert_eq!(job["reload"], true);
    assert_eq!(
        hub.seen(),
        [
            "git symbolic-ref --quiet --short HEAD",
            "git status --porcelain --untracked-files=no",
            "git rev-parse HEAD",
            "git pull --ff-only",
            "git rev-parse HEAD",
        ]
    );
    let lines = job["lines"].as_array().unwrap();
    assert!(
        lines.iter().any(|l| l == "tasks.html: matches SHA256SUMS."),
        "{job}"
    );
    hub.server.shutdown().await;
}

#[tokio::test]
async fn the_lines_of_a_step_reach_the_job_while_the_step_runs() {
    let heads = Mutex::new(0);
    let hub = Hub::new(
        "hub-update-live",
        Setup::default(),
        Box::new(move |name, step| {
            clean_git(name, step, true, &heads).unwrap_or_else(|| fail(&[]))
        }),
    )
    .await;
    hub.runner
        .gate
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let reply = hub.post("/api/hub/apps/tasks/update", "{}").await;
    assert_eq!(reply.status, 200, "{reply:?}");
    let end = std::time::Instant::now() + Duration::from_secs(15);
    loop {
        let job = hub.of("tasks").await["job"].clone();
        let lines = job["lines"].to_string();
        if lines.contains("said while it runs") {
            assert_eq!(job["state"], "running", "{job}");
            break;
        }
        assert!(std::time::Instant::now() < end, "{job}");
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    hub.runner
        .gate
        .store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(hub.finished("tasks").await["state"], "done");
}

#[tokio::test]
async fn a_clone_without_a_new_commit_is_up_to_date_and_the_page_needs_no_reload() {
    let heads = Mutex::new(0);
    let hub = Hub::new(
        "hub-update-web-same",
        Setup::default(),
        Box::new(move |name, step| {
            clean_git(name, step, false, &heads).unwrap_or_else(|| fail(&[]))
        }),
    )
    .await;
    hub.post("/api/hub/apps/tasks/update", "{}").await;
    let job = hub.finished("tasks").await;
    assert_eq!(part(&job, "web")["result"], "up_to_date", "{job}");
    assert_eq!(job["reload"], false);
    hub.server.shutdown().await;
}

#[tokio::test]
async fn a_dirty_clone_or_one_on_another_branch_is_not_touched() {
    for (name, branch, status, code) in [
        ("hub-update-dirty", "main", " M tasks.html", "dirty"),
        ("hub-update-branch", "feature", "", "not_on_main"),
    ] {
        let hub = Hub::new(
            name,
            Setup::default(),
            Box::new(move |_, step| match arg(step, 0).as_str() {
                "symbolic-ref" => ok(&[branch]),
                "status" => ok(&[status]),
                _ => ok(&[]),
            }),
        )
        .await;
        hub.post("/api/hub/apps/tasks/update", "{}").await;
        let job = hub.finished("tasks").await;
        assert_eq!(job["state"], "failed", "{name}: {job}");
        assert_eq!(part(&job, "web")["result"], code, "{name}");
        assert!(
            hub.seen().iter().all(|s| !s.starts_with("git pull")),
            "{name}: {:?}",
            hub.seen()
        );
        hub.server.shutdown().await;
    }
}

#[tokio::test]
async fn a_pull_that_brings_a_page_that_does_not_match_its_sums_fails() {
    let heads = Mutex::new(0);
    let page = Arc::new(Mutex::new(PathBuf::new()));
    let at = Arc::clone(&page);
    let hub = Hub::new(
        "hub-update-mismatch",
        Setup::default(),
        Box::new(move |name, step| {
            if arg(step, 0) == "pull" {
                std::fs::write(step.cwd.join("tasks.html"), b"changed").unwrap();
                *at.lock().unwrap() = step.cwd.clone();
            }
            clean_git(name, step, true, &heads).unwrap_or_else(|| fail(&[]))
        }),
    )
    .await;
    hub.post("/api/hub/apps/tasks/update", "{}").await;
    let job = hub.finished("tasks").await;
    assert_eq!(part(&job, "web")["result"], "sums_mismatch", "{job}");
    assert_eq!(job["state"], "failed");
    assert!(page.lock().unwrap().ends_with("tasks-web"));
    hub.server.shutdown().await;
}

#[tokio::test]
async fn on_the_workstation_the_native_build_is_left_and_the_clone_is_still_pulled() {
    for (role, code) in [
        (Role::Workstation, "workstation"),
        (Role::Unclear, "role_unclear"),
    ] {
        let heads = Mutex::new(0);
        let hub = Hub::new(
            &format!("hub-update-{code}"),
            Setup {
                role,
                tasks_native: true,
                ..Setup::default()
            },
            Box::new(move |name, step| {
                clean_git(name, step, true, &heads).unwrap_or_else(|| fail(&[]))
            }),
        )
        .await;
        assert_eq!(hub.of("tasks").await["native"], code);
        hub.post("/api/hub/apps/tasks/update", "{}").await;
        let job = hub.finished("tasks").await;
        assert_eq!(job["state"], "done", "{job}");
        assert_eq!(part(&job, "native")["outcome"], "skipped");
        assert_eq!(part(&job, "native")["result"], code);
        assert_eq!(part(&job, "web")["result"], "updated");
        assert!(
            hub.seen().iter().all(|s| s.starts_with("git ")),
            "{:?}",
            hub.seen()
        );
        hub.server.shutdown().await;
    }
}

#[tokio::test]
async fn an_app_with_nothing_to_update_here_is_refused_in_words_and_an_unknown_one_is_not_found() {
    let hub = Hub::new(
        "hub-update-refused",
        Setup {
            role: Role::Workstation,
            tasks_native: true,
            tasks_web: false,
            ..Setup::default()
        },
        Box::new(|_, _| ok(&[])),
    )
    .await;
    for (id, status, code) in [
        ("tasks", 409, "not_updatable"),
        ("rules", 409, "not_updatable"),
        ("nope", 404, "not_found"),
        ("hub", 404, "not_found"),
    ] {
        let reply = hub.post(&format!("/api/hub/apps/{id}/update"), "{}").await;
        assert_eq!(reply.status, status, "{id}: {reply:?}");
        assert_eq!(reply.json()["error"]["code"], code, "{id}");
    }
    let all = hub.post("/api/hub/update-all", "{}").await;
    assert_eq!(all.json()["queued"], 0, "{all:?}");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(hub.seen().is_empty(), "{:?}", hub.seen());
    hub.server.shutdown().await;
}

/// The answers of a release whose files match their sums (or, with `tamper`, a file that does not).
fn release(name: &str, step: &Step, tamper: bool) -> Option<Ran> {
    if name == "gh" && arg(step, 0) == "attestation" {
        return Some(ok(&["Verification succeeded!"]));
    }
    if name == "gh" {
        let dir = PathBuf::from(arg(step, 10));
        let build = b"a build".to_vec();
        let sums = format!("{}  tasks-hub-windows-x86_64.exe\n", sums::hex_of(&build));
        let body: &[u8] = if tamper { b"another build" } else { &build };
        std::fs::write(dir.join("tasks-hub-windows-x86_64.exe"), body).unwrap();
        std::fs::write(dir.join("SHA256SUMS"), sums).unwrap();
        return Some(ok(&["downloaded"]));
    }
    (name == "build").then(|| match arg(step, 0).as_str() {
        "--version" => ok(&["tasks-hub 1.0"]),
        "install" => ok(&["installed tasks-hub"]),
        _ => fail(&["unexpected"]),
    })
}

#[tokio::test]
#[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
async fn the_native_build_is_downloaded_checked_and_installs_itself_without_powershell() {
    let hub = Hub::new(
        "hub-update-native",
        Setup {
            tasks_native: true,
            tasks_web: false,
            ..Setup::default()
        },
        Box::new(|name, step| release(name, step, false).unwrap_or_else(|| fail(&[]))),
    )
    .await;
    assert_eq!(hub.of("tasks").await["native"], "ready");
    hub.post("/api/hub/apps/tasks/update", "{}").await;
    let job = hub.finished("tasks").await;
    assert_eq!(job["state"], "done", "{job}");
    assert_eq!(part(&job, "native")["result"], "installed");
    assert_eq!(job["attestation"], "attested", "{job}");
    let seen = hub.seen();
    assert_eq!(seen.len(), 4, "{seen:?}");
    assert!(
        seen[0].starts_with(
            "gh release download latest -R WKDSteve/tasks-desktop -p SHA256SUMS -p tasks-hub-windows-x86_64.exe -D "
        ),
        "{seen:?}"
    );
    assert!(seen[0].ends_with(" --clobber"), "{seen:?}");
    // Between the sums and the install: gh says who built the file.
    assert!(seen[1].starts_with("gh attestation verify "), "{seen:?}");
    assert!(
        seen[1].ends_with(
            r"\tasks-hub-windows-x86_64.exe -R WKDSteve/tasks-desktop --signer-workflow WKDSteve/tasks-desktop/.github/workflows/rolling.yml"
        ),
        "{seen:?}"
    );
    // Then the checked build itself: it must run, and it installs itself. No shell, no script of the release.
    assert_eq!(seen[2..], ["build --version", "build install"], "{seen:?}");
    let programs = hub.programs();
    assert!(
        programs[2..]
            .iter()
            .all(|p| p.ends_with(r"\tasks-hub-windows-x86_64.exe")),
        "{programs:?}"
    );
    assert!(
        seen.iter()
            .all(|s| !s.to_lowercase().contains("powershell") && !s.contains(".ps1")),
        "{seen:?}"
    );
    // The install leaves the hub of the app running that it brought back; git and gh leave nothing.
    assert_eq!(
        hub.leftovers(),
        [
            Leftovers::End,
            Leftovers::End,
            Leftovers::End,
            Leftovers::Keep
        ]
    );
    // The page is shown the steps by the names of their files, not by the folders of the machine.
    let shown = job["lines"].to_string();
    let folder = hub.machine.path("").display().to_string();
    assert!(
        !shown.contains(&folder) && !shown.contains(&folder.replace('\\', "\\\\")),
        "{shown}"
    );
    assert!(
        shown.contains("$ tasks-hub-windows-x86_64 install"),
        "{shown}"
    );
    assert!(
        shown.contains(
            "gh attestation verify tasks-hub-windows-x86_64.exe -R WKDSteve/tasks-desktop"
        ),
        "{shown}"
    );
    assert!(
        shown.contains("tasks-hub-windows-x86_64.exe: attested"),
        "{shown}"
    );
    // The download folder is gone with the run; only the file of the lock stays.
    let work = hub.machine.path("cfg-hub/updates");
    let left: Vec<_> = std::fs::read_dir(&work)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, [hub_desktop::update_lock::FILE]);
    hub.server.shutdown().await;
}

#[tokio::test]
#[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
async fn a_build_that_does_not_match_its_sums_is_never_installed() {
    let hub = Hub::new(
        "hub-update-tampered",
        Setup {
            tasks_native: true,
            tasks_web: false,
            ..Setup::default()
        },
        Box::new(|name, step| release(name, step, true).unwrap_or_else(|| fail(&[]))),
    )
    .await;
    hub.post("/api/hub/apps/tasks/update", "{}").await;
    let job = hub.finished("tasks").await;
    assert_eq!(part(&job, "native")["result"], "checksum_failed", "{job}");
    assert!(
        hub.seen().iter().all(|s| !s.starts_with("build")),
        "{:?}",
        hub.seen()
    );
    hub.server.shutdown().await;
}

/// A release whose files match their sums, and what `gh attestation verify` says of the build.
fn attested_as(said: Ran) -> Box<Answer> {
    Box::new(move |name, step| {
        if name == "gh" && arg(step, 0) == "attestation" {
            return said.clone();
        }
        release(name, step, false).unwrap_or_else(|| fail(&[]))
    })
}

#[tokio::test]
#[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
async fn a_build_whose_attestation_does_not_verify_is_never_installed() {
    let hub = Hub::new(
        "hub-update-attest-wrong",
        Setup {
            tasks_native: true,
            tasks_web: false,
            ..Setup::default()
        },
        attested_as(fail(&[
            "Loaded digest sha256:00 for file://tasks-hub-windows-x86_64.exe",
            "Error: verification failed: the signer workflow does not match",
        ])),
    )
    .await;
    hub.post("/api/hub/apps/tasks/update", "{}").await;
    let job = hub.finished("tasks").await;
    assert_eq!(job["state"], "failed", "{job}");
    assert_eq!(
        part(&job, "native")["result"],
        "attestation_failed",
        "{job}"
    );
    assert_eq!(job["attestation"], "failed", "{job}");
    assert!(
        job["lines"]
            .to_string()
            .contains("does not verify: nothing is run."),
        "{job}"
    );
    assert!(
        hub.seen().iter().all(|s| !s.starts_with("build")),
        "{:?}",
        hub.seen()
    );
    hub.server.shutdown().await;
}

#[tokio::test]
#[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
async fn a_build_without_an_attestation_is_installed_with_a_note_unless_one_is_required() {
    // An old build, no network, not signed in: gh could not check, which is not a "no".
    let unchecked = || fail(&["HTTP 404: Not Found (no attestations found for subject)"]);
    let hub = Hub::new(
        "hub-update-attest-none",
        Setup {
            tasks_native: true,
            tasks_web: false,
            ..Setup::default()
        },
        attested_as(unchecked()),
    )
    .await;
    hub.post("/api/hub/apps/tasks/update", "{}").await;
    let job = hub.finished("tasks").await;
    assert_eq!(job["state"], "done", "{job}");
    assert_eq!(part(&job, "native")["result"], "installed", "{job}");
    assert_eq!(job["attestation"], "not_checked", "{job}");
    assert!(
        job["lines"].to_string().contains("could not be checked"),
        "{job}"
    );
    assert!(
        hub.seen().iter().any(|s| s.starts_with("build")),
        "{:?}",
        hub.seen()
    );
    hub.server.shutdown().await;

    // With update.require_attestation the same build is left alone.
    let hub = Hub::new(
        "hub-update-attest-required",
        Setup {
            tasks_native: true,
            tasks_web: false,
            require_attestation: true,
            ..Setup::default()
        },
        attested_as(unchecked()),
    )
    .await;
    hub.post("/api/hub/apps/tasks/update", "{}").await;
    let job = hub.finished("tasks").await;
    assert_eq!(job["state"], "failed", "{job}");
    assert_eq!(
        part(&job, "native")["result"],
        "attestation_required",
        "{job}"
    );
    assert_eq!(job["attestation"], "not_checked", "{job}");
    assert!(
        hub.seen().iter().all(|s| !s.starts_with("build")),
        "{:?}",
        hub.seen()
    );
    hub.server.shutdown().await;
}

#[tokio::test]
#[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
async fn a_failed_download_or_install_is_a_failure_of_the_native_part() {
    for (name, failing, code) in [
        ("hub-update-no-download", "gh", "download_failed"),
        ("hub-update-no-install", "build", "install_failed"),
    ] {
        let hub = Hub::new(
            name,
            Setup {
                tasks_native: true,
                tasks_web: false,
                ..Setup::default()
            },
            Box::new(move |program, step| {
                if program == failing {
                    return fail(&["no"]);
                }
                release(program, step, false).unwrap_or_else(|| fail(&[]))
            }),
        )
        .await;
        hub.post("/api/hub/apps/tasks/update", "{}").await;
        let job = hub.finished("tasks").await;
        assert_eq!(part(&job, "native")["result"], code, "{name}: {job}");
        assert_eq!(job["state"], "failed");
        hub.server.shutdown().await;
    }
}

#[tokio::test]
#[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
async fn a_program_that_serves_a_page_and_runs_must_be_closed_first() {
    let health = fake_server(
        200,
        r#"{"status":"ok","model_router_ready":true,"backends":[]}"#.to_owned(),
    )
    .await;
    let hub = Hub::new(
        "hub-update-ai",
        Setup {
            tasks_web: false,
            extra_env: vec![("AI_DESKTOP_PORT", health.to_string())],
            ..Setup::default()
        },
        Box::new(|_, _| ok(&[])),
    )
    .await;
    hub.machine
        .program("Local/Programs/ai-desktop/app/ai-desktop.exe");
    hub.post("/api/hub/apps/ai/update", "{}").await;
    let job = hub.finished("ai").await;
    assert_eq!(part(&job, "native")["result"], "close_first", "{job}");
    assert!(hub.seen().is_empty(), "{:?}", hub.seen());
    hub.server.shutdown().await;
}

#[tokio::test]
#[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
async fn update_all_runs_one_app_after_the_other_and_goes_on_after_a_failure() {
    let hub = Hub::new(
        "hub-update-all",
        Setup::default(),
        Box::new(|name, step| {
            // tasks-web is dirty; rules downloads and installs.
            if name == "git" {
                return match arg(step, 0).as_str() {
                    "symbolic-ref" => {
                        // Long enough for the second press below to find the jobs still on their way.
                        std::thread::sleep(Duration::from_millis(500));
                        ok(&["main"])
                    }
                    "status" => ok(&[" M tasks.html"]),
                    _ => ok(&[]),
                };
            }
            if name == "gh" && arg(step, 0) == "release" {
                let dir = PathBuf::from(arg(step, 10));
                let build = b"rules".to_vec();
                std::fs::write(dir.join("rules-hub-windows-x86_64.exe"), &build).unwrap();
                std::fs::write(
                    dir.join("SHA256SUMS"),
                    format!("{}  rules-hub-windows-x86_64.exe\n", sums::hex_of(&build)),
                )
                .unwrap();
            }
            ok(&[])
        }),
    )
    .await;
    hub.machine.program(&format!(
        "Local/rules-desktop/bin/{}",
        hub_desktop::catalog::RULES.program_file()
    ));
    let all = hub.post("/api/hub/update-all", "{}").await;
    assert_eq!(all.status, 200, "{all:?}");
    assert_eq!(all.json()["queued"], 2, "{all:?}");
    // A second press while they run queues nothing twice.
    let again = hub.post("/api/hub/update-all", "{}").await;
    assert_eq!(again.json()["queued"], 0, "{again:?}");
    let tasks = hub.finished("tasks").await;
    let rules = hub.finished("rules").await;
    assert_eq!(tasks["state"], "failed", "{tasks}");
    assert_eq!(part(&tasks, "web")["result"], "dirty");
    assert_eq!(rules["state"], "done", "{rules}");
    assert_eq!(part(&rules, "native")["result"], "installed");
    // One after the other: the steps of tasks all come before the ones of rules.
    let seen = hub.seen();
    let last_git = seen.iter().rposition(|s| s.starts_with("git ")).unwrap();
    let first_gh = seen.iter().position(|s| s.starts_with("gh ")).unwrap();
    assert!(last_git < first_gh, "{seen:?}");
    hub.server.shutdown().await;
}

// The runner of the program, with the fake program: what it prints, how it ends, and a step that takes too long.

#[test]
fn the_system_runner_collects_the_output_and_the_exit_code() {
    let machine = Machine::new("hub-runner-output");
    let program = machine.program(&format!("tools/fake{}", std::env::consts::EXE_SUFFIX));
    let step = Step {
        program: program.clone(),
        args: [
            "--say",
            "hello",
            "--err",
            "\u{1b}[31mwarn\u{1b}[0m",
            "--exit",
            "3",
        ]
        .iter()
        .map(Into::into)
        .collect(),
        cwd: machine.path(""),
        leftovers: Leftovers::End,
        env: Vec::new(),
    };
    let ran = SystemRunner.run(&step, Duration::from_secs(20)).unwrap();
    assert_eq!(ran.code, Some(3), "{ran:?}");
    let mut lines = ran.lines.clone();
    lines.sort();
    assert_eq!(lines, ["hello", "warn"], "{ran:?}");
}

#[test]
fn the_system_runner_gives_a_line_before_the_step_ends() {
    let machine = Machine::new("hub-runner-live");
    let program = machine.program(&format!("tools/fake{}", std::env::consts::EXE_SUFFIX));
    let step = Step {
        program,
        args: ["--say", "a", "--sleep", "1000", "--say", "b"]
            .iter()
            .map(Into::into)
            .collect(),
        cwd: machine.path(""),
        leftovers: Leftovers::End,
        env: Vec::new(),
    };
    let started = std::time::Instant::now();
    let at: Mutex<Vec<(String, Duration)>> = Mutex::new(Vec::new());
    let ran = SystemRunner
        .run_lines(&step, Duration::from_secs(20), &|line| {
            at.lock().unwrap().push((line, started.elapsed()));
        })
        .unwrap();
    let at = at.into_inner().unwrap();
    assert_eq!(ran.lines, ["a", "b"], "{ran:?}");
    assert_eq!(at.len(), 2, "{at:?}");
    assert!(at[1].1 - at[0].1 >= Duration::from_millis(500), "{at:?}");
}

/// Windows PowerShell 5.1 that gets the `PSModulePath` of PowerShell 7 (the hub started from a pwsh terminal)
/// loads the modules of 7 and has no `Get-FileHash`. The update starts no PowerShell, but a setup may; git and gh
/// do not read it.
#[test]
#[cfg_attr(
    not(windows),
    ignore = "n/a: only Windows sets PSModulePath for every process"
)]
fn the_system_runner_hands_no_module_path_of_powershell_on() {
    let machine = Machine::new("hub-runner-psmodulepath");
    let program = machine.program(&format!("tools/fake{}", std::env::consts::EXE_SUFFIX));
    // Windows sets it for every process (the folder of the modules of 5.1); a machine without it tests nothing.
    if std::env::var_os("PSModulePath").is_none() {
        return;
    }
    let step = Step {
        program,
        args: ["--env", "PSModulePath"].iter().map(Into::into).collect(),
        cwd: machine.path(""),
        leftovers: Leftovers::End,
        env: Vec::new(),
    };
    let ran = SystemRunner.run(&step, Duration::from_secs(20)).unwrap();
    assert_eq!(ran.lines, ["PSModulePath=<unset>"], "{ran:?}");
}

/// A step may set variables of its own and take one away (the build of the hub in its clone).
#[test]
fn the_system_runner_gives_a_step_its_own_variables() {
    let machine = Machine::new("hub-runner-env");
    let program = machine.program(&format!("tools/fake{}", std::env::consts::EXE_SUFFIX));
    let args = ["--env", "HUB_TEST_STEP", "--env", "PATH"];
    let step = Step {
        program,
        args: args.iter().map(Into::into).collect(),
        cwd: machine.path(""),
        leftovers: Leftovers::End,
        env: vec![
            ("HUB_TEST_STEP".into(), Some("abc1234".into())),
            ("PATH".into(), None),
        ],
    };
    let ran = SystemRunner.run(&step, Duration::from_secs(20)).unwrap();
    assert_eq!(
        ran.lines,
        ["HUB_TEST_STEP=abc1234", "PATH=<unset>"],
        "{ran:?}"
    );
}

#[test]
fn the_system_runner_ends_a_step_whose_time_is_up() {
    let machine = Machine::new("hub-runner-timeout");
    let program = machine.program(&format!("tools/fake{}", std::env::consts::EXE_SUFFIX));
    let step = Step {
        program,
        args: ["--sleep", "20000"].iter().map(Into::into).collect(),
        cwd: machine.path(""),
        leftovers: Leftovers::End,
        env: Vec::new(),
    };
    let began = std::time::Instant::now();
    let ran = SystemRunner.run(&step, Duration::from_millis(300)).unwrap();
    assert!(
        began.elapsed() < Duration::from_secs(10),
        "{:?}",
        began.elapsed()
    );
    assert_eq!(ran.code, None, "{ran:?}");
    assert!(
        ran.lines.iter().any(|l| l.contains("took too long")),
        "{ran:?}"
    );
}

#[test]
fn the_system_runner_starts_only_an_absolute_program_in_an_absolute_folder() {
    let machine = Machine::new("hub-runner-paths");
    let program = machine.program(&format!("tools/fake{}", std::env::consts::EXE_SUFFIX));
    for (program, cwd) in [
        (PathBuf::from("git"), machine.path("")),
        (machine.path("tools/none.exe"), machine.path("")),
        (program.clone(), PathBuf::from("relative")),
        (program.clone(), machine.path("no-such-folder")),
    ] {
        let step = Step {
            program: program.clone(),
            args: Vec::new(),
            cwd: cwd.clone(),
            leftovers: Leftovers::End,
            env: Vec::new(),
        };
        assert!(
            SystemRunner.run(&step, Duration::from_secs(5)).is_err(),
            "{program:?} in {cwd:?}"
        );
    }
    assert!(starts_of(&program).is_empty());
}

/// The answers of a release of a setup: the file of the catalog, matching its sums; the setup itself says it ran.
fn setup_release(file: &'static str) -> Box<Answer> {
    setup_release_ending(file, ok(&["set up"]))
}

/// As [`setup_release`], the setup ending as `setup` says.
fn setup_release_ending(file: &'static str, setup: Ran) -> Box<Answer> {
    setup_release_gated(
        file,
        setup,
        Arc::new(std::sync::atomic::AtomicBool::new(true)),
    )
}

/// As [`setup_release_ending`], the setup waiting until `open` is true (its window is open while it waits).
fn setup_release_gated(
    file: &'static str,
    setup: Ran,
    open: Arc<std::sync::atomic::AtomicBool>,
) -> Box<Answer> {
    Box::new(move |name, step| match name {
        "gh" if arg(step, 0) == "attestation" => ok(&["Verification succeeded!"]),
        "gh" => {
            let dir = PathBuf::from(arg(step, 10));
            let build = b"a setup".to_vec();
            std::fs::write(dir.join(file), &build).unwrap();
            std::fs::write(
                dir.join("SHA256SUMS"),
                format!("{}  {file}\n", sums::hex_of(&build)),
            )
            .unwrap();
            ok(&["downloaded"])
        }
        "build" => {
            while !open.load(std::sync::atomic::Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(10));
            }
            setup.clone()
        }
        _ => fail(&[]),
    })
}

/// A setup runs as it is, with its window (not silently), and is never asked for `--version` or `install`.
#[tokio::test]
#[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
async fn a_setup_is_run_directly_with_its_window() {
    for (id, file, program, args) in [
        (
            "docmap",
            "docmap-desktop-windows-x86_64-setup.exe",
            "Local/docmap-desktop/docmap-desktop.exe",
            "build ",
        ),
        (
            "ai",
            "ai-desktop-setup-x64.exe",
            "Local/Programs/ai-desktop/app/ai-desktop.exe",
            "build /CURRENTUSER /NORESTART",
        ),
    ] {
        let hub = Hub::new(
            &format!("hub-update-setup-{id}"),
            Setup {
                tasks_web: false,
                ..Setup::default()
            },
            setup_release(file),
        )
        .await;
        hub.machine.touch(program);
        assert_eq!(hub.of(id).await["native"], "ready", "{id}");
        hub.post(&format!("/api/hub/apps/{id}/update"), "{}").await;
        let job = hub.finished(id).await;
        assert_eq!(part(&job, "native")["result"], "installed", "{id}: {job}");
        let seen = hub.seen();
        assert_eq!(seen.len(), 3, "{seen:?}");
        assert_eq!(seen[2], args, "{id}");
        assert!(
            hub.programs()[2].ends_with(&format!(r"\{file}")),
            "{:?}",
            hub.programs()
        );
        // The app a setup may start at its end stays.
        assert_eq!(hub.leftovers()[2], Leftovers::Keep, "{id}");
        hub.server.shutdown().await;
    }
}

/// A setup waits for the person in its window: the job says so while it runs (`setup`, not `installing`), and a
/// setup nobody finished in time is `setup_timeout`, not a broken install.
#[tokio::test]
#[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
async fn a_setup_says_it_waits_for_its_window_and_names_its_time_running_out() {
    for (id, file, program) in [
        (
            "docmap",
            "docmap-desktop-windows-x86_64-setup.exe",
            "Local/docmap-desktop/docmap-desktop.exe",
        ),
        (
            "ai",
            "ai-desktop-setup-x64.exe",
            "Local/Programs/ai-desktop/app/ai-desktop.exe",
        ),
    ] {
        let open = Arc::new(std::sync::atomic::AtomicBool::new(false));
        // A failed check still lets the setup end: the runtime of the test waits for it.
        let _opens = OpenOnDrop(Arc::clone(&open));
        let hub = Hub::new(
            &format!("hub-update-setup-wait-{id}"),
            Setup {
                tasks_web: false,
                ..Setup::default()
            },
            setup_release_gated(file, timed_out(), Arc::clone(&open)),
        )
        .await;
        hub.machine.touch(program);
        hub.post(&format!("/api/hub/apps/{id}/update"), "{}").await;
        // While the setup's window is open, the job says that it waits for it.
        let end = std::time::Instant::now() + Duration::from_secs(15);
        loop {
            let app = hub.of(id).await;
            if app["job"]["step"] == "setup" {
                break;
            }
            assert_ne!(app["job"]["step"], "installing", "{id}: {app}");
            assert!(std::time::Instant::now() < end, "{id}: {app}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        open.store(true, std::sync::atomic::Ordering::SeqCst);
        let job = hub.finished(id).await;
        assert_eq!(job["state"], "failed", "{id}: {job}");
        assert_eq!(
            part(&job, "native")["result"],
            "setup_timeout",
            "{id}: {job}"
        );
        hub.server.shutdown().await;
    }
}

/// Opens the gate of a setup when it goes, also when a check of the test failed.
struct OpenOnDrop(Arc<std::sync::atomic::AtomicBool>);

impl Drop for OpenOnDrop {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

/// The runner of the program says when a step was ended because its time was up, and only then.
#[test]
fn the_system_runner_says_when_the_time_of_a_step_was_up() {
    let machine = Machine::new("hub-runner-timed-out");
    let program = machine.program(&format!("tools/fake{}", std::env::consts::EXE_SUFFIX));
    let step = |args: &[&str]| Step {
        program: program.clone(),
        args: args.iter().map(Into::into).collect(),
        cwd: machine.path(""),
        leftovers: Leftovers::End,
        env: Vec::new(),
    };
    let slow = SystemRunner
        .run(&step(&["--sleep", "20000"]), Duration::from_millis(300))
        .unwrap();
    assert!(slow.timed_out, "{slow:?}");
    let quick = SystemRunner
        .run(&step(&["--exit", "3"]), Duration::from_secs(20))
        .unwrap();
    assert!(!quick.timed_out, "{quick:?}");
    assert_eq!(quick.code, Some(3));
}

/// A step whose time is up ends together with what it started: nothing of an update is left running.
#[test]
fn the_system_runner_ends_what_a_step_started_when_its_time_is_up() {
    let machine = Machine::new("hub-runner-tree");
    let program = machine.program(&format!("tools/fake{}", std::env::consts::EXE_SUFFIX));
    let mark = machine.path("left-behind.mark");
    let step = Step {
        program,
        args: vec![
            "--spawn".into(),
            mark.clone().into_os_string(),
            "--sleep".into(),
            "20000".into(),
        ],
        cwd: machine.path(""),
        leftovers: Leftovers::Keep,
        env: Vec::new(),
    };
    let ran = SystemRunner.run(&step, Duration::from_millis(500)).unwrap();
    assert_eq!(ran.code, None, "{ran:?}");
    // The process the step started would write its mark 1.5 s after it began.
    std::thread::sleep(Duration::from_millis(2500));
    assert!(!mark.exists(), "a process of the step outlived its time");
}

/// A step that ends by itself: what it started is ended (`End`, git and gh) or left running (`Keep`, an install
/// that brings the hub of its app back).
#[test]
fn the_system_runner_keeps_what_a_step_started_only_when_the_step_says_so() {
    let machine = Machine::new("hub-runner-leftovers");
    let program = machine.program(&format!("tools/fake{}", std::env::consts::EXE_SUFFIX));
    for (leftovers, stays) in [(Leftovers::End, false), (Leftovers::Keep, true)] {
        let mark = machine.path(&format!("{leftovers:?}.mark"));
        let step = Step {
            program: program.clone(),
            args: vec!["--spawn".into(), mark.clone().into_os_string()],
            cwd: machine.path(""),
            leftovers,
            env: Vec::new(),
        };
        let ran = SystemRunner.run(&step, Duration::from_secs(20)).unwrap();
        assert_eq!(ran.code, Some(0), "{ran:?}");
        std::thread::sleep(Duration::from_millis(2500));
        assert_eq!(mark.exists(), stays, "{leftovers:?}");
    }
}

/// The answers of the rolling build of the hub itself whose file matches its sums (or, with `tamper`, does not),
/// attested; the build answers `--version` with `version` (`fail` for a file that does not run).
fn hub_release(name: &str, step: &Step, tamper: bool, version: &Ran) -> Ran {
    if name == "gh" && arg(step, 0) == "attestation" {
        return ok(&["Verification succeeded!"]);
    }
    if name == "gh" {
        let dir = PathBuf::from(arg(step, 10));
        let build = b"a hub".to_vec();
        let sums = format!("{}  hub-desktop-windows-x86_64.exe\n", sums::hex_of(&build));
        let body: &[u8] = if tamper { b"another hub" } else { &build };
        std::fs::write(dir.join("hub-desktop-windows-x86_64.exe"), body).unwrap();
        std::fs::write(dir.join("SHA256SUMS"), sums).unwrap();
        return ok(&["downloaded"]);
    }
    if name == "build" && arg(step, 0) == "--version" {
        return version.clone();
    }
    fail(&["unexpected"])
}

#[tokio::test]
#[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
async fn the_hub_updates_itself_through_the_same_checks_and_hands_its_install_to_a_process_apart() {
    let hub = Hub::new(
        "hub-update-self",
        Setup {
            tasks_web: false,
            ..Setup::default()
        },
        Box::new(|name, step| hub_release(name, step, false, &ok(&["hub-desktop 0.1.0"]))),
    )
    .await;
    let doc = hub.updates().await;
    assert_eq!(doc["hub"]["native"], "ready", "{doc}");
    assert!(doc["hub"]["job"].is_null(), "{doc}");
    // The hub is no app of its catalog, and "Update all" leaves it alone.
    assert!(
        doc["apps"]
            .as_array()
            .unwrap()
            .iter()
            .all(|a| a["id"] != "hub-desktop"),
        "{doc}"
    );
    hub.post("/api/hub/update-all", "{}").await;
    assert!(hub.updates().await["hub"]["job"].is_null());

    // What an earlier update of the hub left (its install ran from there) goes before the new download.
    let left = hub.machine.path("cfg-hub/updates/hub-desktop-1-2");
    std::fs::create_dir_all(&left).unwrap();
    std::fs::write(left.join("hub-desktop-windows-x86_64.exe"), b"old").unwrap();
    // A folder of an update of an app is not the hub's.
    let other = hub.machine.path("cfg-hub/updates/tasks-1-2");
    std::fs::create_dir_all(&other).unwrap();

    let reply = hub.post("/api/hub/update-self", "{}").await;
    assert_eq!(reply.status, 200, "{reply:?}");
    assert_eq!(reply.json()["result"], "queued");
    let job = hub.self_finished().await;
    assert_eq!(job["state"], "done", "{job}");
    assert_eq!(part(&job, "native")["result"], "handed_over", "{job}");
    assert_eq!(job["attestation"], "attested", "{job}");
    let seen = hub.seen();
    assert_eq!(seen.len(), 3, "{seen:?}");
    assert!(
        seen[0].starts_with(
            "gh release download latest -R WKDSteve/hub-desktop -p SHA256SUMS -p hub-desktop-windows-x86_64.exe -D "
        ),
        "{seen:?}"
    );
    assert!(
        seen[1].ends_with(
            r"\hub-desktop-windows-x86_64.exe -R WKDSteve/hub-desktop --signer-workflow WKDSteve/hub-desktop/.github/workflows/rolling.yml"
        ),
        "{seen:?}"
    );
    assert_eq!(seen[2], "build --version", "{seen:?}");
    // The install is no child of the hub (it stops the hub): it is started apart, the checked file with the one
    // argument `install`, from the download folder, which stays for it.
    assert_eq!(
        hub.apart(),
        [(
            "hub-desktop-windows-x86_64.exe".to_owned(),
            "install".to_owned()
        )]
    );
    let started = hub.runner.apart.lock().unwrap()[0].clone();
    assert_eq!(started.leftovers, Leftovers::Keep);
    assert!(started.program.is_file());
    let folders = hub.self_folders();
    assert_eq!(folders.len(), 1, "{folders:?}");
    assert_eq!(started.cwd, folders[0]);
    assert!(!left.exists());
    assert!(other.exists());
    assert!(
        seen.iter()
            .all(|s| !s.to_lowercase().contains("powershell") && !s.contains(".ps1")),
        "{seen:?}"
    );
    let shown = job["lines"].to_string();
    assert!(
        shown.contains("$ hub-desktop-windows-x86_64 install"),
        "{shown}"
    );
    assert!(shown.contains("this hub stops"), "{shown}");

    // A hub that handed over is on its way out: it starts no second install.
    let again = hub.post("/api/hub/update-self", "{}").await;
    assert_eq!(again.json()["result"], "already", "{again:?}");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(hub.apart().len(), 1);
    assert_eq!(hub.seen().len(), 3);
    hub.server.shutdown().await;
}

#[tokio::test]
#[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
async fn an_update_of_the_hub_that_fails_before_the_hand_over_starts_nothing_and_keeps_no_download()
{
    let cases: [(&str, bool, Ran, &str); 3] = [
        (
            "tampered",
            true,
            ok(&["hub-desktop 0.1.0"]),
            "checksum_failed",
        ),
        (
            "no-program",
            false,
            fail(&["not a program"]),
            "install_failed",
        ),
        (
            "apart-fails",
            false,
            ok(&["hub-desktop 0.1.0"]),
            "install_failed",
        ),
    ];
    for (name, tamper, version, code) in cases {
        let hub = Hub::new(
            &format!("hub-update-self-{name}"),
            Setup {
                tasks_web: false,
                ..Setup::default()
            },
            Box::new(move |n, step| hub_release(n, step, tamper, &version)),
        )
        .await;
        if name == "apart-fails" {
            hub.runner
                .apart_fails
                .store(true, std::sync::atomic::Ordering::SeqCst);
        }
        hub.post("/api/hub/update-self", "{}").await;
        let job = hub.self_finished().await;
        assert_eq!(job["state"], "failed", "{name}: {job}");
        assert_eq!(part(&job, "native")["result"], code, "{name}: {job}");
        assert!(hub.apart().is_empty(), "{name}");
        assert!(hub.self_folders().is_empty(), "{name}");
        hub.server.shutdown().await;
    }
}

/// A build of the clone may be ahead of the rolling build, which would take the hub back: the history decides.
#[tokio::test]
#[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
async fn the_hub_is_not_taken_back_to_an_older_rolling_build() {
    let cases = [
        ("Rolling build (aaaaaaa)", "", "up_to_date"),
        ("Rolling build (bbbbbbb)", "behind", "up_to_date"),
        ("Rolling build (bbbbbbb)", "ahead", "handed_over"),
        // Not to be compared (a history that was written anew): the newest build, as before.
        ("Rolling build (bbbbbbb)", "diverged", "handed_over"),
    ];
    for (i, (title, status, result)) in cases.into_iter().enumerate() {
        let hub = Hub::new(
            &format!("hub-update-self-stand-{i}"),
            Setup {
                tasks_web: false,
                build: Some("aaaaaaa"),
                ..Setup::default()
            },
            Box::new(move |name, step| {
                match (name, arg(step, 0).as_str(), arg(step, 1).as_str()) {
                    ("gh", "release", "view") => ok(&[title]),
                    ("gh", "api", path) if path.ends_with("/compare/aaaaaaa...bbbbbbb") => {
                        ok(&[status])
                    }
                    _ => hub_release(name, step, false, &ok(&["hub-desktop 0.1.0"])),
                }
            }),
        )
        .await;
        hub.post("/api/hub/update-self", "{}").await;
        let job = hub.self_finished().await;
        assert_eq!(part(&job, "native")["result"], result, "{title}: {job}");
        let loaded = hub.seen().iter().any(|s| s.contains(" download "));
        assert_eq!(loaded, result == "handed_over", "{title} {status}");
        assert_eq!(hub.apart().is_empty(), !loaded, "{title} {status}");
        hub.server.shutdown().await;
    }
}

/// `hub-desktop update` in a terminal holds the lock: the page starts neither an update of the hub nor of an app, and a
/// hub that starts meanwhile leaves the download alone (it may be what the install runs from).
#[tokio::test]
#[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
async fn while_a_terminal_updates_the_page_updates_nothing() {
    let hub = Hub::new(
        "hub-update-elsewhere",
        Setup::default(),
        Box::new(|name, step| hub_release(name, step, false, &ok(&["hub-desktop 0.1.0"]))),
    )
    .await;
    let work = hub.machine.path("cfg-hub/updates");
    let held = hub_desktop::update_lock::take(&work).unwrap();
    hub.post("/api/hub/update-self", "{}").await;
    let job = hub.self_finished().await;
    assert_eq!(part(&job, "native")["result"], "update_elsewhere", "{job}");
    hub.post("/api/hub/apps/tasks/update", "{}").await;
    let job = hub.finished("tasks").await;
    assert_eq!(part(&job, "native")["result"], "update_elsewhere", "{job}");
    assert!(hub.seen().is_empty(), "{:?}", hub.seen());
    assert!(hub.apart().is_empty());

    let folder = work.join("hub-desktop-1-2");
    std::fs::create_dir_all(&folder).unwrap();
    let starts = || {
        let detector = Arc::new(Detector::new(hub.machine.env(&[]), None));
        let launcher = Arc::new(Launcher::new(
            Arc::clone(&detector),
            LaunchConfig::new(None, Browser::Log(hub.machine.path("browser.log"))),
        ));
        let cfg = UpdateConfig::new(Role::Private, Tools::default(), Some(work.clone()));
        Updater::new(detector, launcher, cfg, Arc::new(SystemRunner)).sweep_self();
    };
    starts();
    assert!(folder.is_dir(), "the terminal still runs");
    // Handed over and gone: the page still waits for that install, until a hub starts.
    held.hand_over().unwrap();
    drop(held);
    hub.post("/api/hub/update-self", "{}").await;
    let job = hub.self_finished().await;
    assert_eq!(part(&job, "native")["result"], "update_elsewhere", "{job}");
    starts();
    assert!(!folder.exists());
    hub.post("/api/hub/update-self", "{}").await;
    let end = std::time::Instant::now() + Duration::from_secs(15);
    while hub.apart().is_empty() && std::time::Instant::now() < end {
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    assert_eq!(hub.apart().len(), 1);
    // The page handed over: a terminal waits as well.
    assert!(hub_desktop::update_lock::take(&work).is_err());
    hub.server.shutdown().await;
}

#[tokio::test]
#[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
async fn an_update_of_the_hub_whose_attestation_does_not_verify_starts_nothing() {
    let hub = Hub::new(
        "hub-update-self-attest",
        Setup {
            tasks_web: false,
            ..Setup::default()
        },
        Box::new(|name, step| {
            if name == "gh" && arg(step, 0) == "attestation" {
                return fail(&["Error: verification failed: the signer workflow does not match"]);
            }
            hub_release(name, step, false, &ok(&["hub-desktop 0.1.0"]))
        }),
    )
    .await;
    hub.post("/api/hub/update-self", "{}").await;
    let job = hub.self_finished().await;
    assert_eq!(
        part(&job, "native")["result"],
        "attestation_failed",
        "{job}"
    );
    assert!(hub.seen().iter().all(|s| !s.starts_with("build")));
    assert!(hub.apart().is_empty());
    hub.server.shutdown().await;
}

/// After the hand-over the hub is on its way out: an update of an app that waited behind it is not started (its
/// install would end with the hub), and no new one is taken.
#[tokio::test]
#[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
async fn after_the_hand_over_the_hub_starts_no_update_of_an_app() {
    let heads = Mutex::new(0);
    let hub = Hub::new(
        "hub-update-self-queue",
        Setup::default(),
        Box::new(move |name, step| {
            if let Some(ran) = clean_git(name, step, true, &heads) {
                return ran;
            }
            hub_release(name, step, false, &ok(&["hub-desktop 0.1.0"]))
        }),
    )
    .await;
    hub.machine.program(&format!(
        "Local/rules-desktop/bin/{}",
        hub_desktop::catalog::RULES.program_file()
    ));
    // tasks-web pulls and waits; the hub and then rules queue behind it.
    hub.runner
        .gate
        .store(false, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(
        hub.post("/api/hub/apps/tasks/update", "{}").await.status,
        200
    );
    assert_eq!(
        hub.post("/api/hub/update-self", "{}").await.json()["result"],
        "queued"
    );
    assert_eq!(
        hub.post("/api/hub/apps/rules/update", "{}").await.json()["result"],
        "queued"
    );
    hub.runner
        .gate
        .store(true, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(hub.finished("tasks").await["state"], "done");
    let job = hub.self_finished().await;
    assert_eq!(part(&job, "native")["result"], "handed_over", "{job}");
    let rules = hub.finished("rules").await;
    assert_eq!(rules["state"], "skipped", "{rules}");
    assert_eq!(part(&rules, "native")["result"], "hub_updating", "{rules}");
    assert!(
        hub.seen().iter().all(|s| !s.contains("rules")),
        "{:?}",
        hub.seen()
    );
    // A new request is refused in words; "Update all" queues nothing.
    let reply = hub.post("/api/hub/apps/tasks/update", "{}").await;
    assert_eq!(reply.status, 409, "{reply:?}");
    assert!(reply.body.contains("hub_updating"), "{reply:?}");
    assert_eq!(
        hub.post("/api/hub/update-all", "{}").await.json()["queued"],
        0
    );
    hub.server.shutdown().await;
}

#[tokio::test]
async fn on_the_workstation_the_hub_does_not_update_itself() {
    let hub = Hub::new(
        "hub-update-self-workstation",
        Setup {
            role: Role::Workstation,
            tasks_web: false,
            ..Setup::default()
        },
        Box::new(|_, _| ok(&[])),
    )
    .await;
    assert_eq!(hub.updates().await["hub"]["native"], "workstation");
    let reply = hub.post("/api/hub/update-self", "{}").await;
    assert_eq!(reply.status, 409, "{reply:?}");
    assert_eq!(reply.json()["error"]["code"], "not_updatable", "{reply:?}");
    assert!(hub.updates().await["hub"]["job"].is_null());
    assert!(hub.seen().is_empty());
    assert!(hub.apart().is_empty());
    hub.server.shutdown().await;
}

/// A step started apart is not waited for and is not bound to the hub: the program runs on after the call returned.
/// The program waits at a gate (`--wait`) that only the test opens, so it is still running when `start_apart` returns,
/// whatever the load of the machine; no time is guessed. The 20 s below only guard against a hang (a `start_apart`
/// that waits for the program would wait for the gate, which stays closed): a working runner never comes near them.
#[test]
fn the_system_runner_starts_a_step_apart_without_waiting_for_it() {
    const HANG: Duration = Duration::from_secs(20);
    let machine = Machine::new("hub-runner-apart");
    let program = machine.program(&format!("tools/fake{}", std::env::consts::EXE_SUFFIX));
    let gate = machine.path("apart.gate");
    let mark = machine.path("apart.mark");
    let step = Step {
        program,
        args: vec![
            "--wait".into(),
            gate.clone().into_os_string(),
            "--mark".into(),
            mark.clone().into_os_string(),
        ],
        cwd: machine.path(""),
        leftovers: Leftovers::Keep,
        env: Vec::new(),
    };
    let (sent, returned) = std::sync::mpsc::channel();
    let apart = step.clone();
    std::thread::spawn(move || {
        let _ = sent.send(SystemRunner.start_apart(&apart));
    });
    returned
        .recv_timeout(HANG)
        .expect("start_apart waits for the program it started apart")
        .unwrap();
    // The gate is closed: the program cannot have ended.
    assert!(!mark.exists());
    std::fs::write(&gate, b"open").unwrap();
    let end = std::time::Instant::now() + HANG;
    while !mark.exists() {
        assert!(
            std::time::Instant::now() < end,
            "the program apart never ran"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    // A program that is no file is refused before anything starts.
    let missing = Step {
        program: machine.path("tools/none.exe"),
        ..step
    };
    assert!(SystemRunner.start_apart(&missing).is_err());
}

/// `--wait` of the fake program without its file is a usage error, not a wait for nothing.
#[test]
fn the_fake_program_refuses_a_wait_without_its_file() {
    let machine = Machine::new("hub-runner-wait-usage");
    let program = machine.program(&format!("tools/fake{}", std::env::consts::EXE_SUFFIX));
    for args in [vec!["--wait"], vec!["--wait", "--mark", "x"]] {
        let step = Step {
            program: program.clone(),
            args: args.iter().map(Into::into).collect(),
            cwd: machine.path(""),
            leftovers: Leftovers::End,
            env: Vec::new(),
        };
        let ran = SystemRunner.run(&step, Duration::from_secs(20)).unwrap();
        assert_eq!(ran.code, Some(2), "{args:?}: {ran:?}");
        assert_eq!(
            ran.lines,
            ["fake-app: --wait needs the file to wait for"],
            "{args:?}"
        );
    }
}

/// The answers of the releases of a hub of a tag release: `gh release list` names `tags`, the download (any tag) brings
/// a file that matches its sums, the attestation verifies, and the build answers `--version`.
fn tag_releases(tags: &'static [&'static str]) -> Box<Answer> {
    Box::new(move |name, step| {
        if name == "gh" && arg(step, 0) == "release" && arg(step, 1) == "list" {
            return ok(tags);
        }
        hub_release(name, step, false, &ok(&["hub-desktop 0.10.0"]))
    })
}

/// A hub of a tag release goes to the newest published tag release above its own version (by number, never back),
/// checked as the release workflow attested it; what the request says has no part in it.
#[tokio::test]
#[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
async fn a_hub_of_a_tag_release_updates_itself_to_the_newest_higher_tag_release() {
    let hub = Hub::new(
        "hub-update-self-tag",
        Setup {
            tasks_web: false,
            channel: Channel::Tag,
            version: "0.9.0",
            ..Setup::default()
        },
        tag_releases(&["v0.2.0", "v0.10.0", "latest", "v0.9.0", "v0.11.0-rc.1"]),
    )
    .await;
    let doc = hub.updates().await;
    assert_eq!(doc["hub"]["native"], "ready", "{doc}");
    assert_eq!(doc["hub"]["channel"], "tag", "{doc}");
    assert_eq!(doc["hub"]["version"], "0.9.0", "{doc}");
    // A tag in the request is not read: the hub chooses from how it was built.
    let reply = hub
        .post("/api/hub/update-self", r#"{"tag":"v0.2.0"}"#)
        .await;
    assert_eq!(reply.status, 200, "{reply:?}");
    let job = hub.self_finished().await;
    assert_eq!(part(&job, "native")["result"], "handed_over", "{job}");
    assert_eq!(job["attestation"], "attested", "{job}");
    let seen = hub.seen();
    assert_eq!(seen.len(), 4, "{seen:?}");
    assert_eq!(
        seen[0],
        "gh release list -R WKDSteve/hub-desktop --exclude-drafts --exclude-pre-releases --limit 30 --json tagName --jq .[].tagName"
    );
    assert!(
        seen[1].starts_with(
            "gh release download v0.10.0 -R WKDSteve/hub-desktop -p SHA256SUMS -p hub-desktop-windows-x86_64.exe -D "
        ),
        "{seen:?}"
    );
    assert!(
        seen[2].ends_with(
            r"\hub-desktop-windows-x86_64.exe -R WKDSteve/hub-desktop --signer-workflow WKDSteve/hub-desktop/.github/workflows/release.yml"
        ),
        "{seen:?}"
    );
    assert_eq!(seen[3], "build --version", "{seen:?}");
    assert_eq!(
        hub.apart(),
        [(
            "hub-desktop-windows-x86_64.exe".to_owned(),
            "install".to_owned()
        )]
    );
    hub.server.shutdown().await;
}

/// Every build of the hub is attested: a file GitHub has no attestation for is not installed.
#[tokio::test]
#[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
async fn a_hub_build_without_any_attestation_is_not_installed() {
    let hub = Hub::new(
        "hub-update-self-unattested",
        Setup {
            tasks_web: false,
            channel: Channel::Tag,
            version: "0.9.0",
            ..Setup::default()
        },
        Box::new(|name, step| {
            if name == "gh" && arg(step, 0) == "release" && arg(step, 1) == "list" {
                return ok(&["v0.10.0"]);
            }
            if name == "gh" && arg(step, 0) == "attestation" {
                return fail(&["Error: HTTP 404: Not Found (https://api.github.com/repos/WKDSteve/hub-desktop/attestations/sha256:0a)"]);
            }
            hub_release(name, step, false, &ok(&["hub-desktop 0.10.0"]))
        }),
    )
    .await;
    let reply = hub.post("/api/hub/update-self", "{}").await;
    assert_eq!(reply.status, 200, "{reply:?}");
    let job = hub.self_finished().await;
    assert_eq!(
        part(&job, "native")["result"],
        "attestation_failed",
        "{job}"
    );
    assert_eq!(hub.apart(), [], "nothing is started");
    hub.server.shutdown().await;
}

/// `install --no-path` stays chosen over an update, and a hand-over that left the hub running ends as a failure that
/// can be tried again.
#[tokio::test]
#[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
async fn a_hand_over_keeps_no_path_and_fails_when_the_hub_stays() {
    let hub = Hub::new(
        "hub-update-self-stays",
        Setup {
            tasks_web: false,
            channel: Channel::Tag,
            version: "0.9.0",
            no_path: true,
            hand_over_wait: std::time::Duration::from_millis(100),
            ..Setup::default()
        },
        tag_releases(&["v0.10.0"]),
    )
    .await;
    let reply = hub.post("/api/hub/update-self", "{}").await;
    assert_eq!(reply.status, 200, "{reply:?}");
    let job = hub.self_finished().await;
    assert_eq!(part(&job, "native")["result"], "handed_over", "{job}");
    assert_eq!(
        hub.apart(),
        [(
            "hub-desktop-windows-x86_64.exe".to_owned(),
            "install --no-path".to_owned()
        )]
    );
    for _ in 0..100 {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        if hub.updates().await["hub"]["job"]["state"] == "failed" {
            break;
        }
    }
    let doc = hub.updates().await;
    assert_eq!(doc["hub"]["job"]["state"], "failed", "{doc}");
    let again = hub.post("/api/hub/update-self", "{}").await;
    assert_eq!(again.json()["result"], "queued", "{again:?}");
    hub.server.shutdown().await;
}

/// A comparison GitHub does not answer downloads nothing: the rolling build could be the older one.
#[tokio::test]
#[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
async fn a_comparison_without_an_answer_downloads_nothing() {
    let hub = Hub::new(
        "hub-update-self-no-compare",
        Setup {
            tasks_web: false,
            build: Some("aaaaaaa"),
            ..Setup::default()
        },
        Box::new(|name, step| {
            if name == "gh" && arg(step, 0) == "release" && arg(step, 1) == "view" {
                return ok(&["Rolling build (bbbbbbb)"]);
            }
            if name == "gh" && arg(step, 0) == "api" {
                return fail(&["error connecting to api.github.com"]);
            }
            hub_release(name, step, false, &ok(&["hub-desktop 0.1.0"]))
        }),
    )
    .await;
    let reply = hub.post("/api/hub/update-self", "{}").await;
    assert_eq!(reply.status, 200, "{reply:?}");
    let job = hub.self_finished().await;
    assert_eq!(part(&job, "native")["result"], "no_answer", "{job}");
    let seen = hub.seen();
    assert_eq!(seen.len(), 2, "{seen:?}");
    hub.server.shutdown().await;
}

/// The file under a tag must be the build of that tag: an older one, attested all the same, is not installed.
#[tokio::test]
#[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
async fn a_file_that_is_not_the_build_of_its_tag_is_not_installed() {
    let hub = Hub::new(
        "hub-update-self-tag-other",
        Setup {
            tasks_web: false,
            channel: Channel::Tag,
            version: "0.9.0",
            ..Setup::default()
        },
        // the newest tag is v0.11.0, the file answers 0.10.0
        tag_releases(&["v0.11.0", "v0.9.0"]),
    )
    .await;
    let reply = hub.post("/api/hub/update-self", "{}").await;
    assert_eq!(reply.status, 200, "{reply:?}");
    let job = hub.self_finished().await;
    assert_eq!(part(&job, "native")["result"], "install_failed", "{job}");
    assert_eq!(hub.apart(), [], "nothing is started");
    hub.server.shutdown().await;
}

/// A hub of the newest tag release is up to date (nothing downloaded, nothing started, no jump to `latest`); a list
/// that cannot be read is a failure before anything is downloaded.
#[tokio::test]
#[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
async fn a_hub_of_the_newest_tag_release_downloads_nothing() {
    let cases: [(&str, Box<Answer>, &str); 3] = [
        (
            "newest",
            tag_releases(&["v0.1.0", "v0.0.9", "latest"]),
            "up_to_date",
        ),
        ("only-rc", tag_releases(&["v0.2.0-rc.1"]), "up_to_date"),
        (
            "no-list",
            Box::new(|name, step| {
                if name == "gh" && arg(step, 1) == "list" {
                    return fail(&["HTTP 403: API rate limit exceeded"]);
                }
                hub_release(name, step, false, &ok(&["hub-desktop 0.2.0"]))
            }),
            "download_failed",
        ),
    ];
    for (name, answer, code) in cases {
        let hub = Hub::new(
            &format!("hub-update-self-tag-{name}"),
            Setup {
                tasks_web: false,
                channel: Channel::Tag,
                version: "0.1.0",
                ..Setup::default()
            },
            answer,
        )
        .await;
        hub.post("/api/hub/update-self", "{}").await;
        let job = hub.self_finished().await;
        assert_eq!(part(&job, "native")["result"], code, "{name}: {job}");
        let seen = hub.seen();
        assert_eq!(seen.len(), 1, "{name}: {seen:?}");
        assert!(seen[0].starts_with("gh release list "), "{name}: {seen:?}");
        assert!(hub.apart().is_empty(), "{name}");
        assert!(hub.self_folders().is_empty(), "{name}");
        hub.server.shutdown().await;
    }
}

/// A local build (no commit of a rolling build, no mark of a tag release, also one made with `--release`) never
/// updates itself: the page is told why, and a request runs nothing.
#[tokio::test]
async fn a_local_build_of_the_hub_does_not_update_itself() {
    let hub = Hub::new(
        "hub-update-self-local",
        Setup {
            tasks_web: false,
            channel: Channel::Local,
            ..Setup::default()
        },
        Box::new(|_, _| ok(&["v9.0.0"])),
    )
    .await;
    let doc = hub.updates().await;
    assert_eq!(doc["hub"]["native"], "local_build", "{doc}");
    assert_eq!(doc["hub"]["channel"], "local", "{doc}");
    let reply = hub.post("/api/hub/update-self", "{}").await;
    assert_eq!(reply.status, 409, "{reply:?}");
    assert_eq!(reply.json()["error"]["code"], "not_updatable", "{reply:?}");
    assert!(hub.updates().await["hub"]["job"].is_null());
    assert!(hub.seen().is_empty());
    assert!(hub.apart().is_empty());
    hub.server.shutdown().await;
}

/// The answer of `gh release list` for the hub: one line per release, `<tag> <isPrerelease> <name>`.
fn hub_list(lines: &'static [&'static str]) -> Box<Answer> {
    Box::new(move |name, step| {
        if name == "gh" && arg(step, 1) == "list" {
            ok(lines)
        } else {
            fail(&["unexpected"])
        }
    })
}

#[tokio::test]
async fn the_releases_of_the_hub_are_asked_of_gh_when_the_person_asks_and_nothing_is_downloaded() {
    let hub = Hub::new(
        "hub-check-self",
        Setup {
            tasks_web: false,
            // Also on a workstation: it reads the list, it installs nothing.
            role: Role::Workstation,
            ..Setup::default()
        },
        hub_list(&[
            "v0.9.0 false v0.9.0",
            "v0.10.0 false v0.10.0",
            "v0.11.0 true v0.11.0 rc",
            "latest true Rolling build (abc1234)",
        ]),
    )
    .await;
    let reply = hub.post("/api/hub/check-self", "{}").await;
    assert_eq!(reply.status, 200, "{reply:?}");
    assert_eq!(reply.json()["release"], "v0.10.0", "{reply:?}");
    assert_eq!(reply.json()["build"], "abc1234", "{reply:?}");
    let seen = hub.seen();
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert!(
        seen[0].starts_with("gh release list -R WKDSteve/hub-desktop --exclude-drafts"),
        "{seen:?}"
    );
}

#[tokio::test]
async fn a_hub_of_a_test_asks_no_releases_and_a_gh_that_does_not_answer_is_said() {
    let quiet = Hub::new(
        "hub-check-self-off",
        Setup {
            tasks_web: false,
            ask_releases: false,
            ..Setup::default()
        },
        hub_list(&[]),
    )
    .await;
    let reply = quiet.post("/api/hub/check-self", "{}").await;
    assert_eq!(reply.status, 409, "{reply:?}");
    assert_eq!(reply.json()["error"]["code"], "not_available", "{reply:?}");
    assert!(quiet.seen().is_empty());

    let offline = Hub::new(
        "hub-check-self-offline",
        Setup {
            tasks_web: false,
            ..Setup::default()
        },
        Box::new(|_, _| fail(&["no network"])),
    )
    .await;
    let reply = offline.post("/api/hub/check-self", "{}").await;
    assert_eq!(reply.status, 409, "{reply:?}");
    assert_eq!(reply.json()["error"]["code"], "no_answer", "{reply:?}");
}

/// The lines of a round as tuples.
fn lines_of(report: &Report) -> Vec<(&str, &str, &str, Option<&str>)> {
    report
        .lines
        .iter()
        .map(|l| (l.id, l.part, l.what, l.code))
        .collect()
}

/// The answers a round gets about tasks: the installed program names the commit `aaaaaaa`, the rolling build is
/// `bbbbbbb` and ahead of it, and its release is the one of [`release`] with `attested`. `downloading` runs in the
/// middle of the download.
fn newer_build(attested: Ran, downloading: impl Fn() + Send + Sync + 'static) -> Box<Answer> {
    Box::new(move |name, step| {
        let installed = !step.program.display().to_string().contains("updates");
        match (name, arg(step, 0).as_str(), arg(step, 1).as_str()) {
            ("build", "--version", _) if installed => ok(&["tasks-hub 1.0 (build aaaaaaa)"]),
            ("gh", "release", "view") => ok(&["Rolling build (bbbbbbb)"]),
            ("gh", "api", _) => ok(&["ahead"]),
            ("gh", "attestation", _) => attested.clone(),
            ("gh", "release", _) => {
                downloading();
                release(name, step, false).unwrap_or_else(|| fail(&[]))
            }
            _ => release(name, step, false).unwrap_or_else(|| fail(&[])),
        }
    })
}

fn native_only() -> Setup {
    Setup {
        tasks_native: true,
        tasks_web: false,
        ..Setup::default()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
async fn a_round_installs_the_newer_attested_build_of_a_closed_app_and_nothing_while_no_box_is_ticked(
) {
    let hub = Hub::new(
        "hub-auto-install",
        native_only(),
        newer_build(ok(&["Verification succeeded!"]), || {}),
    )
    .await;
    // Nothing is ticked: nobody is asked, not even the installed program.
    let report = hub.round().await;
    assert!(report.lines.is_empty(), "{report:?}");
    assert!(hub.seen().is_empty(), "{:?}", hub.seen());

    hub.desk.choose(Choice::App("tasks", true)).unwrap();
    let report = hub.round().await;
    assert_eq!(
        lines_of(&report),
        [("tasks", "native", "installed", None)],
        "{:?}",
        hub.seen()
    );
    assert_eq!(report.lines[0].version.as_deref(), Some("bbbbbbb"));
    let seen = hub.seen();
    assert_eq!(seen[0], "build --version", "{seen:?}");
    assert!(
        seen[1].starts_with("gh release view latest -R WKDSteve/tasks-desktop "),
        "{seen:?}"
    );
    assert_eq!(
        seen[2], "gh api repos/WKDSteve/tasks-desktop/compare/aaaaaaa...bbbbbbb --jq .status",
        "{seen:?}"
    );
    assert_eq!(hub.count("gh release download "), 1, "{seen:?}");
    assert_eq!(hub.count("gh attestation verify "), 1, "{seen:?}");
    assert_eq!(seen.last().unwrap(), "build install", "{seen:?}");
    let dir = hub.desk.dir().unwrap();
    let memory = auto_update::state(dir).or_off();
    assert_eq!(
        memory.updated.get("tasks").map(String::as_str),
        Some("bbbbbbb")
    );
    // The page reads what was installed until a person has seen it.
    let view = hub.get("/api/hub/auto-update").await.json();
    assert_eq!(view["updated"]["tasks"], "bbbbbbb", "{view}");
    let reply = hub
        .post("/api/hub/auto-update/settings", r#"{"seen":true}"#)
        .await;
    assert_eq!(reply.status, 200, "{reply:?}");
    let view = hub.get("/api/hub/auto-update").await.json();
    assert_eq!(view["updated"], serde_json::json!({}), "{view}");
    hub.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
async fn an_app_that_starts_while_its_build_is_downloaded_is_not_replaced() {
    // Where the app says what it is doing; known once the machine of the test is there.
    let busy: Arc<Mutex<Option<PathBuf>>> = Arc::new(Mutex::new(None));
    let starts = Arc::clone(&busy);
    let hub = Hub::new(
        "hub-auto-starts",
        native_only(),
        newer_build(ok(&["Verification succeeded!"]), move || {
            if let Some(file) = starts.lock().unwrap().as_ref() {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_secs();
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(file, format!(r#"{{"at":{now},"reason":"idle"}}"#)).unwrap();
            }
        }),
    )
    .await;
    let dir = hub.desk.dir().unwrap().to_path_buf();
    let beat = dir.join(auto_update::BUSY_DIR).join("tasks.json");
    *busy.lock().unwrap() = Some(beat.clone());
    hub.desk.choose(Choice::All(true)).unwrap();

    let report = hub.round().await;
    assert_eq!(
        lines_of(&report),
        [("tasks", "native", "waits", Some("app_open"))],
        "{:?}",
        hub.seen()
    );
    // Downloaded and checked, and then left alone: the installed program was not touched.
    assert_eq!(hub.count("gh release download "), 1, "{:?}", hub.seen());
    assert_eq!(hub.count("build install"), 0, "{:?}", hub.seen());
    let job = hub.finished("tasks").await;
    assert_eq!(job["state"], "skipped", "{job}");
    assert_eq!(part(&job, "native")["result"], "stopped", "{job}");
    let memory = auto_update::state(&dir).or_off();
    assert!(
        memory.failed.is_empty() && memory.updated.is_empty(),
        "{memory:?}"
    );

    // The app is closed again: the next round installs.
    *busy.lock().unwrap() = None;
    std::fs::remove_file(&beat).unwrap();
    let report = hub.round().await;
    assert_eq!(lines_of(&report), [("tasks", "native", "installed", None)]);
    assert_eq!(hub.count("build install"), 1, "{:?}", hub.seen());
    // GitHub was asked once: what it said is kept for the time of a round.
    assert_eq!(hub.count("gh release view "), 1, "{:?}", hub.seen());
    hub.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
async fn without_a_click_a_build_is_never_installed_on_its_sums_alone() {
    // update.require_attestation is not set: a click would install this build with a note.
    let hub = Hub::new(
        "hub-auto-unattested",
        native_only(),
        newer_build(
            fail(&["HTTP 404: Not Found (no attestations found for subject)"]),
            || {},
        ),
    )
    .await;
    hub.desk.choose(Choice::All(true)).unwrap();
    let later = [("tasks", "native", "later", Some("attestation_required"))];
    let report = hub.round().await;
    assert_eq!(lines_of(&report), later, "{:?}", hub.seen());
    assert_eq!(hub.count("build install"), 0, "{:?}", hub.seen());
    let job = hub.finished("tasks").await;
    assert_eq!(job["attestation"], "not_checked", "{job}");
    assert!(job["lines"].to_string().contains("nobody clicked"), "{job}");
    let dir = hub.desk.dir().unwrap();
    let memory = auto_update::state(dir).or_off();
    assert!(memory.failed.is_empty(), "{memory:?}");
    assert_eq!(memory.unchecked["tasks"].version, "bbbbbbb");
    // The next round does not download it again.
    let report = hub.round().await;
    assert_eq!(lines_of(&report), later);
    assert_eq!(hub.count("gh release download "), 1, "{:?}", hub.seen());
    hub.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
async fn a_round_does_each_part_in_a_job_of_its_own() {
    let heads = Mutex::new(0);
    let answers = newer_build(ok(&["Verification succeeded!"]), || {});
    let hub = Hub::new(
        "hub-auto-both",
        Setup {
            tasks_native: true,
            tasks_web: true,
            ..Setup::default()
        },
        Box::new(move |name, step| {
            clean_git(name, step, true, &heads).unwrap_or_else(|| answers(name, step))
        }),
    )
    .await;
    hub.desk.choose(Choice::All(true)).unwrap();
    let report = hub.round().await;
    assert_eq!(
        lines_of(&report),
        [
            ("tasks", "native", "installed", None),
            ("tasks", "web", "updated", None)
        ],
        "{:?}",
        hub.seen()
    );
    assert_eq!(hub.count("git pull "), 1, "{:?}", hub.seen());
    assert_eq!(hub.count("gh release download "), 1, "{:?}", hub.seen());
    assert_eq!(hub.count("build install"), 1, "{:?}", hub.seen());
    hub.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn on_the_workstation_a_round_installs_no_program_and_still_pulls_the_clone() {
    let heads = Mutex::new(0);
    let hub = Hub::new(
        "hub-auto-workstation",
        Setup {
            role: Role::Workstation,
            tasks_native: true,
            tasks_web: true,
            ..Setup::default()
        },
        Box::new(move |name, step| {
            clean_git(name, step, true, &heads).unwrap_or_else(|| fail(&[]))
        }),
    )
    .await;
    hub.desk.choose(Choice::All(true)).unwrap();
    let report = hub.round().await;
    let lines = lines_of(&report);
    assert!(
        lines.contains(&("tasks", "web", "updated", None)),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .all(|l| l.1 == "web" || l == &("tasks", "native", "hint", Some("workstation"))),
        "{lines:?}"
    );
    // Nobody was asked about a program: not the installed one, not GitHub.
    assert!(
        hub.seen().iter().all(|s| s.starts_with("git ")),
        "{:?}",
        hub.seen()
    );
    let view = hub.get("/api/hub/auto-update").await.json();
    assert_eq!(view["no_programs"], "workstation", "{view}");
    hub.server.shutdown().await;
}

#[tokio::test]
async fn the_boxes_are_clear_until_a_person_ticks_them_and_a_broken_choice_is_never_written_over() {
    let hub = Hub::new(
        "hub-auto-route",
        Setup::default(),
        Box::new(|_, _| fail(&[])),
    )
    .await;
    let path = "/api/hub/auto-update";
    let view = hub.get(path).await.json();
    assert_eq!(view["all"], false, "{view}");
    assert_eq!(view["apps"], serde_json::json!({}), "{view}");
    assert_eq!(view["hint_shown"], false, "{view}");
    assert_eq!(view["off"], Value::Null, "{view}");
    assert_eq!(view["no_programs"], Value::Null, "{view}");
    assert_eq!(view["round"], "waiting", "{view}");
    assert_eq!(view["lines"], serde_json::json!([]), "{view}");
    let now = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
    };
    // What the page asks by itself is nobody at the page.
    assert!(hub.desk.left_alone(now()));

    let settings = "/api/hub/auto-update/settings";
    for body in [
        r#"{"id":"tasks","on":true}"#,
        r#"{"all":true}"#,
        r#"{"id":"tasks","on":false}"#,
        r#"{"hint_shown":true}"#,
    ] {
        let reply = hub.post(settings, body).await;
        assert_eq!(reply.status, 200, "{body}: {reply:?}");
        assert_eq!(reply.json()["result"], "saved", "{body}");
    }
    // A person changed something: no round installs for a while.
    assert!(!hub.desk.left_alone(now()));
    let view = hub.get(path).await.json();
    assert_eq!(view["all"], true, "{view}");
    assert_eq!(view["apps"]["tasks"], false, "{view}");
    assert_eq!(view["hint_shown"], true, "{view}");

    for (body, status, code) in [
        ("{}", 400, "bad_request"),
        (r#"{"all":true,"id":"tasks","on":true}"#, 400, "bad_request"),
        (r#"{"id":"tasks"}"#, 400, "bad_request"),
        (r#"{"on":true}"#, 400, "bad_request"),
        (r#"{"hint_shown":false}"#, 400, "bad_request"),
        (r#"{"all":"yes"}"#, 400, "bad_request"),
        (r#"{"all":true,"dir":"C:/"}"#, 400, "bad_request"),
        (r#"{"id":"nope","on":true}"#, 404, "not_found"),
        (r#"{"id":"../tasks","on":true}"#, 404, "not_found"),
    ] {
        let reply = hub.post(settings, body).await;
        assert_eq!(reply.status, status, "{body}: {reply:?}");
        assert_eq!(reply.json()["error"]["code"], code, "{body}");
    }
    let file = hub.desk.dir().unwrap().join(auto_update::FILE);
    let written: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(
        written["apps"],
        serde_json::json!({ "tasks": false }),
        "only an app of the catalog is ever written: {written}"
    );

    // A file a person may want to repair: everything is off, and no box writes over it.
    std::fs::write(&file, "{ \"all\": tru").unwrap();
    let view = hub.get(path).await.json();
    assert_eq!(view["off"], auto_update::NOT_THIS_SHAPE, "{view}");
    assert_eq!(view["all"], false, "{view}");
    let reply = hub.post(settings, r#"{"all":true}"#).await;
    assert_eq!(reply.status, 409, "{reply:?}");
    assert_eq!(reply.json()["error"]["code"], "broken", "{reply:?}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ \"all\": tru");
    // And a round looks at nothing.
    let report = hub.round().await;
    assert_eq!(report.off, Some(auto_update::NOT_THIS_SHAPE));
    assert!(hub.seen().is_empty(), "{:?}", hub.seen());
    hub.server.shutdown().await;
}
