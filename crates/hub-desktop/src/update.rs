//! Updating an app from the hub: the native build from its release, the web variant from its clone.
//!
//! What runs is decided by the catalog and the detection, never by a request: a request names an app
//! (or all of them) and nothing else. The programs are `git` and `gh`, found once on the `PATH` when the hub
//! starts, and the downloaded build itself once it is checked. Each run is a child of the hub through
//! `appkit_core::child` ([`SystemRunner`]): an argv with a working folder, no shell, no console input or window,
//! bound to the hub (it ends with the hub), named in its log, and ended with what it started when its time
//! ([`UpdateConfig::step_timeout`]) is up. No PowerShell and no script of the release is run.
//!
//! - **Web variant** (a clone of `tasks-web`, ...): only a clone on `main` without local changes is touched,
//!   and only by `git pull --ff-only` (no stash, no reset, no rebase). The page is then checked against the
//!   `SHA256SUMS` of the clone, as `start-tasks.cmd /update` does.
//! - **Native build** (an app with a release): only on the private machine ([`Role::installs`]). `gh`
//!   downloads `SHA256SUMS` and the file of the catalog from the rolling build `latest` (the channel the update
//!   badge compares with; `gh` brings its own sign-in for a private repository). The hub checks the file
//!   against `SHA256SUMS` and runs nothing that does not match. Then `gh
//!   attestation verify` says whether the file was built by the rolling workflow of its repository
//!   ([`verdict`]): a file whose attestation does not verify is never run; one that could not be checked (a
//!   build from before attestations, no network, not signed in) is installed with a note, unless
//!   [`UpdateConfig::require_attestation`] says otherwise. The hub is the one checker that was installed before
//!   the release it checks; it writes no Sigstore of its own. Then the hub runs the checked file as the catalog
//!   says ([`catalog::Setup`]): a program of the kit with `install`, which stops, replaces and restarts it (a copy
//!   beside, then a move: a failure leaves the old program); a setup with its own window. What it starts on
//!   purpose (the hub of the app, the app at the end of a setup) stays when it ends. A program that serves a page
//!   (ai-desktop) and runs is refused, the hub cannot stop it.
//!
//! One update at a time, in a queue: "Update all" puts every app that has something to update into it, and
//! a failure of one goes on with the next.
//!
//! - **The hub itself** ([`SELF_ID`], not in its catalog and not part of "Update all"): the same download, sums,
//!   attestation and `--version` as a program of the kit, from the release of [`SELF_REPO`] its channel names
//!   ([`Channel`]): a rolling build from `latest`, a build of a tag release from the newest published tag release
//!   with a higher version (none: up to date), attested by `release.yml`; a local build never updates itself. The
//!   release is chosen by the hub from how it was built, never by the request. Its `install`
//!   stops this hub, so it is not a child of the hub: it is started apart ([`Runner::start_apart`], appkit
//!   `launch`: its own process group, not bound to the hub) and outlives it. The job ends with `handed_over`; what
//!   the install does after that, the page no longer sees (a new hub, a new pairing). The kit's `install` copies
//!   beside and moves over: a failure brings the old hub back. Anything that fails before the hand-over leaves
//!   this hub running as it was. The download folder of a hand-over stays (the install runs from it) and is
//!   removed by the next hub ([`Updater::sweep_self`]). `hub-desktop update` in a terminal takes the same way
//!   ([`Updater::prepare_self`]) and differs in the end alone (`terminal_update.rs`).
//!
//! The page and a terminal never update at the same time: whoever runs an update holds one lock (`update_lock.rs`).

use std::collections::{BTreeMap, VecDeque};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use appkit_core::child::{self, Environment, Leftovers, ProcError, Start};
use serde::Serialize;

use crate::catalog::{self, Entry, Hint, Native, Setup};
use crate::channel::{self as channels, Channel};
use crate::config::Env;
use crate::detect::{AppState, Detector, Run};
use crate::launch::Launcher;
use crate::machine::Role;
use crate::sums::{self, Check};
use crate::update_lock::{self, Held, Refused};

/// How many lines of output a job keeps (the last ones), and how long one line may be.
pub const MAX_LINES: usize = 40;
pub const MAX_LINE: usize = 300;

/// A `SHA256SUMS` is a few lines; a larger one is no list of sums.
const MAX_SUMS: u64 = 64 * 1024;

/// The workflow that builds and attests the rolling build `latest` (appkit `release-kit`), below
/// `<owner>/<repo>/.github/workflows/`.
pub const ROLLING_WORKFLOW: &str = "rolling.yml";

/// The workflow that builds and attests a tag release of the hub (`.github/workflows/release.yml`, appkit
/// `release-kit`), below `<owner>/<repo>/.github/workflows/`.
pub const RELEASE_WORKFLOW: &str = "release.yml";

/// The rolling build: the release an app and a rolling hub are updated from.
pub const ROLLING_TAG: &str = "latest";

/// How many tag releases the update of a hub of a tag release reads (`gh release list --limit`, newest first): fewer
/// than a step keeps lines of ([`MAX_LINES`], the last ones), or the newest would be the ones dropped. The page reads
/// as many (`RELEASES_PER_PAGE` of `ui/src/lib/updates.ts`).
pub const TAG_LIST_LIMIT: usize = 30;

/// How long the question for the releases of the hub may take (a person waits at a button).
pub const RELEASES_TIMEOUT: Duration = Duration::from_secs(30);

/// The releases of the hub as GitHub names them ([`Updater::hub_releases`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct HubReleases {
    /// The newest published tag release `vX.Y.Z`; `None`: there is none.
    pub release: Option<String>,
    /// The commit of the rolling build `latest`, from its title; `None`: it names none.
    pub build: Option<String>,
}

/// What the lines of `gh release list` say (`<tag> <isPrerelease> <name>` each): the newest version tag among the
/// full releases, and the commit of the rolling release's title, `Rolling build (<sha>)`. Anything else in the list
/// is foreign data that names nothing.
#[must_use]
pub fn hub_releases_of<'a>(lines: impl IntoIterator<Item = &'a str>) -> HubReleases {
    let mut tags = Vec::new();
    let mut build = None;
    for line in lines {
        let mut parts = line.splitn(3, ' ');
        let (Some(tag), Some(pre)) = (parts.next(), parts.next()) else {
            continue;
        };
        if pre == "false" {
            tags.push(tag);
        }
        if tag == ROLLING_TAG {
            build = parts.next().and_then(rolling_commit).map(str::to_owned);
        }
    }
    HubReleases {
        // Every version is above 0.0.0, which no release is.
        release: channels::newest_tag_above(tags, "0.0.0"),
        build,
    }
}

/// The commit a title of the rolling release names, `Rolling build (<sha>)`; any other form names none.
fn rolling_commit(title: &str) -> Option<&str> {
    title
        .trim()
        .strip_prefix("Rolling build (")
        .and_then(|rest| rest.strip_suffix(')'))
        .filter(|sha| is_commit(sha))
}

/// A commit id, short or whole (`abc1234dirty`, the build of a changed clone, is none).
pub(crate) fn is_commit(text: &str) -> bool {
    (7..=40).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Whether two commit ids, each short or whole, name the same commit.
pub(crate) fn same_commit(a: &str, b: &str) -> bool {
    let (a, b) = (a.to_ascii_lowercase(), b.to_ascii_lowercase());
    is_commit(&a) && is_commit(&b) && (a.starts_with(&b) || b.starts_with(&a))
}

/// Where the newest release of its channel stands to the hub ([`Updater::look_for_newer`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stand {
    /// It is newer: its name, for a person.
    Newer(String),
    /// Nothing is newer than the hub: why, as a sentence.
    Current(String),
    /// It cannot be told: why, as a sentence.
    Unknown(String),
}

/// What `gh attestation verify` came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The file was built by the workflow of its repository.
    Attested,
    /// `gh` says the attestation is wrong: the file is not what that workflow built.
    Wrong,
    /// GitHub has no attestation for the file.
    Missing,
    /// It could not be checked (no attestation, no network, not signed in, out of time): the line that says
    /// why, if there is one.
    NotChecked(Option<String>),
}

/// The verdict of a run of `gh attestation verify`. Only what `gh` itself calls a failed verification is
/// [`Verdict::Wrong`], as in the install scripts of the release kit: anything else is no "no".
#[must_use]
pub fn verdict(ran: &Ran) -> Verdict {
    if ran.ok() {
        return Verdict::Attested;
    }
    let said = ran.lines.join("\n").to_lowercase();
    let wrong = [
        "verification failed",
        "mismatch",
        "does not match",
        "doesn't match",
    ]
    .iter()
    .any(|sign| said.contains(sign));
    if wrong && ran.code.is_some() {
        Verdict::Wrong
    } else if ran.code.is_some() && said.contains("http 404") && said.contains("/attestations/") {
        Verdict::Missing
    } else {
        Verdict::NotChecked(ran.lines.iter().find(|l| !l.trim().is_empty()).cloned())
    }
}

/// The list of the sums of a release (appkit `release-kit`).
pub const SUMS_FILE: &str = "SHA256SUMS";

/// How much one output stream of a step may write before the step is ended: a download or an install says a
/// few lines.
pub const MAX_OUTPUT: usize = 4 * 1024 * 1024;

/// Who starts the steps, as the log of the hub names it.
const CALLER: &str = "hub-desktop update";

/// The key of the update of the hub itself (its job and its download folders): the name of its app.
pub const SELF_ID: &str = "hub-desktop";

/// The repository whose rolling build is the hub.
pub const SELF_REPO: &str = "WKDSteve/hub-desktop";

/// The file of the hub for Windows, in the rolling build (`.github/workflows/rolling.yml`) and, beside its archive,
/// in a tag release (`.github/workflows/release.yml`).
pub const SELF_FILE: &str = "hub-desktop-windows-x86_64.exe";

/// What the hub knows of itself: the release it is a build of, and its version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelfBuild {
    pub channel: Channel,
    /// `X.Y.Z`, as `hello` says it.
    pub version: String,
    /// The commit it was built from, if the build names one (`abc1234`, or `abc1234dirty` from a changed clone).
    pub build: Option<String>,
}

impl SelfBuild {
    /// This program, in the channel `channel` names (see [`Channel::of`]).
    #[must_use]
    pub fn this(channel: Channel) -> Self {
        Self {
            channel,
            version: crate::VERSION.to_owned(),
            build: crate::BUILD.filter(|b| !b.is_empty()).map(str::to_owned),
        }
    }
}

/// One program run of an update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub cwd: PathBuf,
    /// What happens to a process the step started and left running when it ended by itself: `End` (a call of
    /// git or gh), `Keep` (an install, which brings the hub of its app back, or a setup that starts its app).
    /// When the time is up, everything it started is ended either way.
    pub leftovers: Leftovers,
    /// Variables of this step alone, over the environment every step has; `None` takes one away.
    pub env: Vec<(OsString, Option<OsString>)>,
}

impl Step {
    pub(crate) fn new(program: &Path, args: &[&std::ffi::OsStr], cwd: &Path) -> Self {
        Self {
            program: program.to_path_buf(),
            args: args.iter().map(|a| (*a).to_owned()).collect(),
            cwd: cwd.to_path_buf(),
            leftovers: Leftovers::End,
            env: Vec::new(),
        }
    }

    /// The same step with the variable `name` set, or taken away (`None`).
    pub(crate) fn with_env(mut self, name: &str, value: Option<&str>) -> Self {
        self.env.push((name.into(), value.map(OsString::from)));
        self
    }

    /// The same step, leaving running what it started on purpose.
    pub(crate) fn keeping(mut self) -> Self {
        self.leftovers = Leftovers::Keep;
        self
    }

    /// The line a job shows for the step: the name of the program and its arguments, a path of the machine as
    /// the name of its file (the page gets no folder of the machine).
    fn shown(&self) -> String {
        let name = self
            .program
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let args: Vec<_> = self
            .args
            .iter()
            .map(|a| {
                let path = Path::new(a);
                match path.file_name() {
                    Some(file) if path.is_absolute() => file.to_string_lossy(),
                    _ => a.to_string_lossy(),
                }
            })
            .collect();
        clean_line(format!("$ {name} {}", args.join(" ")).as_bytes())
    }
}

/// How a step ended.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ran {
    /// The exit code; `None`: it was ended because its time was up (or by a signal).
    pub code: Option<i32>,
    /// What it printed, stdout and stderr, cleaned ([`clean_line`]).
    pub lines: Vec<String>,
    /// It was ended because its time was up (a setup whose window nobody finished).
    pub timed_out: bool,
}

impl Ran {
    #[must_use]
    pub fn ok(&self) -> bool {
        self.code == Some(0)
    }
}

/// Runs the steps of an update. The program has [`SystemRunner`]; a test has one that answers.
pub trait Runner: Send + Sync {
    /// Run `step` to its end, or end it after `timeout`.
    ///
    /// # Errors
    ///
    /// The program could not be started.
    fn run(&self, step: &Step, timeout: Duration) -> Result<Ran, String>;

    /// As [`Runner::run`], and every line goes to `on_line` as soon as it is there: an install that takes minutes shows
    /// what it says while it runs. A runner without a live view gives its lines at the end.
    ///
    /// # Errors
    ///
    /// The program could not be started.
    fn run_lines(
        &self,
        step: &Step,
        timeout: Duration,
        on_line: &(dyn Fn(String) + Send + Sync),
    ) -> Result<Ran, String> {
        let ran = self.run(step, timeout)?;
        for line in &ran.lines {
            on_line(line.clone());
        }
        Ok(ran)
    }

    /// Start `step` apart from the hub and do not wait for it: a process that outlives the hub (the `install` of
    /// the hub itself, which stops it). A runner that cannot does not start it.
    ///
    /// # Errors
    ///
    /// The program could not be started.
    fn start_apart(&self, step: &Step) -> Result<(), String> {
        Err(format!(
            "not started: this runner starts nothing apart ({})",
            step.program.display()
        ))
    }
}

/// A line of output as the page gets it: text, without escape sequences and control characters (a tab
/// is a space), at most [`MAX_LINE`] characters.
#[must_use]
pub fn clean_line(raw: &[u8]) -> String {
    let text = String::from_utf8_lossy(raw);
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            // An escape sequence of a terminal (`ESC [ ... letter`, or `ESC` and one character).
            if chars.peek() == Some(&'[') {
                chars.next();
                for c in chars.by_ref() {
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
            } else {
                chars.next();
            }
            continue;
        }
        if c == '\t' {
            out.push(' ');
        } else if !c.is_control() {
            out.push(c);
        }
        if out.chars().count() >= MAX_LINE {
            break;
        }
    }
    out.trim_end().to_owned()
}

/// The last [`MAX_LINES`] lines.
#[derive(Default)]
struct Tail(VecDeque<String>);

impl Tail {
    fn push(&mut self, line: String) {
        if self.0.len() == MAX_LINES {
            self.0.pop_front();
        }
        self.0.push_back(line);
    }
}

/// The programs of the machine, as children of the hub through `appkit_core::child`: an argv, stdin empty, the
/// output in pipes, no console window, bound to the hub (a job object on Windows, a process group elsewhere: a step
/// whose time is up ends with everything it started, and a hub that ends leaves no step behind), its start named
/// in the log of the hub.
pub struct SystemRunner;

impl SystemRunner {
    /// The environment of a step: the hub's, and nobody answers a question (git and gh must fail instead of
    /// asking). `PSModulePath` is not handed on: a program that starts Windows PowerShell would load the
    /// modules of PowerShell 7 with it (a hub started from a pwsh terminal); git and gh do not read it.
    fn environment(step: &Step) -> Environment {
        let mut set: Vec<(OsString, OsString)> = [
            ("GIT_TERMINAL_PROMPT", "0"),
            ("GH_PROMPT_DISABLED", "1"),
            ("GH_NO_UPDATE_NOTIFIER", "1"),
        ]
        .iter()
        .map(|(k, v)| ((*k).into(), (*v).into()))
        .collect();
        let mut remove = vec!["PSModulePath".into()];
        for (name, value) in &step.env {
            match value {
                Some(value) => set.push((name.clone(), value.clone())),
                None => remove.push(name.clone()),
            }
        }
        Environment::Inherited { set, remove }
    }
}

/// Run `future` to its end on a thread of its own with a runtime of its own, so that a caller may block inside
/// a runtime (`spawn_blocking`) and outside of one (a test).
pub(crate) fn block_on<T: Send>(
    future: impl std::future::Future<Output = T> + Send,
) -> Result<T, String> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("update-step".to_owned())
            .spawn_scoped(scope, || {
                tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map(|runtime| runtime.block_on(future))
                    .map_err(|e| format!("no runtime for the step: {e}"))
            })
            .map_err(|e| format!("no thread for the step: {e}"))?
            .join()
            .map_err(|_| "the step broke off".to_owned())?
    })
}

impl Runner for SystemRunner {
    fn run(&self, step: &Step, timeout: Duration) -> Result<Ran, String> {
        self.run_lines(step, timeout, &|_| {})
    }

    fn run_lines(
        &self,
        step: &Step,
        timeout: Duration,
        on_line: &(dyn Fn(String) + Send + Sync),
    ) -> Result<Ran, String> {
        if !step.program.is_absolute() || !step.program.is_file() {
            return Err(format!(
                "not started: {} is not an absolute path to a file",
                step.program.display()
            ));
        }
        if !step.cwd.is_absolute() || !step.cwd.is_dir() {
            return Err(format!(
                "not started: {} is not an absolute path to a folder",
                step.cwd.display()
            ));
        }
        let run = child::Run {
            start: Start::new(CALLER, &step.program)
                .args(&step.args)
                .cwd(&step.cwd)
                .env(Self::environment(step)),
            stdin: Vec::new(),
            timeout,
            max_stdout: MAX_OUTPUT,
            max_stderr: MAX_OUTPUT,
            leftovers: step.leftovers,
        };
        let tail = Mutex::new(Tail::default());
        let ended = block_on(child::run_lines(run, |_, line| {
            let line = clean_line(line.as_bytes());
            on_line(line.clone());
            if let Ok(mut tail) = tail.lock() {
                tail.push(line);
            }
        }))?;
        let mut tail = tail.into_inner().unwrap_or_default();
        let mut timed_out = false;
        let code = match ended {
            Ok(code) => code,
            Err(ProcError::Spawn(e)) => {
                return Err(format!("could not start {}: {e}", step.program.display()));
            }
            Err(failure) => {
                let why = match failure {
                    ProcError::Timeout(_) => {
                        timed_out = true;
                        "the step took too long"
                    }
                    ProcError::TooLarge { .. } => "the step wrote too much",
                    _ => "its output could not be read",
                };
                tail.push(format!("(ended: {why})"));
                None
            }
        };
        Ok(Ran {
            code,
            lines: tail.0.into(),
            timed_out,
        })
    }

    /// Through appkit `launch`, as the hub starts an app: an argv, the null device for stdin, stdout and stderr, its
    /// own process group, no window asked for (the release is a window program), not bound to the hub.
    fn start_apart(&self, step: &Step) -> Result<(), String> {
        if !step.program.is_absolute() || !step.program.is_file() {
            return Err(format!(
                "not started: {} is not an absolute path to a file",
                step.program.display()
            ));
        }
        let args = step
            .args
            .iter()
            .map(|a| a.to_str().ok_or("not started: an argument is not text"))
            .collect::<Result<Vec<&str>, _>>()?;
        appkit_hub::launch::spawn(
            &step.program,
            &args,
            &appkit_hub::launch::LaunchOpts {
                cwd: &step.cwd,
                window: appkit_hub::launch::Window::Default,
            },
        )
        .map(|_| ())
    }
}

/// The programs an update runs, found when the hub starts.
#[derive(Debug, Clone, Default)]
pub struct Tools {
    pub git: Option<PathBuf>,
    pub gh: Option<PathBuf>,
}

impl Tools {
    /// `git` and `gh` in a folder of the `PATH` that is an absolute folder of this machine.
    #[must_use]
    pub fn find(env: &Env) -> Self {
        Self {
            git: on_path(env, "git"),
            gh: on_path(env, "gh"),
        }
    }
}

/// The program `name` (with the suffix of programs of this system) in the first folder of the `PATH` that is an
/// absolute folder of this machine and has it.
pub(crate) fn on_path(env: &Env, name: &str) -> Option<PathBuf> {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    env.get("PATH")
        .map(|p| std::env::split_paths(p).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .filter_map(crate::paths::usable_root)
        .map(|d| d.join(&file))
        .find(|f| f.is_file())
}

/// What an update may do on this machine.
#[derive(Debug, Clone)]
pub struct UpdateConfig {
    pub role: Role,
    pub tools: Tools,
    /// Where a release is downloaded to (a folder of its own per run, removed afterwards); none: no native
    /// update.
    pub work: Option<PathBuf>,
    /// How long one step may take: a download, a pull, an install.
    pub step_timeout: Duration,
    /// How long the check of an attestation may take; out of time is "not checked".
    pub attest_timeout: Duration,
    /// A build whose attestation could not be checked is not installed (`update.require_attestation` in
    /// `config.json`; off: it is installed with a note).
    pub require_attestation: bool,
    /// The hub was installed with `install --no-path`: its own update leaves the `PATH` of the user alone too.
    pub no_path: bool,
    /// How long after a hand-over the hub may still be there before the install counts as failed.
    pub hand_over_wait: Duration,
    /// The hub itself: where its update comes from. A local build unless told ([`UpdateConfig::for_hub`]).
    pub hub: SelfBuild,
    /// A person may ask which releases of the hub there are (`gh release list`). Off unless told: a hub of a test
    /// must not ask GitHub.
    pub ask_releases: bool,
}

impl UpdateConfig {
    #[must_use]
    pub fn new(role: Role, tools: Tools, work: Option<PathBuf>) -> Self {
        Self {
            role,
            tools,
            work,
            step_timeout: Duration::from_secs(600),
            attest_timeout: Duration::from_secs(60),
            require_attestation: false,
            no_path: false,
            hand_over_wait: crate::update_lock::HAND_OVER,
            hub: SelfBuild::this(Channel::Local),
            ask_releases: false,
        }
    }

    /// The releases of the hub may be asked for ([`UpdateConfig::ask_releases`]).
    #[must_use]
    pub fn asking_releases(mut self, ask: bool) -> Self {
        self.ask_releases = ask;
        self
    }

    /// With what the hub knows of itself (its channel and version).
    #[must_use]
    pub fn for_hub(mut self, hub: SelfBuild) -> Self {
        self.hub = hub;
        self
    }

    /// With `update.require_attestation` of `config.json`.
    #[must_use]
    pub fn requiring_attestation(mut self, require: bool) -> Self {
        self.require_attestation = require;
        self
    }

    /// With the choice of the person at `install` ([`UpdateConfig::no_path`]).
    #[must_use]
    pub fn without_path(mut self, no_path: bool) -> Self {
        self.no_path = no_path;
        self
    }

    /// With another [`UpdateConfig::hand_over_wait`].
    #[must_use]
    pub fn handing_over_within(mut self, wait: Duration) -> Self {
        self.hand_over_wait = wait;
        self
    }

    /// Nothing can be updated: no programs, no folder, not the private machine.
    #[must_use]
    pub fn none() -> Self {
        Self::new(Role::Unclear, Tools::default(), None)
    }
}

/// Whether a part of an app can be updated: `Ok`, or the code of why not.
pub type Can = Result<(), &'static str>;

/// What an update of an app would touch: its native build and its web variant, where they are installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    pub native: Option<Can>,
    pub web: Option<Can>,
}

impl Plan {
    #[must_use]
    pub fn of(state: &AppState, cfg: &UpdateConfig) -> Self {
        let entry = state.entry;
        let native = (entry.native.is_some() && state.native.is_some()).then(|| {
            match cfg.role {
                Role::Workstation => return Err("workstation"),
                Role::Unclear => return Err("role_unclear"),
                Role::Private => {}
            }
            if !cfg!(windows) {
                return Err("windows_only");
            }
            if entry.install.hint != Hint::Release {
                return Err("no_release");
            }
            if entry.install.file.is_none() {
                return Err("no_release_file");
            }
            // A setup of the catalog, and `install` only for a program of the kit.
            match (entry.install.setup, entry.native) {
                (Some(Setup::Program), Some(Native::AppKitHub { .. }))
                | (Some(Setup::Nsis | Setup::Inno), _) => {}
                _ => return Err("no_installer"),
            }
            if cfg.tools.gh.is_none() {
                return Err("no_gh");
            }
            if cfg.work.is_none() {
                return Err("no_work_folder");
            }
            Ok(())
        });
        let web = state.web.is_some().then(|| {
            if cfg.tools.git.is_none() {
                return Err("no_git");
            }
            Ok(())
        });
        Self { native, web }
    }

    /// Whether anything of it can be updated.
    #[must_use]
    pub fn any(&self) -> bool {
        self.native == Some(Ok(())) || self.web == Some(Ok(()))
    }

    /// Why nothing can: the first reason, or that nothing of the app is installed.
    #[must_use]
    pub fn why_not(&self) -> &'static str {
        [self.native, self.web]
            .into_iter()
            .flatten()
            .find_map(Result::err)
            .unwrap_or("not_installed")
    }
}

fn can_word(can: Option<Can>) -> Option<&'static str> {
    can.map(|c| c.err().unwrap_or("ready"))
}

/// Where a job is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Queued,
    Running,
    /// Every part that could be updated was.
    Done,
    /// A part failed (what the others did is in `parts`).
    Failed,
    /// Nothing could be done on this machine (all parts were refused).
    Skipped,
}

/// What came of one part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The clone moved to a newer commit.
    Updated,
    /// The clone had the newest commit already.
    UpToDate,
    /// The build of the release was installed.
    Installed,
    /// The checked build of the hub was started to install itself, apart from this hub, which it stops.
    HandedOver,
    /// Not tried here (the machine, a missing program): the code says why.
    Skipped(&'static str),
    Failed(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PartView {
    /// `native` or `web`.
    pub part: &'static str,
    /// `ok`, `skipped` or `failed`.
    pub outcome: &'static str,
    /// `updated`, `up_to_date`, `installed`, `handed_over`, or the code of why not.
    pub result: &'static str,
}

impl PartView {
    fn of(part: &'static str, outcome: Outcome) -> Self {
        let (outcome, result) = match outcome {
            Outcome::Updated => ("ok", "updated"),
            Outcome::UpToDate => ("ok", "up_to_date"),
            Outcome::Installed => ("ok", "installed"),
            Outcome::HandedOver => ("ok", "handed_over"),
            Outcome::Skipped(code) => ("skipped", code),
            Outcome::Failed(code) => ("failed", code),
        };
        Self {
            part,
            outcome,
            result,
        }
    }
}

/// An update of one app as the page gets it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JobView {
    pub state: JobState,
    /// What it does now (`downloading`, `pulling`, ...), while it runs.
    pub step: Option<&'static str>,
    pub parts: Vec<PartView>,
    /// The last lines of what the steps printed.
    pub lines: Vec<String>,
    /// The page of the web variant changed: an open one should be reloaded.
    pub reload: bool,
    /// What the check of the attestation of the native build came to: `attested`, `not_checked` or `failed`;
    /// none: it did not get that far, or there is no native part.
    pub attestation: Option<&'static str>,
}

impl JobView {
    fn queued() -> Self {
        Self {
            state: JobState::Queued,
            step: None,
            parts: Vec::new(),
            lines: Vec::new(),
            reload: false,
            attestation: None,
        }
    }

    fn active(&self) -> bool {
        matches!(self.state, JobState::Queued | JobState::Running)
    }

    /// The install of the hub itself was handed over: it stops this hub, and nothing is asked of it again.
    fn handed_over(&self) -> bool {
        self.parts.iter().any(|p| p.result == "handed_over")
    }
}

/// What an app can do about updates here, and its last job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpdateView {
    pub id: &'static str,
    /// `ready`, the code of why not, or `null` when the native app is not installed.
    pub native: Option<&'static str>,
    pub web: Option<&'static str>,
    pub job: Option<JobView>,
}

/// What the hub can do about an update of itself here, and its last job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SelfView {
    /// `ready`, or the code of why not.
    pub native: &'static str,
    pub job: Option<JobView>,
    /// The release the hub is a build of: what the page compares (a commit, or a version among the tag releases).
    pub channel: Channel,
    pub version: String,
}

/// What a request for an update came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Queued {
    Queued,
    /// An update of the app is queued or running already.
    Already,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateError {
    UnknownApp,
    /// Nothing of the app can be updated here: the code says why.
    NotUpdatable(&'static str),
}

/// A release to download from: its tag and the workflow that built and attested it.
struct Release<'a> {
    tag: &'a str,
    workflow: &'static str,
    /// Its build is installed only with an attestation that verifies; off: with a note on its sums alone.
    strict: bool,
}

#[derive(Default)]
struct Inner {
    jobs: BTreeMap<&'static str, JobView>,
    queue: VecDeque<&'static str>,
    working: bool,
    /// The queued jobs nobody clicked for ([`Updater::request_part`]).
    wants: BTreeMap<&'static str, Want>,
}

/// The part of an app a job without a click updates: never both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Only {
    Native,
    Web,
}

/// The question a job asks directly before it replaces a program: answer `true` to go on.
pub type Question = tokio::sync::oneshot::Sender<bool>;

/// A job nobody clicked for, as its asker sees it ([`Updater::request_part`]).
pub struct Asked {
    /// The job asks here once, after the download and its checks and before anything of the installed app is
    /// replaced. It waits for the answer as long as it takes, and no step of it runs meanwhile, so no time
    /// limit of a step runs out. An asker that is gone is a "no".
    pub question: tokio::sync::mpsc::UnboundedReceiver<Question>,
    /// The parts of the job when it has ended.
    pub done: tokio::sync::oneshot::Receiver<Vec<PartView>>,
}

/// The other end of [`Asked`], kept with the job.
struct Want {
    only: Only,
    question: tokio::sync::mpsc::UnboundedSender<Question>,
    done: tokio::sync::oneshot::Sender<Vec<PartView>>,
}

/// Why a job that asked was not allowed to replace the program.
pub const STOPPED: &str = "stopped";

impl Inner {
    /// The install of the hub itself was handed over ([`Updater::replaced`]).
    fn replaced(&self) -> bool {
        self.jobs.get(SELF_ID).is_some_and(JobView::handed_over)
    }
}

/// Why an update is not run: the hub hands over to its new build, which stops it.
const HUB_UPDATING: &str = "hub_updating";

/// Removes a download folder when the run ends, however it ends, unless it is kept.
pub(crate) struct Scrap(Option<PathBuf>);

impl Scrap {
    /// The folder stays: a program started from it still runs.
    fn keep(mut self) {
        self.0 = None;
    }
}

impl Drop for Scrap {
    fn drop(&mut self) {
        if let Some(dir) = &self.0 {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

pub struct Updater {
    detector: Arc<Detector>,
    launcher: Arc<Launcher>,
    cfg: UpdateConfig,
    runner: Arc<dyn Runner>,
    inner: Mutex<Inner>,
    /// Who else hears every line of an update (the terminal); the page reads the lines of a job.
    voice: Option<Voice>,
    /// Updates without a click: the choice of the person and what the rounds came to (`auto_host.rs`). None:
    /// this hub has none (most hubs of a test).
    desk: Option<Arc<crate::auto_host::Desk>>,
}

/// Takes the lines of an update as they come.
pub type Voice = Box<dyn Fn(&str) + Send + Sync>;

/// A new build of the hub that is checked and runs, before its `install` ([`Updater::prepare_self`],
/// `Updater::build_self`).
pub struct Prepared {
    pub program: PathBuf,
    /// The folder its `install` runs in.
    pub dir: PathBuf,
    /// What it says to `--version`.
    pub version: String,
    /// The download folder, removed with this unless the install was handed over; none for a build of a clone.
    pub(crate) scrap: Option<Scrap>,
}

/// The heads of a clone before and after its pull ([`Updater::pull_clone`]).
pub(crate) struct Pulled {
    before: Option<String>,
    after: Option<String>,
}

impl Updater {
    #[must_use]
    pub fn new(
        detector: Arc<Detector>,
        launcher: Arc<Launcher>,
        cfg: UpdateConfig,
        runner: Arc<dyn Runner>,
    ) -> Self {
        Self {
            detector,
            launcher,
            cfg,
            runner,
            inner: Mutex::new(Inner::default()),
            voice: None,
            desk: None,
        }
    }

    /// With the choice of the person about updates without a click.
    #[must_use]
    pub fn with_desk(mut self, desk: Arc<crate::auto_host::Desk>) -> Self {
        self.desk = Some(desk);
        self
    }

    #[must_use]
    pub fn desk(&self) -> Option<&Arc<crate::auto_host::Desk>> {
        self.desk.as_ref()
    }

    /// Every line of an update goes to `voice` as well, as soon as it is there.
    #[must_use]
    pub fn heard_by(mut self, voice: Voice) -> Self {
        self.voice = Some(voice);
        self
    }

    /// What it may do here, and what the hub knows of itself.
    #[must_use]
    pub fn config(&self) -> &UpdateConfig {
        &self.cfg
    }

    /// The lock every update holds while it runs (`update_lock.rs`). `Ok(None)`: this hub has no folder for it, and so
    /// installs nothing either.
    ///
    /// # Errors
    ///
    /// The code of why the update must not run now.
    pub fn lock(&self) -> Result<Option<Held>, &'static str> {
        let Some(work) = &self.cfg.work else {
            return Ok(None);
        };
        match update_lock::take(work) {
            Ok(held) => Ok(Some(held)),
            Err(Refused::Busy) => Err("update_elsewhere"),
            Err(Refused::Failed(why)) => {
                eprintln!("the lock of the updates: {why}");
                Err("no_work_folder")
            }
        }
    }

    /// An updater that can update nothing (the tests of other routes).
    #[must_use]
    pub fn disabled(detector: Arc<Detector>, launcher: Arc<Launcher>) -> Self {
        Self::new(
            detector,
            launcher,
            UpdateConfig::none(),
            Arc::new(SystemRunner),
        )
    }

    /// Every app that is listed, with what can be updated and its last job.
    pub async fn views(&self) -> Vec<UpdateView> {
        let apps = self.detector.apps().await;
        let jobs = self
            .inner
            .lock()
            .map(|inner| inner.jobs.clone())
            .unwrap_or_default();
        apps.iter()
            .map(|state| {
                let plan = Plan::of(state, &self.cfg);
                UpdateView {
                    id: state.entry.id,
                    native: can_word(plan.native),
                    web: can_word(plan.web),
                    job: jobs.get(state.entry.id).cloned(),
                }
            })
            .collect()
    }

    /// Queue an update of one app.
    ///
    /// # Errors
    ///
    /// [`UpdateError`]: nothing was queued.
    pub async fn request(self: &Arc<Self>, id: &str) -> Result<Queued, UpdateError> {
        let entry = catalog::find(id)
            .filter(|e| !self.detector.hides(e.id))
            .ok_or(UpdateError::UnknownApp)?;
        if self.replaced() {
            return Err(UpdateError::NotUpdatable(HUB_UPDATING));
        }
        let plan = Plan::of(&self.detector.look_one(entry).await, &self.cfg);
        if !plan.any() {
            return Err(UpdateError::NotUpdatable(plan.why_not()));
        }
        Ok(if self.enqueue(&[entry.id]) == 1 {
            Queued::Queued
        } else {
            Queued::Already
        })
    }

    /// Queue an update of every listed app that has something to update; the number newly queued.
    pub async fn request_all(self: &Arc<Self>) -> usize {
        if self.replaced() {
            return 0;
        }
        let apps = self.detector.apps().await;
        let ids: Vec<&'static str> = apps
            .iter()
            .filter(|state| Plan::of(state, &self.cfg).any())
            .map(|state| state.entry.id)
            .collect();
        self.enqueue(&ids)
    }

    /// Queue an update of one part of `id` that nobody clicked for. Its native part is installed only with an
    /// attestation that verifies, whatever `update.require_attestation` says, and only after a "yes" to its
    /// question ([`Asked::question`]). `None`: an update of the app is queued or running already, or the hub
    /// is on its way out.
    #[must_use]
    pub fn request_part(self: &Arc<Self>, id: &'static str, only: Only) -> Option<Asked> {
        let mut inner = self.inner.lock().ok()?;
        if inner.replaced()
            || inner
                .jobs
                .get(id)
                .is_some_and(|job| job.active() || job.handed_over())
        {
            return None;
        }
        let (question, asked) = tokio::sync::mpsc::unbounded_channel();
        let (done, ended) = tokio::sync::oneshot::channel();
        inner.wants.insert(
            id,
            Want {
                only,
                question,
                done,
            },
        );
        inner.jobs.insert(id, JobView::queued());
        inner.queue.push_back(id);
        if !inner.working {
            inner.working = true;
            let this = Arc::clone(self);
            tokio::spawn(async move { this.work().await });
        }
        Some(Asked {
            question: asked,
            done: ended,
        })
    }

    /// Whether an update is queued or running, the one of `besides` not counted.
    #[must_use]
    pub fn active_besides(&self, besides: Option<&str>) -> bool {
        self.inner.lock().is_ok_and(|inner| {
            inner
                .jobs
                .iter()
                .any(|(id, job)| Some(*id) != besides && job.active())
        })
    }

    /// The install of a new build of this hub was handed over: it stops this hub soon. An update of an app started
    /// now would be a child of a hub on its way out, ended with it in the middle of its install.
    fn replaced(&self) -> bool {
        self.inner
            .lock()
            .map(|inner| inner.replaced())
            .unwrap_or(false)
    }

    /// Whether the hub can update itself here: as the native part of a program of the kit, on this machine.
    ///
    /// # Errors
    ///
    /// The code of why not.
    pub fn self_can(&self) -> Can {
        match self.cfg.role {
            Role::Workstation => return Err("workstation"),
            Role::Unclear => return Err("role_unclear"),
            Role::Private => {}
        }
        if self.cfg.hub.channel == Channel::Local {
            return Err("local_build");
        }
        if !cfg!(windows) {
            return Err("windows_only");
        }
        if self.cfg.tools.gh.is_none() {
            return Err("no_gh");
        }
        if self.cfg.work.is_none() {
            return Err("no_work_folder");
        }
        Ok(())
    }

    /// What the hub can do about an update of itself, and its last job.
    #[must_use]
    pub fn self_view(&self) -> SelfView {
        let job = self
            .inner
            .lock()
            .ok()
            .and_then(|inner| inner.jobs.get(SELF_ID).cloned());
        SelfView {
            native: self.self_can().err().unwrap_or("ready"),
            job,
            channel: self.cfg.hub.channel,
            version: self.cfg.hub.version.clone(),
        }
    }

    /// The releases of the hub that GitHub names, asked with `gh` when a person presses the button. Nothing is
    /// downloaded or run, on any machine.
    ///
    /// # Errors
    ///
    /// The code of why there is no answer: `not_available` (this hub asks nothing), `no_gh`, `no_work_folder` or
    /// `no_answer` (GitHub did not answer as `gh` needs it: offline, not signed in, rate limited).
    pub async fn hub_releases(&self) -> Result<HubReleases, &'static str> {
        if !self.cfg.ask_releases {
            return Err("not_available");
        }
        let gh = self.cfg.tools.gh.clone().ok_or("no_gh")?;
        let work = self.cfg.work.clone().ok_or("no_work_folder")?;
        std::fs::create_dir_all(&work).map_err(|_| "no_work_folder")?;
        let limit = TAG_LIST_LIMIT.to_string();
        let step = Step::new(
            &gh,
            &[
                "release".as_ref(),
                "list".as_ref(),
                "-R".as_ref(),
                SELF_REPO.as_ref(),
                "--exclude-drafts".as_ref(),
                "--limit".as_ref(),
                limit.as_ref(),
                "--json".as_ref(),
                "tagName,isPrerelease,name".as_ref(),
                "--jq".as_ref(),
                ".[] | [.tagName, (.isPrerelease | tostring), .name] | join(\" \")".as_ref(),
            ],
            &work,
        );
        let runner = Arc::clone(&self.runner);
        let ran = tokio::task::spawn_blocking(move || runner.run(&step, RELEASES_TIMEOUT))
            .await
            .unwrap_or_else(|_| Err("the step stopped unexpectedly".to_owned()));
        match ran {
            Ok(ran) if ran.ok() => Ok(hub_releases_of(ran.lines.iter().map(String::as_str))),
            Ok(_) => Err("no_answer"),
            Err(why) => {
                eprintln!("releases of the hub: {why}");
                Err("no_answer")
            }
        }
    }

    /// Queue an update of the hub itself, after what is queued already. One that was handed over is not asked again
    /// ([`Queued::Already`]): its install stops this hub, a second one would race it.
    ///
    /// # Errors
    ///
    /// [`UpdateError::NotUpdatable`]: it cannot update itself here; nothing was queued.
    pub fn request_self(self: &Arc<Self>) -> Result<Queued, UpdateError> {
        self.self_can().map_err(UpdateError::NotUpdatable)?;
        Ok(if self.enqueue(&[SELF_ID]) == 1 {
            Queued::Queued
        } else {
            Queued::Already
        })
    }

    /// A hub starts: a hand-over before it is over, and the download folder its install ran from can go. Nothing is
    /// touched while an update runs elsewhere (its install may be what started this hub, from that folder).
    pub fn sweep_self(&self) {
        let Some(work) = self.cfg.work.as_deref().filter(|w| w.is_dir()) else {
            return;
        };
        if let Ok(_held) = update_lock::after_hand_over(work) {
            self.sweep();
        }
    }

    /// Remove the download folders an update of the hub itself left (its install ran from them). One that is still
    /// in use stays, for the next time. Only for who holds the lock.
    fn sweep(&self) {
        let Some(work) = &self.cfg.work else {
            return;
        };
        let Ok(entries) = std::fs::read_dir(work) else {
            return;
        };
        let prefix = format!("{SELF_ID}-");
        for entry in entries.flatten() {
            let ours = entry.file_name().to_string_lossy().starts_with(&prefix);
            if ours && entry.file_type().is_ok_and(|t| t.is_dir()) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }

    fn enqueue(self: &Arc<Self>, ids: &[&'static str]) -> usize {
        let Ok(mut inner) = self.inner.lock() else {
            return 0;
        };
        let mut added = 0;
        for id in ids {
            // Nothing new after a hand-over (see `replaced`), the hub itself included.
            if inner.replaced() {
                break;
            }
            if inner
                .jobs
                .get(id)
                .is_some_and(|job| job.active() || job.handed_over())
            {
                continue;
            }
            inner.jobs.insert(id, JobView::queued());
            inner.queue.push_back(id);
            added += 1;
        }
        if added > 0 && !inner.working {
            inner.working = true;
            let this = Arc::clone(self);
            tokio::spawn(async move { this.work().await });
        }
        added
    }

    /// One job after the other, until the queue is empty.
    async fn work(self: Arc<Self>) {
        loop {
            let next = {
                let Ok(mut inner) = self.inner.lock() else {
                    return;
                };
                match inner.queue.pop_front() {
                    Some(id) => id,
                    None => {
                        inner.working = false;
                        return;
                    }
                }
            };
            self.run_app(next).await;
            if next == SELF_ID && self.replaced() {
                self.leave_the_queue();
                let this = Arc::clone(&self);
                tokio::spawn(async move { this.give_up_hand_over().await });
                return;
            }
        }
    }

    /// The install that was handed over stops this hub. Still here after [`UpdateConfig::hand_over_wait`]: it failed,
    /// and the updates of the apps (and another try of the hub) are open again.
    async fn give_up_hand_over(self: Arc<Self>) {
        tokio::time::sleep(self.cfg.hand_over_wait).await;
        self.say(
            SELF_ID,
            "This hub was not stopped: the install of the new build failed.".to_owned(),
        );
        self.change(SELF_ID, |job| {
            job.state = JobState::Failed;
            job.parts = vec![PartView::of("native", Outcome::Failed("install_failed"))];
        });
    }

    /// After the hand-over of the install of the hub: what is still queued is not started (it would end with this
    /// hub); each job says why.
    fn leave_the_queue(&self) {
        let Ok(mut inner) = self.inner.lock() else {
            return;
        };
        let left: Vec<&'static str> = inner.queue.drain(..).collect();
        // Whoever waits for one of them hears that it ended (its end of the line goes).
        inner.wants.clear();
        for id in left {
            if let Some(job) = inner.jobs.get_mut(id) {
                job.state = JobState::Skipped;
                job.step = None;
                job.parts = vec![PartView::of("native", Outcome::Skipped(HUB_UPDATING))];
            }
        }
        inner.working = false;
    }

    fn change(&self, id: &'static str, f: impl FnOnce(&mut JobView)) {
        if let Ok(mut inner) = self.inner.lock()
            && let Some(job) = inner.jobs.get_mut(id)
        {
            f(job);
        }
    }

    async fn run_app(&self, id: &'static str) {
        self.change(id, |job| {
            job.state = JobState::Running;
            job.step = Some("looking");
        });
        let want = self
            .inner
            .lock()
            .ok()
            .and_then(|mut inner| inner.wants.remove(id));
        let parts = match self.lock() {
            Err(code) => vec![PartView::of("native", Outcome::Skipped(code))],
            Ok(held) if id == SELF_ID => {
                let outcome = match self.self_can() {
                    Ok(()) => self.update_self(held.as_ref()).await,
                    Err(code) => Outcome::Skipped(code),
                };
                vec![PartView::of("native", outcome)]
            }
            Ok(_held) => match catalog::find(id).filter(|e| !self.detector.hides(e.id)) {
                Some(entry) => self.parts_of(entry, want.as_ref()).await,
                None => vec![PartView::of("native", Outcome::Failed("not_found"))],
            },
        };
        if let Some(want) = want {
            // nobody waits any more: the job is in the list all the same
            let _ = want.done.send(parts.clone());
        }
        let state = if parts.iter().any(|p| p.outcome == "failed") {
            JobState::Failed
        } else if parts.iter().all(|p| p.outcome == "skipped") {
            JobState::Skipped
        } else {
            JobState::Done
        };
        let reload = parts
            .iter()
            .any(|p| p.part == "web" && p.result == "updated");
        self.change(id, |job| {
            job.state = state;
            job.step = None;
            job.parts = parts;
            job.reload = reload;
        });
        // The next look sees the new build.
        self.detector.invalidate();
    }

    async fn parts_of(&self, entry: &'static Entry, want: Option<&Want>) -> Vec<PartView> {
        let state = self.detector.look_one(entry).await;
        let mut plan = Plan::of(&state, &self.cfg);
        match want.map(|want| want.only) {
            Some(Only::Native) => plan.web = None,
            Some(Only::Web) => plan.native = None,
            None => {}
        }
        let mut parts = Vec::new();
        if let Some(can) = plan.native {
            let outcome = match can {
                Ok(()) => self.native(entry, &state, want).await,
                Err(code) => Outcome::Skipped(code),
            };
            parts.push(PartView::of("native", outcome));
            let shown = parts.clone();
            self.change(entry.id, |job| job.parts = shown);
        }
        if let Some(can) = plan.web {
            let outcome = match can {
                Ok(()) => self.web(entry, &state).await,
                Err(code) => Outcome::Skipped(code),
            };
            parts.push(PartView::of("web", outcome));
        }
        if parts.is_empty() {
            parts.push(PartView::of("native", Outcome::Skipped("not_installed")));
        }
        parts
    }

    pub(crate) fn say(&self, id: &'static str, line: String) {
        if let Some(voice) = &self.voice {
            voice(&line);
        }
        self.change(id, |job| {
            if job.lines.len() == MAX_LINES {
                job.lines.remove(0);
            }
            job.lines.push(line);
        });
    }

    /// Run `step` only for its answer: no line of it is shown. `None`: it could not be started. All its lines are
    /// given, not only the last ones.
    pub(crate) async fn ask(&self, step: Step) -> Option<Ran> {
        let runner = Arc::clone(&self.runner);
        tokio::task::spawn_blocking(move || {
            let lines = Mutex::new(Vec::new());
            let ran = runner.run_lines(&step, RELEASES_TIMEOUT, &|line| {
                if let Ok(mut lines) = lines.lock() {
                    lines.push(line);
                }
            });
            ran.ok().map(|ran| Ran {
                lines: lines.into_inner().unwrap_or_default(),
                ..ran
            })
        })
        .await
        .ok()
        .flatten()
    }

    /// Run one step, its lines into the job. `Err`: it could not be started (said in the lines).
    pub(crate) async fn step(
        &self,
        id: &'static str,
        word: &'static str,
        step: Step,
    ) -> Result<Ran, ()> {
        self.step_in(id, word, step, self.cfg.step_timeout).await
    }

    /// As [`Self::step`], with the time the step may take.
    pub(crate) async fn step_in(
        &self,
        id: &'static str,
        word: &'static str,
        step: Step,
        timeout: Duration,
    ) -> Result<Ran, ()> {
        self.change(id, |job| job.step = Some(word));
        self.say(id, step.shown());
        let runner = Arc::clone(&self.runner);
        let (send, mut said) = tokio::sync::mpsc::unbounded_channel::<String>();
        let running = tokio::task::spawn_blocking(move || {
            runner.run_lines(&step, timeout, &|line| {
                let _ = send.send(line);
            })
        });
        // Ends when the step does: the sender goes with the closure.
        while let Some(line) = said.recv().await {
            self.say(id, line);
        }
        let ran = running
            .await
            .unwrap_or_else(|_| Err("the step stopped unexpectedly".to_owned()));
        match ran {
            Ok(ran) => Ok(ran),
            Err(why) => {
                // Why it could not start may hold a path: the console of the hub has it, the page a sentence.
                eprintln!("update {id}: {why}");
                self.say(id, "(the program could not be started)".to_owned());
                Err(())
            }
        }
    }

    /// `git pull --ff-only` in the clone of the web variant, then the check of the page.
    async fn web(&self, entry: &'static Entry, state: &AppState) -> Outcome {
        let (Some(git), Some(web), Some(dir)) = (
            self.cfg.tools.git.clone(),
            entry.web,
            state
                .web
                .as_deref()
                .and_then(Path::parent)
                .map(Path::to_path_buf),
        ) else {
            return Outcome::Failed("not_ready");
        };
        let id = entry.id;
        let Pulled { before, after } = match self.pull_clone(id, &git, &dir).await {
            Ok(pulled) => pulled,
            Err(code) => return Outcome::Failed(code),
        };
        self.change(id, |job| job.step = Some("verifying"));
        match read_sums(&dir) {
            None => self.say(
                id,
                format!("{SUMS_FILE} is missing: {} is not checked.", web.entry),
            ),
            Some(text) => match sums::check(&dir, &text, web.entry) {
                Ok(Check::Matches) => self.say(id, format!("{}: matches {SUMS_FILE}.", web.entry)),
                Ok(Check::NotListed) => {
                    self.say(
                        id,
                        format!("{SUMS_FILE} names no {}: it is not checked.", web.entry),
                    );
                }
                Ok(Check::Differs) | Err(_) => return Outcome::Failed("sums_mismatch"),
            },
        }
        match (before, after) {
            (Some(b), Some(a)) if b == a => Outcome::UpToDate,
            _ => Outcome::Updated,
        }
    }

    /// `git pull --ff-only` in a clone on `main` without local changes; any other is not touched (no stash, no reset, no
    /// rebase). `Err`: the code of why not.
    pub(crate) async fn pull_clone(
        &self,
        id: &'static str,
        git: &Path,
        dir: &Path,
    ) -> Result<Pulled, &'static str> {
        if !dir.join(".git").exists() {
            return Err("not_a_clone");
        }
        let git_step = |args: &[&str]| {
            let args: Vec<&std::ffi::OsStr> = args.iter().map(std::ffi::OsStr::new).collect();
            Step::new(git, &args, dir)
        };
        let Ok(branch) = self
            .step(
                id,
                "checking",
                git_step(&["symbolic-ref", "--quiet", "--short", "HEAD"]),
            )
            .await
        else {
            return Err("git_failed");
        };
        if !branch.ok() || branch.lines.last().map(String::as_str) != Some("main") {
            return Err("not_on_main");
        }
        let Ok(status) = self
            .step(
                id,
                "checking",
                git_step(&["status", "--porcelain", "--untracked-files=no"]),
            )
            .await
        else {
            return Err("git_failed");
        };
        if !status.ok() {
            return Err("git_failed");
        }
        if status.lines.iter().any(|l| !l.trim().is_empty()) {
            return Err("dirty");
        }
        let head = |ran: Result<Ran, ()>| {
            ran.ok()
                .filter(Ran::ok)
                .and_then(|r| r.lines.last().cloned())
        };
        let before = head(
            self.step(id, "checking", git_step(&["rev-parse", "HEAD"]))
                .await,
        );
        match self
            .step(id, "pulling", git_step(&["pull", "--ff-only"]))
            .await
        {
            Ok(pull) if pull.ok() => {}
            _ => return Err("pull_failed"),
        }
        let after = head(
            self.step(id, "checking", git_step(&["rev-parse", "HEAD"]))
                .await,
        );
        Ok(Pulled { before, after })
    }

    /// The rolling build of the release: download, check, install.
    async fn native(
        &self,
        entry: &'static Entry,
        state: &AppState,
        want: Option<&Want>,
    ) -> Outcome {
        let (Some(gh), Some(work), Some(file), Some(setup)) = (
            self.cfg.tools.gh.clone(),
            self.cfg.work.clone(),
            entry.install.file,
            entry.install.setup,
        ) else {
            return Outcome::Failed("not_ready");
        };
        let id = entry.id;
        if matches!(entry.native, Some(Native::LoopbackServer { .. }))
            && state.run == Some(Run::Running)
        {
            return Outcome::Failed("close_first");
        }
        // No click starts the app while its program is replaced.
        let Some(_held) = self.launcher.reserve(id) else {
            return Outcome::Failed("busy");
        };
        let Some((dir, _scrap)) = download_folder(&work, id) else {
            return Outcome::Failed("no_work_folder");
        };
        let repo = format!("{}/{}", entry.repo.owner, entry.repo.name);
        let release = Release {
            tag: ROLLING_TAG,
            workflow: ROLLING_WORKFLOW,
            // Without a click nothing is installed on its sums alone.
            strict: want.is_some() || self.cfg.require_attestation,
        };
        match self.fetch(id, &gh, &repo, &release, file, &dir).await {
            Ok(build) => self.install(id, setup, &build, &dir, want).await,
            Err(code) => Outcome::Failed(code),
        }
    }

    /// Ask whoever queued a job without a click whether the program may be replaced now. A job of a click asks
    /// nobody. The job waits here, in no step: the answer may take its time.
    async fn may_replace(&self, id: &'static str, want: Option<&Want>) -> bool {
        let Some(want) = want else {
            return true;
        };
        self.change(id, |job| job.step = Some("looking"));
        let (answer, said) = tokio::sync::oneshot::channel();
        if want.question.send(answer).is_err() {
            return false;
        }
        let yes = said.await.unwrap_or(false);
        if !yes {
            self.say(
                id,
                "The app or the hub is in use now: nothing is replaced.".to_owned(),
            );
        }
        yes
    }

    /// The hub itself: made ready as for a program of the kit, then its `install` started apart from this hub (it stops
    /// this hub, and must not end with it).
    async fn update_self(&self, held: Option<&Held>) -> Outcome {
        match self.prepare_self().await {
            Ok(ready) => self.hand_over(ready, held),
            Err(outcome) => outcome,
        }
    }

    /// The newest build of the hub's channel, if it is newer: downloaded, checked against its sums and its attestation,
    /// and asked `--version`. The one way to it, for the page and for the terminal; the caller holds the lock
    /// ([`Self::lock`]).
    ///
    /// # Errors
    ///
    /// What came of it instead: up to date, or the code of what failed. Nothing was changed then.
    pub async fn prepare_self(&self) -> Result<Prepared, Outcome> {
        let (Some(gh), Some(work)) = (self.cfg.tools.gh.clone(), self.cfg.work.clone()) else {
            return Err(Outcome::Failed("not_ready"));
        };
        let id = SELF_ID;
        // What an earlier update of the hub left; its install has ended long since.
        self.sweep();
        let Some((dir, scrap)) = download_folder(&work, id) else {
            return Err(Outcome::Failed("no_work_folder"));
        };
        // The release comes from how the hub was built, never from the request.
        let (tag, workflow) = match self.cfg.hub.channel {
            Channel::Rolling => {
                // Only a build that names its commit can be compared; another one is replaced by the newest.
                if self.cfg.hub.build.as_deref().is_some_and(is_commit) {
                    match self.stand_to_rolling(id, &gh, &dir).await {
                        Ok(Stand::Current(why)) => {
                            self.say(id, why);
                            return Err(Outcome::UpToDate);
                        }
                        Ok(Stand::Newer(what)) => self.say(id, format!("Newer: {what}.")),
                        Ok(Stand::Unknown(why)) => self.say(id, why),
                        Err(code) => return Err(Outcome::Failed(code)),
                    }
                }
                (ROLLING_TAG.to_owned(), ROLLING_WORKFLOW)
            }
            Channel::Tag => match self.newest_tag(id, &gh, &dir).await {
                Ok(Some(tag)) => (tag, RELEASE_WORKFLOW),
                Ok(None) => {
                    self.say(id, self.no_newer_tag());
                    return Err(Outcome::UpToDate);
                }
                Err(code) => return Err(Outcome::Failed(code)),
            },
            Channel::Local => return Err(Outcome::Skipped("local_build")),
        };
        let release = Release {
            tag: &tag,
            workflow,
            strict: self.cfg.require_attestation,
        };
        let program = self
            .fetch(id, &gh, SELF_REPO, &release, SELF_FILE, &dir)
            .await
            .map_err(Outcome::Failed)?;
        // A file that does not run as a program is not asked to install itself.
        let version = self
            .version_of(id, &program, &dir)
            .await
            .ok_or(Outcome::Failed("install_failed"))?;
        // A tag release is what its tag says: another file under it (an older build, attested all the same) would
        // take the hub back.
        if self.cfg.hub.channel == Channel::Tag
            && version != crate::version_line_of(tag.trim_start_matches('v'), None)
        {
            self.say(
                id,
                format!(
                    "The file of the release {tag} is not its build ({version}): nothing is run."
                ),
            );
            return Err(Outcome::Failed("install_failed"));
        }
        Ok(Prepared {
            program,
            dir,
            version,
            scrap: Some(scrap),
        })
    }

    /// What `program` says to `--version` (its last line); `None`: it does not run.
    pub(crate) async fn version_of(
        &self,
        id: &'static str,
        program: &Path,
        dir: &Path,
    ) -> Option<String> {
        let step = Step::new(program, &["--version".as_ref()], dir);
        let ran = self.step(id, "checking", step).await.ok()?;
        ran.ok()
            .then(|| ran.lines.last().cloned().unwrap_or_default())
    }

    /// The arguments of the `install` of a new build of the hub.
    pub(crate) fn own_install_args(&self) -> &'static [&'static std::ffi::OsStr] {
        static PLAIN: std::sync::LazyLock<[&std::ffi::OsStr; 1]> =
            std::sync::LazyLock::new(|| ["install".as_ref()]);
        static NO_PATH: std::sync::LazyLock<[&std::ffi::OsStr; 2]> =
            std::sync::LazyLock::new(|| ["install".as_ref(), "--no-path".as_ref()]);
        if self.cfg.no_path {
            NO_PATH.as_slice()
        } else {
            PLAIN.as_slice()
        }
    }

    /// Start the `install` of a new build apart from this process, which it needs gone: it stops the hub that runs, and
    /// it cannot replace the file of a program that runs.
    pub fn hand_over(&self, ready: Prepared, held: Option<&Held>) -> Outcome {
        let id = SELF_ID;
        let install = Step::new(&ready.program, self.own_install_args(), &ready.dir).keeping();
        self.change(id, |job| job.step = Some("handing_over"));
        self.say(id, install.shown());
        // Said before it runs: it ends this process, or this process ends for it.
        if let Some(Err(e)) = held.map(Held::hand_over) {
            eprintln!("the lock of the updates: {e}");
        }
        match self.runner.start_apart(&install) {
            Ok(()) => {
                // The install runs from the folder: it stays until the next hub sweeps it.
                if let Some(scrap) = ready.scrap {
                    scrap.keep();
                }
                self.say(
                    id,
                    "The install of the new build runs: this hub stops, and the new one starts."
                        .to_owned(),
                );
                Outcome::HandedOver
            }
            Err(why) => {
                let _ = held.map(Held::clear);
                eprintln!("update {id}: {why}");
                self.say(id, "(the program could not be started)".to_owned());
                Outcome::Failed("install_failed")
            }
        }
    }

    fn no_newer_tag(&self) -> String {
        format!(
            "No published release is newer than {}.",
            self.cfg.hub.version
        )
    }

    /// Whether the newest release of the hub's channel is newer than the hub. Only asked, with `gh`, from the folder
    /// `dir`: nothing is downloaded, written or run, on any machine.
    ///
    /// # Errors
    ///
    /// The code of why there is no answer.
    pub async fn look_for_newer(&self, dir: &Path) -> Result<Stand, &'static str> {
        let gh = self.cfg.tools.gh.clone().ok_or("no_gh")?;
        match self.cfg.hub.channel {
            Channel::Tag => match self.newest_tag(SELF_ID, &gh, dir).await {
                Ok(Some(tag)) => Ok(Stand::Newer(format!("the release {tag}"))),
                Ok(None) => Ok(Stand::Current(self.no_newer_tag())),
                Err(_) => Err("no_answer"),
            },
            Channel::Rolling | Channel::Local => self.stand_to_rolling(SELF_ID, &gh, dir).await,
        }
    }

    /// Where the rolling build stands to the commit of the hub. A build of a clone may be ahead of it: the rolling build
    /// would then take the hub back, so the history of the repository is asked, not only whether the two differ.
    async fn stand_to_rolling(
        &self,
        id: &'static str,
        gh: &Path,
        dir: &Path,
    ) -> Result<Stand, &'static str> {
        let view = Step::new(
            gh,
            &[
                "release".as_ref(),
                "view".as_ref(),
                ROLLING_TAG.as_ref(),
                "-R".as_ref(),
                SELF_REPO.as_ref(),
                "--json".as_ref(),
                "name".as_ref(),
                "--jq".as_ref(),
                ".name".as_ref(),
            ],
            dir,
        );
        let named = match self.step_in(id, "looking", view, RELEASES_TIMEOUT).await {
            Ok(ran) if ran.ok() => ran
                .lines
                .iter()
                .find_map(|l| rolling_commit(l).map(str::to_owned)),
            _ => return Err("no_answer"),
        };
        let Some(newest) = named else {
            return Ok(Stand::Unknown(
                "The rolling build names no commit: it cannot be compared.".to_owned(),
            ));
        };
        let own = self.cfg.hub.build.as_deref().unwrap_or_default();
        if !is_commit(own) {
            let what = if own.is_empty() {
                "This hub names no commit it was built from".to_owned()
            } else {
                format!("This hub was built from a changed clone ({own})")
            };
            return Ok(Stand::Unknown(format!(
                "{what}: it cannot be compared. The newest rolling build is {newest}."
            )));
        }
        if same_commit(own, &newest) {
            return Ok(Stand::Current(format!(
                "This hub is the newest rolling build ({newest})."
            )));
        }
        let path = format!("repos/{SELF_REPO}/compare/{own}...{newest}");
        let compare = Step::new(
            gh,
            &[
                "api".as_ref(),
                path.as_ref(),
                "--jq".as_ref(),
                ".status".as_ref(),
            ],
            dir,
        );
        // Without an answer the rolling build may be the older one: nothing is downloaded on a guess.
        let said = match self.step_in(id, "looking", compare, RELEASES_TIMEOUT).await {
            Ok(ran) if ran.ok() => ran.lines.last().cloned().unwrap_or_default(),
            _ => return Err("no_answer"),
        };
        Ok(match said.trim() {
            "ahead" => Stand::Newer(format!("the rolling build {newest}")),
            "behind" | "identical" => Stand::Current(format!(
                "This hub ({own}) is newer than the rolling build ({newest})."
            )),
            _ => Stand::Unknown(format!(
                "GitHub cannot compare this hub ({own}) with the rolling build ({newest})."
            )),
        })
    }

    /// Where the rolling build of `repo` stands to an installed build of the commit `own`: [`Stand::Newer`] with the
    /// commit of the rolling build, and only when GitHub says that commit is ahead of `own` (a build of a clone may be
    /// ahead of the rolling build, which would then take the app back). Nothing of it is shown in a job: a round
    /// asks, not a person.
    ///
    /// # Errors
    ///
    /// The code of why nothing could be asked: `no_gh`, `no_answer`.
    pub(crate) async fn stand_of(
        &self,
        repo: &str,
        own: &str,
        dir: &Path,
    ) -> Result<Stand, &'static str> {
        let gh = self.cfg.tools.gh.clone().ok_or("no_gh")?;
        let view = Step::new(
            &gh,
            &[
                "release".as_ref(),
                "view".as_ref(),
                ROLLING_TAG.as_ref(),
                "-R".as_ref(),
                repo.as_ref(),
                "--json".as_ref(),
                "name".as_ref(),
                "--jq".as_ref(),
                ".name".as_ref(),
            ],
            dir,
        );
        let named = match self.ask(view).await {
            Some(ran) if ran.ok() => ran
                .lines
                .iter()
                .find_map(|l| rolling_commit(l).map(str::to_owned)),
            _ => return Err("no_answer"),
        };
        let Some(newest) = named else {
            return Ok(Stand::Unknown(
                "The rolling build names no commit.".to_owned(),
            ));
        };
        if !is_commit(own) {
            return Ok(Stand::Unknown(
                "The installed build names no commit.".to_owned(),
            ));
        }
        if same_commit(own, &newest) {
            return Ok(Stand::Current(newest));
        }
        let path = format!("repos/{repo}/compare/{own}...{newest}");
        let compare = Step::new(
            &gh,
            &[
                "api".as_ref(),
                path.as_ref(),
                "--jq".as_ref(),
                ".status".as_ref(),
            ],
            dir,
        );
        let said = match self.ask(compare).await {
            Some(ran) if ran.ok() => ran.lines.last().cloned().unwrap_or_default(),
            _ => return Err("no_answer"),
        };
        Ok(match said.trim() {
            "ahead" => Stand::Newer(newest),
            "behind" | "identical" => Stand::Current(newest),
            _ => Stand::Unknown("GitHub cannot compare the two builds.".to_owned()),
        })
    }

    /// The tag release of the hub to update to: the newest published one (no draft, no pre-release) whose version is
    /// above the hub's own. `Ok(None)`: there is none.
    async fn newest_tag(
        &self,
        id: &'static str,
        gh: &Path,
        dir: &Path,
    ) -> Result<Option<String>, &'static str> {
        let limit = TAG_LIST_LIMIT.to_string();
        let list = Step::new(
            gh,
            &[
                "release".as_ref(),
                "list".as_ref(),
                "-R".as_ref(),
                SELF_REPO.as_ref(),
                "--exclude-drafts".as_ref(),
                "--exclude-pre-releases".as_ref(),
                "--limit".as_ref(),
                limit.as_ref(),
                "--json".as_ref(),
                "tagName".as_ref(),
                "--jq".as_ref(),
                ".[].tagName".as_ref(),
            ],
            dir,
        );
        match self.step(id, "looking", list).await {
            Ok(ran) if ran.ok() => Ok(channels::newest_tag_above(
                ran.lines.iter().map(String::as_str),
                &self.cfg.hub.version,
            )),
            _ => Err("download_failed"),
        }
    }

    /// Download `file` and `SHA256SUMS` of `release` of `repo` into `dir`, and check the file against the sums and its
    /// attestation by the workflow of the release: the path of the checked file, or the code of why nothing may run.
    async fn fetch(
        &self,
        id: &'static str,
        gh: &Path,
        repo: &str,
        release: &Release<'_>,
        file: &'static str,
        dir: &Path,
    ) -> Result<PathBuf, &'static str> {
        let download = Step::new(
            gh,
            &[
                "release".as_ref(),
                "download".as_ref(),
                release.tag.as_ref(),
                "-R".as_ref(),
                repo.as_ref(),
                "-p".as_ref(),
                SUMS_FILE.as_ref(),
                "-p".as_ref(),
                file.as_ref(),
                "-D".as_ref(),
                dir.as_os_str(),
                "--clobber".as_ref(),
            ],
            dir,
        );
        match self.step(id, "downloading", download).await {
            Ok(ran) if ran.ok() => {}
            _ => return Err("download_failed"),
        }
        self.change(id, |job| job.step = Some("verifying"));
        let Some(text) = read_sums(dir) else {
            return Err("checksum_failed");
        };
        if sums::check(dir, &text, file) != Ok(Check::Matches) {
            self.say(
                id,
                format!("{file} does not match {SUMS_FILE}: nothing is run."),
            );
            return Err("checksum_failed");
        }
        self.say(id, format!("{file}: matches {SUMS_FILE}."));
        let build = dir.join(file);
        self.attest(id, gh, repo, release, &build, dir).await?;
        Ok(build)
    }

    /// Run the checked file of a release, as its [`Setup`] says.
    async fn install(
        &self,
        id: &'static str,
        setup: Setup,
        build: &Path,
        dir: &Path,
        want: Option<&Want>,
    ) -> Outcome {
        // A setup replaces the program as soon as it runs.
        if setup != Setup::Program && !self.may_replace(id, want).await {
            return Outcome::Skipped(STOPPED);
        }
        let ran = match setup {
            Setup::Program => {
                // A file that does not run as a program is not asked to install itself.
                match self
                    .step(
                        id,
                        "checking",
                        Step::new(build, &["--version".as_ref()], dir),
                    )
                    .await
                {
                    Ok(ran) if ran.ok() => {}
                    _ => return Outcome::Failed("install_failed"),
                }
                // The last moment before the installed program is touched.
                if !self.may_replace(id, want).await {
                    return Outcome::Skipped(STOPPED);
                }
                // `install` puts the program in its place and brings the hub of the app back: that hub stays.
                let install = Step::new(build, &["install".as_ref()], dir).keeping();
                self.step(id, "installing", install).await
            }
            // A setup shows its own window (what is installed is seen) and waits for the person: the step says so
            // (`setup`), as the window of a hub in the background may open behind the browser. The app it may start
            // at its end stays.
            Setup::Nsis => {
                self.step(id, "setup", Step::new(build, &[], dir).keeping())
                    .await
            }
            Setup::Inno => {
                let args = ["/CURRENTUSER".as_ref(), "/NORESTART".as_ref()];
                self.step(id, "setup", Step::new(build, &args, dir).keeping())
                    .await
            }
        };
        match ran {
            Ok(ran) if ran.ok() => Outcome::Installed,
            // A setup nobody finished in time is not a broken install: the page says what to do.
            Ok(ran) if ran.timed_out && setup != Setup::Program => Outcome::Failed("setup_timeout"),
            _ => Outcome::Failed("install_failed"),
        }
    }
}

impl Updater {
    /// Ask `gh` whether `build` was built by `workflow` of `repo` (the one of its release), and say what came of it in
    /// the job. `Err`: the code of why nothing is installed.
    async fn attest(
        &self,
        id: &'static str,
        gh: &Path,
        repo: &str,
        release: &Release<'_>,
        build: &Path,
        dir: &Path,
    ) -> Result<(), &'static str> {
        let strict = release.strict;
        let workflow = format!("{repo}/.github/workflows/{}", release.workflow);
        let verify = Step::new(
            gh,
            &[
                "attestation".as_ref(),
                "verify".as_ref(),
                build.as_os_str(),
                "-R".as_ref(),
                repo.as_ref(),
                "--signer-workflow".as_ref(),
                workflow.as_ref(),
            ],
            dir,
        );
        let name = build
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let found = match self
            .step_in(id, "attesting", verify, self.cfg.attest_timeout)
            .await
        {
            Ok(ran) => verdict(&ran),
            Err(()) => Verdict::NotChecked(None),
        };
        let (word, result) = match found {
            Verdict::Attested => {
                self.say(id, format!("{name}: attested, built by {workflow}."));
                ("attested", Ok(()))
            }
            Verdict::Wrong => {
                self.say(
                    id,
                    format!("{name}: its attestation does not verify: nothing is run."),
                );
                ("failed", Err("attestation_failed"))
            }
            // Every build of the hub is attested: one without is not its own.
            Verdict::Missing if id == SELF_ID => {
                self.say(
                    id,
                    format!("{name}: there is no attestation for this file: nothing is run."),
                );
                ("failed", Err("attestation_failed"))
            }
            Verdict::NotChecked(_) | Verdict::Missing if strict => {
                let why = if self.cfg.require_attestation {
                    "update.require_attestation is set"
                } else {
                    "nobody clicked for this update"
                };
                self.say(
                    id,
                    format!(
                        "{name}: its attestation could not be checked, and {why}: nothing is run."
                    ),
                );
                ("not_checked", Err("attestation_required"))
            }
            Verdict::NotChecked(_) | Verdict::Missing => {
                self.say(
                    id,
                    format!("{name}: its attestation could not be checked (see above); installing on its sums."),
                );
                ("not_checked", Ok(()))
            }
        };
        self.change(id, |job| job.attestation = Some(word));
        result
    }
}

/// `SHA256SUMS` of a folder, if it is there and of the size of one.
fn read_sums(dir: &Path) -> Option<String> {
    let file = dir.join(SUMS_FILE);
    let meta = std::fs::metadata(&file).ok()?;
    (meta.is_file() && meta.len() <= MAX_SUMS)
        .then(|| std::fs::read_to_string(&file).ok())
        .flatten()
}

/// A new, empty download folder below `work` for a run of `id`, removed when its [`Scrap`] goes.
fn download_folder(work: &Path, id: &str) -> Option<(PathBuf, Scrap)> {
    let dir = work.join(format!("{id}-{}", unique()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).ok()?;
    Some((dir.clone(), Scrap(Some(dir))))
}

/// A name for a download folder that no other run has.
fn unique() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    format!("{}-{nanos}", std::process::id())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A step keeps only its last lines, and `gh release list` names the newest release first: a list longer than the
    /// lines kept would lose the newest tag releases, the ones the hub updates to (with room for a few lines of gh on
    /// stderr).
    #[test]
    fn the_list_of_tag_releases_fits_in_the_lines_a_step_keeps() {
        let asked = std::hint::black_box(TAG_LIST_LIMIT);
        assert!(asked + 5 <= MAX_LINES, "{asked} of {MAX_LINES}");
        let mut tail = Tail::default();
        for n in (0..asked).rev() {
            tail.push(format!("v0.{n}.0"));
        }
        for warning in 0..5 {
            tail.push(format!("warning {warning}"));
        }
        // The newest tag, named first, is still there.
        assert_eq!(
            tail.0.front().map(String::as_str),
            Some(format!("v0.{}.0", asked - 1).as_str())
        );
    }

    #[test]
    fn the_releases_of_the_hub_are_the_newest_full_version_tag_and_the_rolling_commit() {
        let found = hub_releases_of([
            "latest false Rolling build (0123abc)",
            "v1.0.0 true v1.0.0",
            "v0.2.0 false v0.2.0",
        ]);
        assert_eq!(found.release.as_deref(), Some("v0.2.0"));
        assert_eq!(found.build.as_deref(), Some("0123abc"));
        // Nothing to name: no release, and a title of another form is no commit.
        for lines in [
            &[][..],
            &["latest true Rolling build (abc)"],
            &["latest true Rolling build (zzzzzzz)"],
            &["latest true something else"],
            &["garbage"],
        ] {
            assert_eq!(
                hub_releases_of(lines.iter().copied()),
                HubReleases::default(),
                "{lines:?}"
            );
        }
    }

    #[test]
    fn a_line_of_output_is_plain_text_of_a_bounded_length() {
        assert_eq!(clean_line(b"plain"), "plain");
        assert_eq!(clean_line(b"a\tb\r"), "a b");
        assert_eq!(clean_line(b"\x1b[31mred\x1b[0m and \x1b=x"), "red and x");
        assert_eq!(clean_line(b"bell\x07 nul\x00 del\x7f"), "bell nul del");
        assert_eq!(clean_line("ausführbar".as_bytes()), "ausführbar");
    }

    #[test]
    fn only_what_gh_calls_a_failed_verification_is_a_wrong_attestation() {
        let ran = |code: Option<i32>, lines: &[&str]| Ran {
            code,
            lines: lines.iter().map(|l| (*l).to_owned()).collect(),
            timed_out: false,
        };
        assert_eq!(
            verdict(&ran(Some(0), &["Verification succeeded!"])),
            Verdict::Attested
        );
        for said in [
            "Error: verification failed: no matching predicate",
            "x signer workflow MISMATCH",
            "the digest does not match",
            "the subject doesn't match",
        ] {
            assert_eq!(
                verdict(&ran(Some(1), &["Loaded digest", said])),
                Verdict::Wrong,
                "{said}"
            );
        }
        // Not a "no": no attestation yet, no network, not signed in.
        for said in [
            "HTTP 404: Not Found (no attestations found)",
            "error connecting to api.github.com",
            "To get started with GitHub CLI, please run: gh auth login",
        ] {
            assert_eq!(
                verdict(&ran(Some(1), &["", said])),
                Verdict::NotChecked(Some(said.to_owned())),
                "{said}"
            );
        }
        assert_eq!(verdict(&ran(Some(1), &[])), Verdict::NotChecked(None));
        // Out of time is not a verdict of gh, whatever it had printed by then.
        assert_eq!(
            verdict(&ran(None, &["verification failed"])),
            Verdict::NotChecked(Some("verification failed".to_owned()))
        );
    }

    #[test]
    fn the_tail_keeps_the_last_lines() {
        let mut tail = Tail::default();
        for i in 0..(MAX_LINES + 5) {
            tail.push(i.to_string());
        }
        assert_eq!(tail.0.len(), MAX_LINES);
        assert_eq!(tail.0.front().map(String::as_str), Some("5"));
    }
}
