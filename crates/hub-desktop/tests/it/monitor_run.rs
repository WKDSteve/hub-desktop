//! `POST /api/hub/monitor/run` over HTTP, with a session: a button of the monitor asks testing-desktop for a run.
//! The program of testing-desktop is the fake program (it logs its argument list and working folder); the export is
//! a folder of the test. The hub takes a key and a file only when the export has them, and the program gets one of
//! the two argument lists of `launch.rs`, nothing else.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use appkit_core::authn::{ManualClock, Secret, CODE_BYTES, TOKEN_BYTES};
use appkit_hub::{Limits, RunningServer};
use appkit_scratch::Scratch;
use appkit_testkit::wire::{request, send, Reply};
use hub_desktop::catalog;
use hub_desktop::detect::Detector;
use hub_desktop::launch::{Browser, LaunchConfig, Launcher};
use hub_desktop::monitor::Monitor;
use hub_desktop::prefs::Prefs;
use hub_desktop::server::{self, ServerConfig};
use hub_desktop::ui::UiFiles;
use hub_desktop::update::Updater;
use serde_json::{json, Value};

use crate::common;
use common::*;

const KEY: &str = "alpha.nvim-0123456789ab";
const RED_FILE: &str = "TESTS/core_spec.lua";

struct Hub {
    server: RunningServer,
    token: String,
    machine: Machine,
    _export: Option<Scratch>,
}

/// An export with the fleet of `alpha.nvim` (red) and its document with two red cases: one of the form `open`
/// takes, one with a space it refuses.
fn export() -> Scratch {
    let dir = Scratch::new("hub-run-export");
    let fleet = json!({
        "schema": "testing-export/1", "kind": "fleet", "form": "export",
        "classes": { "checked": true, "problem": null },
        "repos": [{ "key": KEY, "name": "alpha.nvim", "local": { "verdict": "red", "stale": 0 },
                    "counts": { "fail": 2 } }]
    })
    .to_string();
    let case = |file: &str| {
        json!({ "id": format!("{file}::x"), "file": file, "line": 3, "status": "fail", "name": "reads",
                "describe": [], "flaky": false, "message": null, "expected": null, "actual": null })
    };
    let doc = json!({
        "schema": "testing-export/1", "kind": "repo", "form": "export", "local_read": true,
        "repo": { "key": KEY, "name": "alpha.nvim" }, "cases_red": 2, "cases_omitted": 0,
        "cases": [case(RED_FILE), case("TESTS/a b_spec.lua")]
    })
    .to_string();
    std::fs::create_dir_all(dir.path().join("repos")).unwrap();
    std::fs::write(dir.path().join("fleet.json"), &fleet).unwrap();
    std::fs::write(dir.path().join("repos").join(format!("{KEY}.json")), &doc).unwrap();
    let manifest = json!({
        "schema": "testing-export/1", "kind": "manifest", "form": "export",
        "files": [
            { "path": "fleet.json", "sha256": "0".repeat(64), "bytes": fleet.len() },
            { "path": format!("repos/{KEY}.json"), "sha256": "0".repeat(64), "bytes": doc.len() }
        ]
    });
    std::fs::write(dir.path().join("testing-export.json"), manifest.to_string()).unwrap();
    dir
}

impl Hub {
    async fn new(name: &str, export: Option<Scratch>) -> Self {
        let machine = Machine::new(name);
        let repos = machine.path("repos");
        std::fs::create_dir_all(&repos).unwrap();
        let env = machine.env(&[("REPOS_DIR", repos.display().to_string())]);
        let detector = Arc::new(Detector::with_ttl(env, None, Duration::ZERO));
        let mut cfg = LaunchConfig::new(None, Browser::Log(machine.path("browser.log")));
        cfg.ready_timeout = Duration::from_millis(600);
        cfg.settle = Duration::from_millis(600);
        let control = Secret::generate(TOKEN_BYTES).unwrap();
        let launcher = Arc::new(Launcher::new(Arc::clone(&detector), cfg));
        let monitor = Monitor::new(export.as_ref().map(|d| d.path().to_path_buf()));
        let server = server::start(ServerConfig {
            addr: "127.0.0.1:0".parse().unwrap(),
            limits: Limits::default(),
            clock: Arc::new(ManualClock::new()),
            pairing_ttl: Duration::from_secs(60),
            control_secret: control.clone(),
            instance: Secret::generate(CODE_BYTES).unwrap(),
            ui: Arc::new(UiFiles::none()),
            detector: Arc::clone(&detector),
            launcher: Arc::clone(&launcher),
            prefs: Arc::new(Prefs::new(
                Some(machine.path("cfg-hub")),
                Arc::clone(&detector),
            )),
            monitor: Arc::new(monitor),
            updater: Arc::new(Updater::disabled(detector, launcher)),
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
            _export: export,
        }
    }

    /// The program of testing-desktop: the fake program where the detection finds it.
    fn testing_program(&self) -> PathBuf {
        self.machine.program(&format!(
            "Local/testing-desktop/bin/{}",
            catalog::TESTING.program_file()
        ))
    }

    async fn run(&self, body: &str) -> Reply {
        let host = format!("127.0.0.1:{}", self.server.addr().port());
        let origin = format!("http://{host}");
        let auth = format!("Bearer {}", self.token);
        let length = body.len().to_string();
        send(
            self.server.addr(),
            request(
                "POST",
                "/api/hub/monitor/run",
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
}

fn argv(start: &Value) -> Vec<String> {
    start["argv"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap().to_owned())
        .collect()
}

/// Wait until the fake program has logged `count` starts, then a little more for any that should not come.
async fn starts_after(program: &Path, count: usize) -> Vec<Value> {
    let end = Instant::now() + Duration::from_secs(15);
    while starts_of(program).len() < count && Instant::now() < end {
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    starts_of(program)
}

/// The run of a repository: `open --run <key>` in the folder of the program; a second click while it is on its way
/// starts nothing.
#[tokio::test]
async fn the_button_of_a_repository_starts_testing_desktop_with_open_run_and_the_key() {
    let hub = Hub::new("hub-run-repo", Some(export())).await;
    let program = hub.testing_program();
    let first = hub.run(&json!({ "key": KEY }).to_string()).await;
    assert_eq!(first.status, 200, "{first:?}");
    assert_eq!(first.json()["result"], "started");
    let second = hub.run(&json!({ "key": KEY }).to_string()).await;
    assert_eq!(second.json()["result"], "starting");
    let starts = starts_after(&program, 1).await;
    assert_eq!(starts.len(), 1, "{starts:?}");
    assert_eq!(argv(&starts[0]), ["open", "--run", KEY]);
    let cwd = std::fs::canonicalize(starts[0]["cwd"].as_str().unwrap()).unwrap();
    assert_eq!(
        cwd,
        std::fs::canonicalize(program.parent().unwrap()).unwrap()
    );
    // The hub opens no page itself: testing-desktop does, with its own pairing code.
    assert!(!hub.machine.path("browser.log").exists());
    hub.server.shutdown().await;
}

/// The run of the spec file of a red case: the file as the export names it, after `--file`.
#[tokio::test]
async fn the_button_of_a_red_case_adds_its_file() {
    let hub = Hub::new("hub-run-file", Some(export())).await;
    let program = hub.testing_program();
    let reply = hub
        .run(&json!({ "key": KEY, "file": RED_FILE }).to_string())
        .await;
    assert_eq!(reply.status, 200, "{reply:?}");
    let starts = starts_after(&program, 1).await;
    assert_eq!(
        starts.iter().map(argv).collect::<Vec<_>>(),
        [["open", "--run", KEY, "--file", RED_FILE]]
    );
    hub.server.shutdown().await;
}

/// Whatever a request names, the program gets one of the two lists of the code with a key and a file of the export,
/// or nothing at all.
#[tokio::test]
async fn a_key_or_file_the_export_does_not_have_starts_nothing() {
    let hub = Hub::new("hub-run-refused", Some(export())).await;
    let program = hub.testing_program();
    let refused = [
        // A repository of the right form the export does not have, and keys of other forms.
        (
            json!({ "key": "beta.nvim-0123456789ab" }),
            404,
            "unknown_repo",
        ),
        (json!({ "key": "alpha.nvim" }), 404, "unknown_repo"),
        (json!({ "key": "--root" }), 404, "unknown_repo"),
        (json!({ "key": "" }), 404, "unknown_repo"),
        // A file that is no red case, a part of one, one `open` would refuse, and an option.
        (
            json!({ "key": KEY, "file": "TESTS/other_spec.lua" }),
            404,
            "unknown_file",
        ),
        (json!({ "key": KEY, "file": "core" }), 404, "unknown_file"),
        (
            json!({ "key": KEY, "file": "TESTS/a b_spec.lua" }),
            404,
            "unknown_file",
        ),
        (json!({ "key": KEY, "file": "--root" }), 404, "unknown_file"),
        (
            json!({ "key": KEY, "file": "../TESTS/core_spec.lua" }),
            404,
            "unknown_file",
        ),
        // Bodies that are not `{ key, file? }`.
        (json!({}), 400, "bad_request"),
        (
            json!({ "key": KEY, "program": "calc.exe" }),
            400,
            "bad_request",
        ),
        (json!({ "key": KEY, "file": 3 }), 400, "bad_request"),
        (json!([KEY]), 400, "bad_request"),
    ];
    for (body, status, code) in refused {
        let reply = hub.run(&body.to_string()).await;
        assert_eq!(reply.status, status, "{body}: {reply:?}");
        assert_eq!(reply.json()["error"]["code"], code, "{body}: {reply:?}");
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(starts_of(&program).is_empty(), "{:?}", starts_of(&program));
    hub.server.shutdown().await;
}

/// Without testing-desktop, or without an export, nothing is started and the page is told why.
#[tokio::test]
async fn without_testing_desktop_or_an_export_nothing_is_started() {
    let hub = Hub::new("hub-run-not-installed", Some(export())).await;
    let reply = hub.run(&json!({ "key": KEY }).to_string()).await;
    assert_eq!(reply.status, 409, "{reply:?}");
    assert_eq!(reply.json()["error"]["code"], "not_installed");
    hub.server.shutdown().await;

    let hub = Hub::new("hub-run-no-export", None).await;
    let program = hub.testing_program();
    let reply = hub.run(&json!({ "key": KEY }).to_string()).await;
    assert_eq!(reply.status, 409, "{reply:?}");
    assert_eq!(reply.json()["error"]["code"], "no_export");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(starts_of(&program).is_empty());
    hub.server.shutdown().await;
}
