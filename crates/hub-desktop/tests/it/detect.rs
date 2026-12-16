//! The detection against a machine that is made for the test: fake roots (`LOCALAPPDATA`,
//! `PROGRAMFILES`, the home folder, the config folders of the apps), fake programs that are files with
//! a name, and fake servers on loopback ports. The real machine is never looked at.

use std::path::PathBuf;
use std::time::Duration;

use hub_desktop::catalog::{self, AI_PORT};
use hub_desktop::config::Env;
use hub_desktop::detect::{AppState, Detector, Run};
use hub_desktop::overlay::Overlay;

use crate::common;
use common::*;

/// Every look at the machine, fresh.
async fn look(env: Env, web_root: Option<PathBuf>) -> Vec<AppState> {
    let detector = Detector::with_ttl(env, web_root, Duration::ZERO);
    detector.apps().await.as_ref().clone()
}

fn app<'a>(all: &'a [AppState], id: &str) -> &'a AppState {
    all.iter().find(|a| a.entry.id == id).expect(id)
}

#[tokio::test]
async fn on_an_empty_machine_nothing_is_installed_and_nothing_has_a_state() {
    let machine = Machine::new("hub-detect-empty");
    let all = look(machine.env(&[]), None).await;
    assert_eq!(all.len(), catalog::CATALOG.len());
    for state in &all {
        assert!(!state.installed(), "{}", state.entry.id);
        assert!(
            state.run.is_none() && state.setup.is_none(),
            "{}",
            state.entry.id
        );
    }
}

#[tokio::test]
async fn the_order_of_the_catalog_is_the_order_of_the_answer() {
    let machine = Machine::new("hub-detect-order");
    let all = look(machine.env(&[]), None).await;
    let ids: Vec<_> = all.iter().map(|a| a.entry.id).collect();
    let want: Vec<_> = catalog::CATALOG.iter().map(|e| e.id).collect();
    assert_eq!(ids, want);
}

#[tokio::test]
async fn a_program_in_the_install_folder_is_installed_and_one_at_the_override_too() {
    let machine = Machine::new("hub-detect-installed");
    let program = machine.tasks_program();
    let all = look(machine.env(&[]), None).await;
    let tasks = app(&all, "tasks");
    assert!(tasks.installed());
    assert_eq!(
        tasks.native.as_deref(),
        Some(std::fs::canonicalize(&program).unwrap().as_path())
    );
    assert!(!app(&all, "rules").installed());

    // The override names another folder: the program has to be there, not in the default one.
    let elsewhere = machine.path("Elsewhere");
    let env = machine.env(&[("TASKS_DESKTOP_INSTALL_DIR", elsewhere.display().to_string())]);
    assert!(!app(&look(env.clone(), None).await, "tasks").installed());
    machine.touch(&format!("Elsewhere/{}", catalog::TASKS.program_file()));
    assert!(app(&look(env, None).await, "tasks").installed());
}

/// streamtap's own install script takes `STREAMTAP_INSTALL_DIR` for another folder: the program below it
/// is found, before one in the default folder, and without the variable only the default one is.
#[tokio::test]
async fn streamtap_is_found_below_its_install_variable_and_in_its_default_folder() {
    let machine = Machine::new("hub-detect-streamtap");
    let elsewhere = machine.path("Elsewhere");
    let env = machine.env(&[("STREAMTAP_INSTALL_DIR", elsewhere.display().to_string())]);
    assert!(!app(&look(env.clone(), None).await, "streamtap").installed());
    machine.touch("Elsewhere/bin/streamtap-app.exe");
    let found = look(env.clone(), None).await;
    let streamtap = app(&found, "streamtap");
    assert!(streamtap.installed() && streamtap.run.is_none());
    let named = std::fs::canonicalize(elsewhere.join("bin").join("streamtap-app.exe")).unwrap();
    assert_eq!(streamtap.native.as_deref(), Some(named.as_path()));
    // Both there: the folder the variable names wins.
    machine.touch("Local/streamtap/bin/streamtap-app.exe");
    assert_eq!(
        app(&look(env, None).await, "streamtap").native.as_deref(),
        Some(named.as_path())
    );
    // Without the variable the default folder is looked at.
    let default =
        std::fs::canonicalize(machine.path("Local/streamtap/bin/streamtap-app.exe")).unwrap();
    assert_eq!(
        app(&look(machine.env(&[]), None).await, "streamtap")
            .native
            .as_deref(),
        Some(default.as_path())
    );
}

/// pult's install script takes `PULT_INSTALL_DIR` for the folder of the program itself (no `bin` below it,
/// unlike streamtap's): that one is found first, and without the variable the default folder. It has no vault,
/// so there is nothing to set up, and it is a hub: it says whether it runs.
#[tokio::test]
async fn pult_is_found_in_its_install_variable_and_in_its_default_folder() {
    let machine = Machine::new("hub-detect-pult");
    let elsewhere = machine.path("Elsewhere");
    let env = machine.env(&[("PULT_INSTALL_DIR", elsewhere.display().to_string())]);
    assert!(!app(&look(env.clone(), None).await, "pult").installed());
    let program = catalog::PULT.program_file();
    machine.touch(&format!("Elsewhere/{program}"));
    machine.touch(&format!("Local/pult/bin/{program}"));
    let found = look(env, None).await;
    let pult = app(&found, "pult");
    assert!(pult.installed());
    assert_eq!(pult.run, Some(Run::Stopped));
    assert_eq!(pult.setup, None, "it keeps no vault");
    let named = std::fs::canonicalize(elsewhere.join(&program)).unwrap();
    assert_eq!(pult.native.as_deref(), Some(named.as_path()));
    let default =
        std::fs::canonicalize(machine.path(&format!("Local/pult/bin/{program}"))).unwrap();
    assert_eq!(
        app(&look(machine.env(&[]), None).await, "pult")
            .native
            .as_deref(),
        Some(default.as_path())
    );
}

/// takt-player has no window yet: a program in its install folder does not make the tile startable.
#[tokio::test]
async fn takt_is_planned_and_a_program_on_the_machine_changes_nothing() {
    let machine = Machine::new("hub-detect-takt");
    machine.touch("Local/takt/bin/takt-player.exe");
    let all = look(machine.env(&[]), None).await;
    let takt = app(&all, "takt");
    assert!(!takt.installed() && takt.native.is_none());
}

#[tokio::test]
async fn docmap_is_found_in_either_place_and_has_no_state() {
    let machine = Machine::new("hub-detect-docmap");
    machine.touch("Program Files/docmap-desktop/docmap-desktop.exe");
    let all = look(machine.env(&[]), None).await;
    let docmap = app(&all, "docmap");
    assert!(docmap.installed() && docmap.run.is_none());
    let machine = Machine::new("hub-detect-docmap-local");
    machine.touch("Local/docmap-desktop/docmap-desktop.exe");
    assert!(app(&look(machine.env(&[]), None).await, "docmap").installed());
}

#[tokio::test]
async fn a_running_hub_is_believed_only_when_it_says_the_instance_of_its_file() {
    let machine = Machine::new("hub-detect-running");
    machine.tasks_program();
    let port = fake_server(200, hello(None)).await;

    write_hub_json(&machine.path("cfg-tasks"), port, "abc123");
    let all = look(machine.env(&[]), None).await;
    assert_eq!(app(&all, "tasks").run, Some(Run::Running));
    assert_eq!(app(&all, "tasks").setup, None);

    // The file of an earlier hub, and another program on its port.
    write_hub_json(&machine.path("cfg-tasks"), port, "stale");
    let all = look(machine.env(&[]), None).await;
    assert_eq!(app(&all, "tasks").run, Some(Run::Stopped));
}

#[tokio::test]
async fn a_hub_file_that_names_a_system_port_or_a_foreign_app_is_not_asked() {
    let machine = Machine::new("hub-detect-record");
    machine.tasks_program();
    // A port below 1024 that is not the catalog's.
    write_hub_json(&machine.path("cfg-tasks"), 80, "abc123");
    let all = look(machine.env(&[]), None).await;
    assert_eq!(app(&all, "tasks").run, Some(Run::Stopped));
    // A file of another app is no record of this one (it is refused when it is read).
    std::fs::write(
        machine.path("cfg-tasks/hub.json"),
        r#"{"app":"someone-else","port":20000,"pid":1,"version":"1","instance":"abc123"}"#,
    )
    .unwrap();
    let all = look(machine.env(&[]), None).await;
    assert_eq!(app(&all, "tasks").run, Some(Run::Stopped));
}

#[tokio::test]
async fn a_hub_that_says_it_needs_setup_is_running_and_needs_setup() {
    let machine = Machine::new("hub-detect-setup-running");
    machine.tasks_program();
    let port = fake_server(200, hello(Some("no_vault"))).await;
    write_hub_json(&machine.path("cfg-tasks"), port, "abc123");
    let all = look(machine.env(&[]), None).await;
    assert_eq!(app(&all, "tasks").run, Some(Run::Running));
    assert_eq!(app(&all, "tasks").setup.as_deref(), Some("no_vault"));

    // A reason that is a sentence or a path is not shown as it is.
    let port = fake_server(
        200,
        serde_json::json!({"app":"tasks-desktop","instance":"abc123","setup_required":true,
                           "setup_reason":"C:\\Users\\me\\secret vault"})
        .to_string(),
    )
    .await;
    write_hub_json(&machine.path("cfg-tasks"), port, "abc123");
    let all = look(machine.env(&[]), None).await;
    assert_eq!(app(&all, "tasks").setup.as_deref(), Some("setup_required"));
}

#[tokio::test]
async fn a_hub_that_does_not_run_needs_setup_when_its_settings_name_no_usable_vault() {
    let machine = Machine::new("hub-detect-setup-stopped");
    machine.tasks_program();
    let cfg = machine.path("cfg-tasks");
    std::fs::create_dir_all(&cfg).unwrap();
    let vault = machine.path("vault");
    std::fs::create_dir_all(&vault).unwrap();

    // No settings, no variable.
    let all = look(machine.env(&[]), None).await;
    assert_eq!(app(&all, "tasks").setup.as_deref(), Some("no_vault"));
    assert_eq!(app(&all, "tasks").run, Some(Run::Stopped));

    // The variable names a folder.
    let env = machine.env(&[("TASKS_VAULT", vault.display().to_string())]);
    assert_eq!(app(&look(env, None).await, "tasks").setup, None);

    // The variable names something that is not a folder.
    let file = machine.touch("not-a-folder.txt");
    let env = machine.env(&[("TASKS_VAULT", file.display().to_string())]);
    assert_eq!(
        app(&look(env, None).await, "tasks").setup.as_deref(),
        Some("vault_not_a_directory")
    );

    // The settings name a folder (and win over the variable).
    std::fs::write(
        cfg.join("config.json"),
        serde_json::json!({ "vault": vault }).to_string(),
    )
    .unwrap();
    let env = machine.env(&[("TASKS_VAULT", file.display().to_string())]);
    assert_eq!(app(&look(env, None).await, "tasks").setup, None);

    // Several vaults, none of them the main one.
    std::fs::write(
        cfg.join("config.json"),
        r#"{"vaults":[{"name":"a","path":"C:/x"}]}"#,
    )
    .unwrap();
    assert_eq!(
        app(&look(machine.env(&[]), None).await, "tasks").setup,
        None
    );

    // A settings file that is no JSON, or is far too large, says nothing.
    std::fs::write(cfg.join("config.json"), "{ nope").unwrap();
    assert_eq!(
        app(&look(machine.env(&[]), None).await, "tasks")
            .setup
            .as_deref(),
        Some("no_vault")
    );
    std::fs::write(
        cfg.join("config.json"),
        format!(
            r#"{{"vault":"{}","x":"{}"}}"#,
            vault.display().to_string().replace('\\', "/"),
            "a".repeat(70_000)
        ),
    )
    .unwrap();
    assert_eq!(
        app(&look(machine.env(&[]), None).await, "tasks")
            .setup
            .as_deref(),
        Some("no_vault")
    );
}

#[tokio::test]
async fn ai_runs_when_health_has_its_keys_and_blocks_a_port_that_answers_otherwise() {
    let machine = Machine::new("hub-detect-ai");
    machine.touch("Local/Programs/ai-desktop/app/ai-desktop.exe");
    let health = r#"{"status":"ok","model_router_ready":true,"backends":[]}"#;

    let port = fake_server(200, health.to_owned()).await;
    let env = machine.env(&[("AI_DESKTOP_PORT", port.to_string())]);
    assert_eq!(app(&look(env, None).await, "ai").run, Some(Run::Running));

    let port = fake_server(200, r#"{"hello":"world"}"#.to_owned()).await;
    let env = machine.env(&[("AI_DESKTOP_PORT", port.to_string())]);
    assert_eq!(app(&look(env, None).await, "ai").run, Some(Run::PortBusy));

    let port = fake_server(500, health.to_owned()).await;
    let env = machine.env(&[("AI_DESKTOP_PORT", port.to_string())]);
    assert_eq!(app(&look(env, None).await, "ai").run, Some(Run::PortBusy));

    let port = hanging_server().await;
    let env = machine.env(&[("AI_DESKTOP_PORT", port.to_string())]);
    assert_eq!(app(&look(env, None).await, "ai").run, Some(Run::PortBusy));

    // Nobody on the port: stopped (the port of the environment is a free one).
    assert_eq!(
        app(&look(machine.env(&[]), None).await, "ai").run,
        Some(Run::Stopped)
    );
    let _ = AI_PORT;
}

/// Acceptance 1: the page is there in about a second although a port takes the connection and says
/// nothing. The ports are asked at the same time, so two of them that hang cost one budget.
///
/// The clock is tokio's paused one, as in the probe's own test (`probe.rs`): no load on the machine can stretch
/// it. A paused runtime moves its clock to the next timer as soon as it has nothing to run, also while a
/// connection is still on its way or `reg.exe` runs on the blocking pool; so a busy task keeps it running
/// (`yield_now` drives the sockets without moving the clock) until both servers have read their request. From
/// then on both probes only wait for an answer, and the clock can only move to the ends of their budgets: one
/// budget when they were asked together, two when one waited for the other.
#[tokio::test(start_paused = true)]
async fn hanging_ports_cost_one_budget_together_not_one_each() {
    use std::sync::atomic::Ordering;
    use tokio::time::Instant;

    let machine = Machine::new("hub-detect-hang");
    machine.tasks_program();
    machine.touch("Local/Programs/ai-desktop/app/ai-desktop.exe");
    let (hung_hub, hub_asked) = hanging_server_that_reads().await;
    write_hub_json(&machine.path("cfg-tasks"), hung_hub, "abc123");
    let (hung_ai, ai_asked) = hanging_server_that_reads().await;
    let env = machine.env(&[("AI_DESKTOP_PORT", hung_ai.to_string())]);

    let (hub_seen, ai_seen) = (hub_asked.clone(), ai_asked.clone());
    let busy = tokio::spawn(async move {
        // A wall-clock guard only, so a probe that never comes ends the test instead of hanging it.
        let guard = std::time::Instant::now();
        while (hub_seen.load(Ordering::SeqCst) == 0 || ai_seen.load(Ordering::SeqCst) == 0)
            && guard.elapsed() < Duration::from_secs(30)
        {
            tokio::task::yield_now().await;
        }
    });
    let start = Instant::now();
    let all = look(env, None).await;
    let took = start.elapsed();
    busy.await.unwrap();
    assert!(
        hub_asked.load(Ordering::SeqCst) > 0 && ai_asked.load(Ordering::SeqCst) > 0,
        "a server never read its request (hub {}, ai {})",
        hub_asked.load(Ordering::SeqCst),
        ai_asked.load(Ordering::SeqCst)
    );
    let budget = hub_desktop::probe::BUDGET;
    assert!(
        took >= budget && took < 2 * budget,
        "two hanging ports took {took:?}, budget {budget:?}"
    );
    assert_eq!(app(&all, "tasks").run, Some(Run::Stopped));
    assert_eq!(app(&all, "ai").run, Some(Run::PortBusy));
}

#[tokio::test]
async fn a_web_variant_below_the_web_root_counts_as_installed_and_opens_as_web() {
    let machine = Machine::new("hub-detect-web");
    machine.touch("Web/tasks-web/tasks.html");
    let root = machine.path("Web");
    let all = look(machine.env(&[]), Some(root.clone())).await;
    let tasks = app(&all, "tasks");
    assert!(tasks.installed() && tasks.native.is_none() && tasks.web.is_some());
    assert_eq!(tasks.mode(), catalog::Mode::Web);
    assert!(tasks.run.is_none());

    // With a native install too, the default (native) wins.
    machine.tasks_program();
    let all = look(machine.env(&[]), Some(root)).await;
    assert_eq!(app(&all, "tasks").mode(), catalog::Mode::Native);

    // Testing has one too.
    assert!(!app(&all, "testing").installed());
    machine.touch("Web/testing-web/testing.html");
    let all = look(machine.env(&[]), Some(machine.path("Web"))).await;
    assert_eq!(app(&all, "testing").mode(), catalog::Mode::Web);

    // Rules has none: a page of that name is no install.
    machine.touch("Web/rules-web/rules.html");
    let all = look(machine.env(&[]), Some(machine.path("Web"))).await;
    assert!(!app(&all, "rules").installed());
}

/// testing-desktop falls back to `REPOS_DIR` when nothing else names its root: a tile that says "no vault is
/// set" then would be wrong.
#[tokio::test]
async fn the_testing_hub_takes_the_root_of_all_repositories_as_its_vault() {
    let machine = Machine::new("hub-detect-testing-vault");
    machine.touch(&format!(
        "Local/testing-desktop/bin/{}",
        catalog::TESTING.program_file()
    ));
    let repos = machine.path("repos");
    std::fs::create_dir_all(&repos).unwrap();
    let other = machine.path("other");
    std::fs::create_dir_all(&other).unwrap();
    let file = machine.touch("not-a-folder.txt");
    let setup = |env| async move { app(&look(env, None).await, "testing").setup.clone() };

    let all = look(machine.env(&[]), None).await;
    assert!(app(&all, "testing").installed());
    assert_eq!(setup(machine.env(&[])).await.as_deref(), Some("no_vault"));
    let env = machine.env(&[("REPOS_DIR", repos.display().to_string())]);
    assert_eq!(setup(env).await, None);
    // The app's own variable comes first, as the app reads it.
    let env = machine.env(&[
        ("TESTING_REPOS_ROOT", file.display().to_string()),
        ("REPOS_DIR", repos.display().to_string()),
    ]);
    assert_eq!(setup(env).await.as_deref(), Some("vault_not_a_directory"));
    let env = machine.env(&[
        ("TESTING_REPOS_ROOT", other.display().to_string()),
        ("REPOS_DIR", file.display().to_string()),
    ]);
    assert_eq!(setup(env).await, None);
}

#[tokio::test]
async fn without_a_web_root_the_checkouts_are_looked_for_in_the_repos_folder_and_the_home_folder() {
    let machine = Machine::new("hub-detect-webdirs");
    machine.touch("Repos/tasks-web/tasks.html");
    let env = machine.env(&[("REPOS_DIR", machine.path("Repos").display().to_string())]);
    assert!(app(&look(env, None).await, "tasks").installed());

    let machine = Machine::new("hub-detect-webdirs-home");
    machine.touch("Home/hub-web-apps/tasks-web/tasks.html");
    assert!(app(&look(machine.env(&[]), None).await, "tasks").installed());

    // A web root of the settings replaces the places, it does not add to them.
    let env = machine.env(&[]);
    let elsewhere = machine.path("Nothing");
    std::fs::create_dir_all(&elsewhere).unwrap();
    assert!(!app(&look(env, Some(elsewhere)).await, "tasks").installed());
}

#[tokio::test]
async fn a_web_page_that_is_a_link_out_of_the_web_root_is_not_found() {
    let machine = Machine::new("hub-detect-weblink");
    let outside = machine.touch("Outside/tasks-web/tasks.html");
    let root = machine.path("Web");
    std::fs::create_dir_all(&root).unwrap();
    link(&machine.path("Outside/tasks-web"), &root.join("tasks-web"));
    assert!(outside.exists());
    assert!(!app(&look(machine.env(&[]), Some(root)).await, "tasks").installed());
}

#[tokio::test]
async fn the_view_for_the_page_holds_no_path_of_the_machine() {
    let machine = Machine::new("hub-detect-view");
    machine.tasks_program();
    machine.touch("Local/docmap-desktop/docmap-desktop.exe");
    machine.touch("Web/tasks-web/tasks.html");
    let all = look(machine.env(&[]), Some(machine.path("Web"))).await;
    let views: Vec<_> = all.iter().map(AppState::view).collect();
    let text = serde_json::to_string(&views).unwrap();
    for needle in [
        machine.path("").display().to_string(),
        machine.path("").display().to_string().replace('\\', "/"),
        "Local".to_owned(),
        // A path of Windows in JSON has doubled backslashes; a drive has a colon and a slash.
        "\\\\".to_owned(),
        "C:".to_owned(),
        "E:".to_owned(),
        "docmap-desktop.exe".to_owned(),
    ] {
        assert!(!text.contains(&needle), "{needle} is in {text}");
    }
    // What the page does get.
    let tasks = views.iter().find(|v| v.id == "tasks").unwrap();
    assert!(tasks.installed && tasks.native && tasks.web);
    assert_eq!(tasks.default_mode, "native");
    assert!(!tasks.repo.private);
    assert!(
        views
            .iter()
            .find(|v| v.id == "docmap")
            .unwrap()
            .repo
            .private
    );
}

#[tokio::test]
async fn an_answer_is_held_for_its_time_and_forgotten_on_request() {
    let machine = Machine::new("hub-detect-cache");
    let detector = Detector::with_ttl(machine.env(&[]), None, Duration::from_secs(60));
    let first = detector.apps().await;
    machine.tasks_program();
    let second = detector.apps().await;
    assert!(std::sync::Arc::ptr_eq(&first, &second), "held");
    assert!(!app(&second, "tasks").installed());
    detector.invalidate();
    let third = detector.apps().await;
    assert!(app(&third, "tasks").installed(), "looked at again");
    assert!(detector.app("tasks").await.is_some());
    assert!(detector.app("nope").await.is_none());
}

#[tokio::test]
async fn an_app_the_overlay_hides_is_not_listed_and_the_others_follow_its_order() {
    let machine = Machine::new("hub-detect-overlay");
    let overlay = Overlay::parse(
        r#"{"schema":"hub-catalog/1","hidden":["streamtap","ai"],"order":["testing","rules"]}"#,
    )
    .unwrap();
    let detector = Detector::with_ttl(machine.env(&[]), None, Duration::ZERO).with_overlay(overlay);
    let ids: Vec<&str> = detector.apps().await.iter().map(|a| a.entry.id).collect();
    assert_eq!(
        ids,
        [
            "testing",
            "rules",
            "tasks",
            "docmap",
            "telemetry",
            "pult",
            "takt"
        ]
    );
    assert!(detector.hides("ai") && !detector.hides("tasks"));
    assert!(detector.app("ai").await.is_none());
}

/// A route of pult is a running hub: the tile says so and can stop it. One that says another instance is not.
#[tokio::test]
async fn a_running_route_of_pult_is_seen_and_can_be_stopped() {
    let machine = Machine::new("hub-detect-pult-runs");
    machine.touch(&format!("Local/pult/bin/{}", catalog::PULT.program_file()));
    let dir = machine.path("cfg-pult");
    std::fs::create_dir_all(&dir).unwrap();
    let record = |port, instance: &str| appkit_core::registry::HubRecord {
        app: "pult".to_owned(),
        port,
        pid: 4242,
        version: "0.1.0".to_owned(),
        instance: instance.to_owned(),
    };
    let port = fake_server(
        200,
        r#"{"app":"pult","instance":"abc123","setup_required":false}"#.to_owned(),
    )
    .await;
    appkit_core::registry::write_record(&dir, &record(port, "abc123")).unwrap();
    let all = look(machine.env(&[]), None).await;
    assert_eq!(app(&all, "pult").run, Some(Run::Running));
    assert!(app(&all, "pult").view().stoppable);

    appkit_core::registry::write_record(&dir, &record(port, "another")).unwrap();
    let all = look(machine.env(&[]), None).await;
    assert_eq!(app(&all, "pult").run, Some(Run::Stopped));
    assert!(!app(&all, "pult").view().stoppable);
}

#[tokio::test]
async fn only_a_running_hub_of_an_appkit_app_can_be_stopped() {
    let machine = Machine::new("hub-detect-stoppable");
    machine.tasks_program();
    machine.program("Local/docmap-desktop/docmap-desktop.exe");
    let port = fake_server(200, hello(None)).await;
    let stoppable = |all: &[AppState], id: &str| app(all, id).view().stoppable;
    let all = look(machine.env(&[]), None).await;
    assert!(!stoppable(&all, "tasks"), "installed, not running");
    write_hub_json(&machine.path("cfg-tasks"), port, "abc123");
    let all = look(machine.env(&[]), None).await;
    assert!(stoppable(&all, "tasks"));
    assert!(!stoppable(&all, "docmap") && !stoppable(&all, "rules"));
}

/// A registry that holds the login entry of tasks only: `None` for what it cannot tell.
fn login_of_tasks_only(identity: &'static appkit_core::identity::AppIdentity) -> Option<bool> {
    Some(identity.app == catalog::TASKS.app)
}

#[tokio::test]
async fn the_login_entry_is_read_for_an_installed_app_of_the_kit_only() {
    let machine = Machine::new("hub-detect-autostart");
    machine.tasks_program();
    machine.program(&format!(
        "Local/rules-desktop/bin/{}",
        catalog::RULES.program_file()
    ));
    machine.program("Local/docmap-desktop/docmap-desktop.exe");
    let detector = Detector::with_ttl(machine.env(&[]), None, Duration::ZERO)
        .with_autostart(login_of_tasks_only);
    let all = detector.apps().await.as_ref().clone();
    assert_eq!(app(&all, "tasks").view().autostart, Some(true));
    assert_eq!(app(&all, "rules").view().autostart, Some(false));
    // A program that is no app of the kit has no login entry of the kit to read.
    assert_eq!(app(&all, "docmap").view().autostart, None);
    // The page gets the word as `true`, `false` or `null`, never missing.
    let json = |id: &str| serde_json::to_value(app(&all, id).view()).unwrap();
    assert_eq!(json("tasks")["autostart"], true);
    assert_eq!(json("rules")["autostart"], false);
    assert!(json("docmap")["autostart"].is_null());
    // An app that is not installed is not asked about at all.
    let empty = Machine::new("hub-detect-autostart-empty");
    let detector = Detector::with_ttl(empty.env(&[]), None, Duration::ZERO)
        .with_autostart(login_of_tasks_only);
    for state in detector.apps().await.iter() {
        assert_eq!(state.autostart, None, "{}", state.entry.id);
    }
    // The default tells nothing: a test never reads the registry of the machine.
    let detector = Detector::with_ttl(machine.env(&[]), None, Duration::ZERO);
    assert_eq!(app(&detector.apps().await, "tasks").autostart, None);
}

#[tokio::test]
async fn the_build_of_a_running_app_is_taken_from_hello_in_its_short_form_only() {
    let machine = Machine::new("hub-detect-build");
    machine.tasks_program();
    for (build, want) in [
        (serde_json::json!("9f3b7ba"), Some("9f3b7ba")),
        (serde_json::json!(null), None),
        (serde_json::json!("not a build"), None),
        (serde_json::json!("<script>"), None),
        (serde_json::json!("a".repeat(41)), None),
    ] {
        let port = fake_server(
            200,
            serde_json::json!({"app":"tasks-desktop","instance":"abc123","build":build})
                .to_string(),
        )
        .await;
        write_hub_json(&machine.path("cfg-tasks"), port, "abc123");
        let all = look(machine.env(&[]), None).await;
        let tasks = app(&all, "tasks");
        assert_eq!(tasks.build.as_deref(), want, "{build}");
        assert_eq!(tasks.view().build.as_deref(), want, "{build}");
    }
    // An app that does not run, or one that does not say it, has none.
    let port = fake_server(200, hello(None)).await;
    write_hub_json(&machine.path("cfg-tasks"), port, "abc123");
    assert_eq!(
        app(&look(machine.env(&[]), None).await, "tasks").build,
        None
    );
    write_hub_json(&machine.path("cfg-tasks"), port, "stale");
    assert_eq!(
        app(&look(machine.env(&[]), None).await, "tasks").build,
        None
    );
}

/// The links of the hub count what the page counts: the installed apps the overlay does not hide.
#[tokio::test]
async fn the_installed_count_is_that_of_the_page() {
    let machine = Machine::new("hub-detect-count");
    let detector = Detector::with_ttl(machine.env(&[]), None, Duration::ZERO);
    assert_eq!(detector.installed_count().await, 0);
    machine.tasks_program();
    machine.touch(&format!("Local/pult/bin/{}", catalog::PULT.program_file()));
    let page = detector
        .apps()
        .await
        .iter()
        .filter(|a| a.installed())
        .count();
    assert_eq!(page, 2);
    assert_eq!(detector.installed_count().await, page);

    let overlay = Overlay::parse(r#"{"schema":"hub-catalog/1","hidden":["pult"]}"#).unwrap();
    let hiding = Detector::with_ttl(machine.env(&[]), None, Duration::ZERO).with_overlay(overlay);
    assert_eq!(hiding.installed_count().await, 1);
}
