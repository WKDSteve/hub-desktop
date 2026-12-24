//! The server of the hub: the `appkit-hub` core, a runtime that holds the look at the machine, and the
//! routes of the hub below `/api/hub/`.
//!
//! The hub has no vault and no engine, so it does not call `setup::run` and hands the core a runtime
//! without vaults (`vaults: None`). Its routes are closed to anything without a session; `hello` is the
//! only one that is open.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use appkit_core::authn::{Clock, Secret};
use appkit_hub::{
    serve, Core, GuardRules, HubStatus, Limits, Pages, RunningServer, Runtime, ServeParts,
};
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, RawQuery, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::ciwatch::Watcher;
use crate::detect::Detector;
use crate::launch::{LaunchError, Launcher, Outcome, Request};
use crate::monitor::{Monitor, RunRefused};
use crate::prefs::{Prefs, PrefsError};
use crate::releases::Releases;
use crate::update::{Queued, UpdateError, Updater};
use crate::IDENTITY;

/// What the hub keeps: the status `hello` reports (it has no engine) and the way to look at the machine.
/// It starts and stops nothing.
pub struct HubRuntime {
    status: HubStatus,
    detector: Arc<Detector>,
    launcher: Arc<Launcher>,
    prefs: Arc<Prefs>,
    monitor: Arc<Monitor>,
    updater: Arc<Updater>,
    ci: Arc<Watcher>,
    releases: Releases,
}

impl HubRuntime {
    /// The runtime of a hub that has no engine: `hello` says it is not ready for one, and that is right.
    #[must_use]
    pub fn new(
        detector: Arc<Detector>,
        launcher: Arc<Launcher>,
        prefs: Arc<Prefs>,
        monitor: Arc<Monitor>,
        updater: Arc<Updater>,
        ci: Arc<Watcher>,
    ) -> Self {
        Self {
            status: HubStatus {
                engine_ready: false,
                problem: None,
                capabilities: Vec::new(),
            },
            detector,
            launcher,
            prefs,
            monitor,
            updater,
            ci,
            releases: Releases::Github,
        }
    }

    /// Where the page asks for rolling releases (GitHub without this).
    #[must_use]
    pub fn with_releases(mut self, releases: Releases) -> Self {
        self.releases = releases;
        self
    }

    #[must_use]
    pub fn releases(&self) -> Releases {
        self.releases
    }

    #[must_use]
    pub fn prefs(&self) -> &Arc<Prefs> {
        &self.prefs
    }

    #[must_use]
    pub fn launcher(&self) -> &Arc<Launcher> {
        &self.launcher
    }

    #[must_use]
    pub fn monitor(&self) -> &Arc<Monitor> {
        &self.monitor
    }

    #[must_use]
    pub fn detector(&self) -> &Arc<Detector> {
        &self.detector
    }

    #[must_use]
    pub fn updater(&self) -> &Arc<Updater> {
        &self.updater
    }

    #[must_use]
    pub fn ci(&self) -> &Arc<Watcher> {
        &self.ci
    }
}

impl Runtime for HubRuntime {
    type Target = ();

    fn status(&self) -> &HubStatus {
        &self.status
    }

    fn stop(&self) {}
}

/// How the server is started. Everything that is not the page is a decision of the caller, so that a
/// test can hold the clock, the secrets and the machine it looks at.
pub struct ServerConfig {
    /// Must be loopback; port 0 picks a free port.
    pub addr: SocketAddr,
    pub limits: Limits,
    pub clock: Arc<dyn Clock>,
    pub pairing_ttl: Duration,
    pub control_secret: Secret,
    pub instance: Secret,
    pub ui: Arc<dyn Pages>,
    pub detector: Arc<Detector>,
    pub launcher: Arc<Launcher>,
    pub prefs: Arc<Prefs>,
    /// The export folder of testing.nvim the monitor reads (none: the page shows no monitor).
    pub monitor: Arc<Monitor>,
    /// What updates the apps ([`Updater::disabled`] where nothing may be updated).
    pub updater: Arc<Updater>,
    /// What the CI watcher is at (`ciwatch::Watcher::off` where it does not run).
    pub ci: Arc<Watcher>,
    /// Where the page asks for rolling releases: GitHub, or the fake of a demo machine (a debug build only,
    /// [`Releases::of`]).
    pub releases: Releases,
}

/// The one other address the page may fetch from: GitHub, for the update badge (`ui/src/lib/updates.ts`).
pub const RELEASES_ORIGIN: &str = crate::releases::GITHUB;

/// The names (below `/api/hub/`) of the routes that need a session. The security matrix reads them
/// from here: a route added to [`routes`] and left out of this list would be a route the matrix
/// never tries (`tests/it/hub.rs` asks every name with a session).
pub const DATA_ROUTES: [&str; 6] = [
    "apps",
    "monitor",
    "monitor/cases",
    "updates",
    "ci",
    "auto-update",
];

/// `GET /api/hub/apps`: the apps of the catalog and what the machine says about each. No path of the
/// machine is in it.
async fn apps(State(core): State<Arc<Core<HubRuntime>>>) -> Json<Value> {
    let found = core.rt().detector().apps().await;
    let views: Vec<_> = found.iter().map(|a| a.view()).collect();
    Json(json!({ "apps": views }))
}

/// `GET /api/hub/monitor`: the light of each repository of the export folder of testing.nvim. It reads
/// the folder on every call (a few small files); it holds no history and starts nothing.
async fn monitor(State(core): State<Arc<Core<HubRuntime>>>) -> Json<Value> {
    let monitor = Arc::clone(core.rt().monitor());
    // The files are read on a thread of their own: a slow disk does not hold up the server.
    let reading = tokio::task::spawn_blocking(move || monitor.read())
        .await
        .unwrap_or(crate::monitor::Reading::Problem {
            problem: "the export cannot be read",
        });
    Json(serde_json::to_value(reading).unwrap_or(Value::Null))
}

/// `GET /api/hub/ci`: what the CI watcher is at: off (why), waiting for its first round, or its last round (the
/// verdicts it wrote, the hints, a problem), and its settings with the bounds of the field (`settings`). Repository
/// names, task ids and fixed words only.
async fn ci(State(core): State<Arc<Core<HubRuntime>>>) -> Json<Value> {
    let prefs = Arc::clone(core.rt().prefs());
    // The settings are a file: read on a thread of their own, as the monitor's.
    let schedule = tokio::task::spawn_blocking(move || prefs.ci_schedule().0)
        .await
        .unwrap_or_default();
    // The switch counts at once, not only when the loop reads it on its next tick.
    let mut view = core.rt().ci().view_for(schedule);
    if let Some(doc) = view.as_object_mut() {
        doc.insert(
            "settings".to_owned(),
            crate::ciwatch::settings_view(schedule),
        );
    }
    Json(view)
}

/// What the options of the CI watcher send: the switch and the interval in minutes. Nothing else is read.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CiSettingsBody {
    on: bool,
    interval_min: u64,
}

/// `POST /api/hub/ci/settings`: switch the CI watcher and set its interval (1 to 60 minutes), in `config.json`.
/// The watcher reads them before its next round, without a new start.
async fn ci_settings(State(core): State<Arc<Core<HubRuntime>>>, body: Bytes) -> Response {
    let Ok(parsed) = serde_json::from_slice::<CiSettingsBody>(&body) else {
        return appkit_hub::error_body(
            StatusCode::BAD_REQUEST,
            "bad_request",
            "the body is not {\"on\": ..., \"interval_min\": ...}",
        );
    };
    let schedule = crate::ciwatch::Schedule {
        on: parsed.on,
        interval_min: parsed.interval_min,
    };
    let prefs = Arc::clone(core.rt().prefs());
    let done = tokio::task::spawn_blocking(move || prefs.set_ci(schedule))
        .await
        .unwrap_or_else(|_| Err(PrefsError::Failed("the write broke off".to_owned())));
    match done {
        Ok(()) => Json(json!({ "result": "saved" })).into_response(),
        Err(PrefsError::Invalid(why)) => {
            appkit_hub::error_body(StatusCode::BAD_REQUEST, "bad_request", why)
        }
        Err(PrefsError::Failed(why)) => {
            eprintln!("settings: {why}");
            appkit_hub::error_body(
                StatusCode::INTERNAL_SERVER_ERROR,
                "not_saved",
                "the settings could not be written",
            )
        }
        Err(PrefsError::UnknownApp | PrefsError::NotAvailable(_)) => appkit_hub::error_body(
            StatusCode::INTERNAL_SERVER_ERROR,
            "not_saved",
            "the settings could not be written",
        ),
    }
}

/// `GET /api/hub/monitor/cases?key=<key>`: the red cases of the last run of one repository of the export
/// (`repos/<key>.json`). A key that is not one of the export is a problem of the reading, not an error.
async fn monitor_cases(
    State(core): State<Arc<Core<HubRuntime>>>,
    RawQuery(query): RawQuery,
) -> Json<Value> {
    let monitor = Arc::clone(core.rt().monitor());
    let key = key_of(query.as_deref()).to_owned();
    let reading = tokio::task::spawn_blocking(move || monitor.cases(&key))
        .await
        .unwrap_or(crate::monitor::CasesReading::Problem {
            problem: "the export cannot be read",
        });
    Json(serde_json::to_value(reading).unwrap_or(Value::Null))
}

/// The value of `key=` in a query, as it is: a key of the export is letters, digits, `.`, `_` and `-` only, so
/// it is never percent-encoded, and an encoded one is no key (`monitor::plain_key` refuses it).
fn key_of(query: Option<&str>) -> &str {
    query
        .unwrap_or_default()
        .split('&')
        .find_map(|pair| pair.strip_prefix("key="))
        .unwrap_or_default()
}

/// What the button of the monitor sends: a repository of the export and, for a red case, its file.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RunBody {
    key: String,
    file: Option<String>,
}

/// `POST /api/hub/monitor/run` `{ "key": "<key>", "file"?: "<file>" }`: ask testing-desktop for a run of a repository
/// of the export (of the spec file of a red case). The hub takes the key and the file only when the export, read now,
/// has them; it starts the program of testing-desktop with `open --run`, whose page asks the person. The hub starts
/// no run itself.
async fn monitor_run(State(core): State<Arc<Core<HubRuntime>>>, body: Bytes) -> Response {
    let Ok(parsed) = serde_json::from_slice::<RunBody>(&body) else {
        return appkit_hub::error_body(
            StatusCode::BAD_REQUEST,
            "bad_request",
            "the body is not {\"key\": ..., \"file\"?: ...}",
        );
    };
    let monitor = Arc::clone(core.rt().monitor());
    let asked =
        tokio::task::spawn_blocking(move || monitor.run_ask(&parsed.key, parsed.file.as_deref()))
            .await;
    let ask = match asked {
        Ok(Ok(ask)) => ask,
        Ok(Err(RunRefused::NoExport)) => {
            return appkit_hub::error_body(
                StatusCode::CONFLICT,
                "no_export",
                "no export folder of testing.nvim is named",
            );
        }
        Ok(Err(RunRefused::UnknownRepo)) => {
            return appkit_hub::error_body(
                StatusCode::NOT_FOUND,
                "unknown_repo",
                "the export has no such repository",
            );
        }
        Ok(Err(RunRefused::UnknownFile)) => {
            return appkit_hub::error_body(
                StatusCode::NOT_FOUND,
                "unknown_file",
                "the last run of the repository has no such red case",
            );
        }
        Err(_) => {
            return appkit_hub::error_body(
                StatusCode::INTERNAL_SERVER_ERROR,
                "run_failed",
                "the export could not be read",
            );
        }
    };
    let launcher = Arc::clone(core.rt().launcher());
    match launcher.run_tests(&ask).await {
        Ok(Outcome::Starting) => Json(json!({ "result": "starting" })).into_response(),
        Ok(_) => Json(json!({ "result": "started" })).into_response(),
        Err(LaunchError::UnknownApp) => appkit_hub::error_body(
            StatusCode::CONFLICT,
            "not_available",
            "testing-desktop is not listed",
        ),
        Err(LaunchError::NotInstalled) => appkit_hub::error_body(
            StatusCode::CONFLICT,
            "not_installed",
            "testing-desktop is not installed",
        ),
        Err(LaunchError::NotAvailable(_)) => appkit_hub::error_body(
            StatusCode::CONFLICT,
            "not_available",
            "testing-desktop cannot be asked for a run",
        ),
        Err(other) => {
            // What went wrong may hold a path: it goes to the console of the hub, not to the page.
            eprintln!("monitor run: {other:?}");
            appkit_hub::error_body(
                StatusCode::BAD_GATEWAY,
                "start_failed",
                "testing-desktop could not be started",
            )
        }
    }
}

/// The routes that change something (a `POST`, a session and a JSON body): `{id}` stands for an app. The
/// tests ask each of them without a session, with a wrong content type and with a body that is not one.
pub const MUTATION_ROUTES: [&str; 12] = [
    "apps/{id}/launch",
    "apps/{id}/mode",
    "rescan",
    "apps/{id}/stop",
    "apps/{id}/update",
    "update-all",
    "apps/{id}/autostart",
    "ci/settings",
    "update-self",
    "monitor/run",
    "check-self",
    "auto-update/settings",
];

/// What a click sends: a mode, or nothing (the default of the app). Nothing else is read.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LaunchBody {
    mode: Option<String>,
}

fn request_of(body: &[u8]) -> Result<Request, &'static str> {
    if body.iter().all(u8::is_ascii_whitespace) {
        return Ok(Request::Default);
    }
    let parsed: LaunchBody =
        serde_json::from_slice(body).map_err(|_| "the body is not {\"mode\": ...}")?;
    match parsed.mode.as_deref() {
        None => Ok(Request::Default),
        Some("native") => Ok(Request::Native),
        Some("web") => Ok(Request::Web),
        Some("setup") => Ok(Request::Setup),
        Some(_) => Err("mode is native, web or setup"),
    }
}

/// `POST /api/hub/apps/{id}/launch`: start an app. The answer comes at once and does not wait for the app.
async fn launch(
    State(core): State<Arc<Core<HubRuntime>>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let ask = match request_of(&body) {
        Ok(ask) => ask,
        Err(why) => return appkit_hub::error_body(StatusCode::BAD_REQUEST, "bad_request", why),
    };
    let launcher = Arc::clone(core.rt().launcher());
    match launcher.launch(&id, ask).await {
        Ok(outcome) => Json(json!({
            "result": match outcome {
                Outcome::Started => "started",
                Outcome::Starting => "starting",
                Outcome::Opened => "opened",
                Outcome::SetupRequired => "setup_required",
                Outcome::Stopping => "stopping",
                Outcome::NotRunning => "not_running",
                Outcome::Running => "running",
            }
        }))
        .into_response(),
        Err(LaunchError::UnknownApp) => {
            appkit_hub::error_body(StatusCode::NOT_FOUND, "not_found", "no such app")
        }
        Err(LaunchError::NotInstalled) => appkit_hub::error_body(
            StatusCode::CONFLICT,
            "not_installed",
            "the app is not installed",
        ),
        Err(LaunchError::NotAvailable(what)) => appkit_hub::error_body(
            StatusCode::CONFLICT,
            "not_available",
            &format!("the app has no {what} mode"),
        ),
        Err(LaunchError::PortBusy) => appkit_hub::error_body(
            StatusCode::CONFLICT,
            "port_busy",
            "something else answers on the port of the app",
        ),
        Err(LaunchError::WebUnavailable) => appkit_hub::error_body(
            StatusCode::SERVICE_UNAVAILABLE,
            "web_unavailable",
            "the web variants are not served (the port is taken)",
        ),
        Err(LaunchError::Failed(why)) => {
            // What went wrong may hold a path: it goes to the console of the hub, not to the page.
            eprintln!("launch {id}: {why}");
            appkit_hub::error_body(
                StatusCode::BAD_GATEWAY,
                "start_failed",
                "the app could not be started",
            )
        }
    }
}

/// `POST /api/hub/apps/{id}/stop`: ask an app that runs to stop. The body is `{}`; nothing in it is read.
async fn stop(
    State(core): State<Arc<Core<HubRuntime>>>,
    Path(id): Path<String>,
    _body: Bytes,
) -> Response {
    let launcher = Arc::clone(core.rt().launcher());
    match launcher.stop(&id).await {
        Ok(Outcome::Stopping) => Json(json!({ "result": "stopping" })).into_response(),
        Ok(Outcome::NotRunning) => Json(json!({ "result": "not_running" })).into_response(),
        Ok(_) => Json(json!({ "result": "starting" })).into_response(),
        Err(LaunchError::UnknownApp) => {
            appkit_hub::error_body(StatusCode::NOT_FOUND, "not_found", "no such app")
        }
        Err(LaunchError::NotInstalled) => appkit_hub::error_body(
            StatusCode::CONFLICT,
            "not_installed",
            "the app is not installed",
        ),
        Err(LaunchError::NotAvailable(_)) => appkit_hub::error_body(
            StatusCode::CONFLICT,
            "not_available",
            "the hub cannot stop this app",
        ),
        Err(other) => {
            eprintln!("stop {id}: {other:?}");
            appkit_hub::error_body(
                StatusCode::BAD_GATEWAY,
                "stop_failed",
                "the app could not be asked to stop",
            )
        }
    }
}

/// What a choice of the mode sends: `native`, `web`, or `null` to go back to the default of the app.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModeBody {
    mode: Option<String>,
}

/// `POST /api/hub/apps/{id}/mode`: the mode a click opens for the app, kept in the settings.
async fn choose_mode(
    State(core): State<Arc<Core<HubRuntime>>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let Ok(parsed) = serde_json::from_slice::<ModeBody>(&body) else {
        return appkit_hub::error_body(
            StatusCode::BAD_REQUEST,
            "bad_request",
            "the body is not {\"mode\": ...}",
        );
    };
    let mode = match parsed.mode.as_deref().map(crate::config::mode_of) {
        None => None,
        Some(Some(mode)) => Some(mode),
        Some(None) => {
            return appkit_hub::error_body(
                StatusCode::BAD_REQUEST,
                "bad_request",
                "mode is native, web or null",
            );
        }
    };
    let prefs = Arc::clone(core.rt().prefs());
    // The writer waits for the lock of `config.json` (up to seconds while an app holds it): off the threads that
    // answer requests.
    let done = tokio::task::spawn_blocking(move || prefs.set_mode(&id, mode))
        .await
        .unwrap_or_else(|_| Err(PrefsError::Failed("the write broke off".to_owned())));
    match done {
        Ok(()) => Json(json!({ "result": "saved" })).into_response(),
        Err(PrefsError::UnknownApp) => {
            appkit_hub::error_body(StatusCode::NOT_FOUND, "not_found", "no such app")
        }
        Err(PrefsError::NotAvailable(what)) => appkit_hub::error_body(
            StatusCode::CONFLICT,
            "not_available",
            &format!("the app has no {what} mode"),
        ),
        Err(PrefsError::Invalid(why)) => {
            appkit_hub::error_body(StatusCode::BAD_REQUEST, "bad_request", why)
        }
        Err(PrefsError::Failed(why)) => {
            eprintln!("settings: {why}");
            appkit_hub::error_body(
                StatusCode::INTERNAL_SERVER_ERROR,
                "not_saved",
                "the settings could not be written",
            )
        }
    }
}

/// What the switch of a tile sends: on or off. Nothing else is read.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AutostartBody {
    on: bool,
}

/// `POST /api/hub/apps/{id}/autostart` `{ "on": bool }`: the app starts with the login, or not. The same state
/// the app shows and switches itself (`appkit_hub::loginstate`); the tiles answer it afterwards in `autostart`.
async fn switch_autostart(
    State(core): State<Arc<Core<HubRuntime>>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let Ok(parsed) = serde_json::from_slice::<AutostartBody>(&body) else {
        return appkit_hub::error_body(
            StatusCode::BAD_REQUEST,
            "bad_request",
            "the body is not {\"on\": true | false}",
        );
    };
    let prefs = Arc::clone(core.rt().prefs());
    // The writer runs `reg.exe`: off the threads that answer requests.
    let done = tokio::task::spawn_blocking(move || prefs.set_autostart(&id, parsed.on)).await;
    match done {
        Ok(Ok(())) => Json(json!({ "result": "saved" })).into_response(),
        Ok(Err(PrefsError::UnknownApp)) => {
            appkit_hub::error_body(StatusCode::NOT_FOUND, "not_found", "no such app")
        }
        Ok(Err(PrefsError::NotAvailable(_))) => appkit_hub::error_body(
            StatusCode::CONFLICT,
            "not_available",
            "the start with the login of this app cannot be switched here",
        ),
        Ok(Err(PrefsError::Invalid(why))) => {
            appkit_hub::error_body(StatusCode::BAD_REQUEST, "bad_request", why)
        }
        Ok(Err(PrefsError::Failed(why))) => {
            eprintln!("autostart: {why}");
            appkit_hub::error_body(
                StatusCode::BAD_GATEWAY,
                "autostart_failed",
                "the start with the login could not be switched",
            )
        }
        Err(_) => appkit_hub::error_body(
            StatusCode::INTERNAL_SERVER_ERROR,
            "autostart_failed",
            "the start with the login could not be switched",
        ),
    }
}

/// `GET /api/hub/updates`: per listed app what can be updated on this machine (`ready` or why not) and its last
/// update, with the last lines of what the steps printed; `hub`, the same for the hub itself; and `releases`, the
/// origin the page asks for rolling releases (the one the `connect-src` of its pages allows).
async fn updates(State(core): State<Arc<Core<HubRuntime>>>) -> Json<Value> {
    let updater = Arc::clone(core.rt().updater());
    let views = updater.views().await;
    Json(json!({
        "apps": views,
        "hub": updater.self_view(),
        "releases": core.rt().releases().origin(),
    }))
}

/// `GET /api/hub/auto-update`: the choice of the person about updates without a click (`all`, `apps`,
/// `hint_shown`; nothing is ticked until a person ticks it), why it cannot be used (`off`, a sentence), why this
/// machine installs no program (`no_programs`), what the last round came to (`lines`, fixed words) and what the
/// rounds installed since a person last looked (`updated`). No path of the machine is in it.
async fn auto_update(State(core): State<Arc<Core<HubRuntime>>>) -> Json<Value> {
    let updater = Arc::clone(core.rt().updater());
    let role = updater.config().role;
    let Some(desk) = updater.desk().cloned() else {
        return Json(crate::auto_host::Desk::new(None).view(role));
    };
    // The choice is a file: read on a thread of its own, as the monitor's.
    let view = tokio::task::spawn_blocking(move || desk.view(role))
        .await
        .unwrap_or(Value::Null);
    Json(view)
}

/// What the boxes send, one thing at a time: `{"all": bool}`, `{"id": "<app>", "on": bool}`,
/// `{"hint_shown": true}` or `{"seen": true}`. Nothing else is read.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AutoUpdateBody {
    all: Option<bool>,
    id: Option<String>,
    on: Option<bool>,
    hint_shown: Option<bool>,
    seen: Option<bool>,
}

/// The one choice of a body, or why it is none. An app is one of the catalog that is shown: its id is never
/// written as it came.
fn auto_choice(
    body: &[u8],
    shown: impl Fn(&str) -> Option<&'static str>,
) -> Result<crate::auto_host::Choice, (StatusCode, &'static str, &'static str)> {
    use crate::auto_host::Choice;
    const SHAPE: &str = "the body is one of {\"all\": ...}, {\"id\": ..., \"on\": ...}, {\"hint_shown\": true}, {\"seen\": true}";
    let bad = (StatusCode::BAD_REQUEST, "bad_request", SHAPE);
    let Ok(parsed) = serde_json::from_slice::<AutoUpdateBody>(body) else {
        return Err(bad);
    };
    match parsed {
        AutoUpdateBody {
            all: Some(on),
            id: None,
            on: None,
            hint_shown: None,
            seen: None,
        } => Ok(Choice::All(on)),
        AutoUpdateBody {
            all: None,
            id: Some(id),
            on: Some(on),
            hint_shown: None,
            seen: None,
        } => shown(&id).map(|id| Choice::App(id, on)).ok_or((
            StatusCode::NOT_FOUND,
            "not_found",
            "no such app",
        )),
        AutoUpdateBody {
            all: None,
            id: None,
            on: None,
            hint_shown: Some(true),
            seen: None,
        } => Ok(Choice::HintShown),
        AutoUpdateBody {
            all: None,
            id: None,
            on: None,
            hint_shown: None,
            seen: Some(true),
        } => Ok(Choice::Seen),
        _ => Err(bad),
    }
}

/// `POST /api/hub/auto-update/settings`: tick or clear the box of the hub or of one app, or say that the note of
/// the first start or what the rounds installed was seen. A choice whose file cannot be used is not written over.
async fn auto_update_settings(State(core): State<Arc<Core<HubRuntime>>>, body: Bytes) -> Response {
    use crate::auto_host::Refused;
    let detector = Arc::clone(core.rt().detector());
    let shown = |id: &str| {
        crate::catalog::find(id)
            .filter(|e| !detector.hides(e.id))
            .map(|e| e.id)
    };
    let choice = match auto_choice(&body, shown) {
        Ok(choice) => choice,
        Err((status, code, why)) => return appkit_hub::error_body(status, code, why),
    };
    let Some(desk) = core.rt().updater().desk().cloned() else {
        return appkit_hub::error_body(
            StatusCode::CONFLICT,
            "not_available",
            crate::auto_host::NO_FOLDER,
        );
    };
    let done = tokio::task::spawn_blocking(move || desk.choose(choice))
        .await
        .unwrap_or(Err(Refused::Failed(crate::auto_host::NOT_SAVED)));
    match done {
        Ok(()) => Json(json!({ "result": "saved" })).into_response(),
        Err(Refused::Broken(why)) => appkit_hub::error_body(StatusCode::CONFLICT, "broken", why),
        Err(Refused::Failed(why)) => {
            appkit_hub::error_body(StatusCode::INTERNAL_SERVER_ERROR, "not_saved", why)
        }
    }
}

/// A request that changes something is a person at the page of the hub: no update without a click starts while
/// one is (`auto_update::QUIET`). What the page asks by itself (every `GET`) does not count.
async fn person_at_the_page(
    State(core): State<Arc<Core<HubRuntime>>>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    if request.method() == axum::http::Method::POST
        && let Some(desk) = core.rt().updater().desk()
    {
        desk.touch();
    }
    next.run(request).await
}

/// `POST /api/hub/check-self`: which releases of the hub GitHub names (`release`, the newest `vX.Y.Z`; `build`, the
/// commit of the rolling build). The hub asks with `gh`; the page fetches nothing for it. The body is `{}`; nothing
/// in it is read.
async fn check_self(State(core): State<Arc<Core<HubRuntime>>>, _body: Bytes) -> Response {
    match core.rt().updater().hub_releases().await {
        Ok(found) => Json(found).into_response(),
        Err(why) => appkit_hub::error_body(
            StatusCode::CONFLICT,
            why,
            "the releases of the hub cannot be asked for here",
        ),
    }
}

/// `POST /api/hub/update-self`: queue an update of the hub itself from its rolling build. The body is `{}`; nothing
/// in it is read. Its install stops this hub: the page then pairs with the new one.
async fn update_self(State(core): State<Arc<Core<HubRuntime>>>, _body: Bytes) -> Response {
    match core.rt().updater().request_self() {
        Ok(Queued::Queued) => Json(json!({ "result": "queued" })).into_response(),
        Ok(Queued::Already) => Json(json!({ "result": "already" })).into_response(),
        Err(UpdateError::NotUpdatable(why)) => appkit_hub::error_body(
            StatusCode::CONFLICT,
            "not_updatable",
            &format!("the hub cannot update itself here ({why})"),
        ),
        Err(UpdateError::UnknownApp) => {
            appkit_hub::error_body(StatusCode::NOT_FOUND, "not_found", "no such app")
        }
    }
}

/// `POST /api/hub/apps/{id}/update`: queue an update of one app. The body is `{}`; nothing in it is read: what
/// runs is decided by the catalog and the machine. The answer comes at once.
async fn update(
    State(core): State<Arc<Core<HubRuntime>>>,
    Path(id): Path<String>,
    _body: Bytes,
) -> Response {
    let updater = Arc::clone(core.rt().updater());
    match updater.request(&id).await {
        Ok(Queued::Queued) => Json(json!({ "result": "queued" })).into_response(),
        Ok(Queued::Already) => Json(json!({ "result": "already" })).into_response(),
        Err(UpdateError::UnknownApp) => {
            appkit_hub::error_body(StatusCode::NOT_FOUND, "not_found", "no such app")
        }
        Err(UpdateError::NotUpdatable(why)) => appkit_hub::error_body(
            StatusCode::CONFLICT,
            "not_updatable",
            &format!("the app cannot be updated here ({why})"),
        ),
    }
}

/// `POST /api/hub/update-all`: queue an update of every listed app that has something to update here; they
/// run one after the other, and a failure of one goes on with the next.
async fn update_all(State(core): State<Arc<Core<HubRuntime>>>, _body: Bytes) -> Json<Value> {
    let queued = Arc::clone(core.rt().updater()).request_all().await;
    Json(json!({ "result": "queued", "queued": queued }))
}

/// `POST /api/hub/rescan`: forget what was found; the next `GET /api/hub/apps` looks at the machine again.
async fn rescan(State(core): State<Arc<Core<HubRuntime>>>, _body: Bytes) -> Json<Value> {
    core.rt().detector().invalidate();
    Json(json!({ "result": "ok" }))
}

fn routes(core: &Arc<Core<HubRuntime>>) -> Router<Arc<Core<HubRuntime>>> {
    let small = core.limits.small_body_bytes;
    Router::new()
        .route(&IDENTITY.route("apps"), get(apps))
        .route(&IDENTITY.route("monitor"), get(monitor))
        .route(&IDENTITY.route("monitor/cases"), get(monitor_cases))
        .route(&IDENTITY.route("updates"), get(updates))
        .route(&IDENTITY.route("ci"), get(ci))
        .route(&IDENTITY.route("auto-update"), get(auto_update))
        .route(
            &IDENTITY.route(MUTATION_ROUTES[0]),
            post(launch).layer(DefaultBodyLimit::max(small)),
        )
        .route(
            &IDENTITY.route(MUTATION_ROUTES[1]),
            post(choose_mode).layer(DefaultBodyLimit::max(small)),
        )
        .route(
            &IDENTITY.route(MUTATION_ROUTES[2]),
            post(rescan).layer(DefaultBodyLimit::max(small)),
        )
        .route(
            &IDENTITY.route(MUTATION_ROUTES[3]),
            post(stop).layer(DefaultBodyLimit::max(small)),
        )
        .route(
            &IDENTITY.route(MUTATION_ROUTES[4]),
            post(update).layer(DefaultBodyLimit::max(small)),
        )
        .route(
            &IDENTITY.route(MUTATION_ROUTES[5]),
            post(update_all).layer(DefaultBodyLimit::max(small)),
        )
        .route(
            &IDENTITY.route(MUTATION_ROUTES[6]),
            post(switch_autostart).layer(DefaultBodyLimit::max(small)),
        )
        .route(
            &IDENTITY.route(MUTATION_ROUTES[7]),
            post(ci_settings).layer(DefaultBodyLimit::max(small)),
        )
        .route(
            &IDENTITY.route(MUTATION_ROUTES[8]),
            post(update_self).layer(DefaultBodyLimit::max(small)),
        )
        .route(
            &IDENTITY.route(MUTATION_ROUTES[9]),
            post(monitor_run).layer(DefaultBodyLimit::max(small)),
        )
        .route(
            &IDENTITY.route(MUTATION_ROUTES[10]),
            post(check_self).layer(DefaultBodyLimit::max(small)),
        )
        .route(
            &IDENTITY.route(MUTATION_ROUTES[11]),
            post(auto_update_settings).layer(DefaultBodyLimit::max(small)),
        )
        .layer(axum::middleware::from_fn_with_state(
            Arc::clone(core),
            person_at_the_page,
        ))
}

/// Start the server.
///
/// # Errors
///
/// An I/O error of binding, or `InvalidInput` for an address that is not loopback.
pub async fn start(cfg: ServerConfig) -> std::io::Result<RunningServer> {
    let detector = cfg.detector;
    let launcher = cfg.launcher;
    let prefs = cfg.prefs;
    let monitor = cfg.monitor;
    let updater = cfg.updater;
    let ci = cfg.ci;
    let releases = cfg.releases;
    let for_build = (
        Arc::clone(&detector),
        Arc::clone(&launcher),
        Arc::clone(&prefs),
        Arc::clone(&monitor),
        Arc::clone(&updater),
        Arc::clone(&ci),
    );
    serve(
        ServeParts {
            addr: cfg.addr,
            limits: cfg.limits,
            clock: cfg.clock,
            pairing_ttl: cfg.pairing_ttl,
            control_secret: cfg.control_secret,
            instance: cfg.instance,
            app: IDENTITY.app,
            version: crate::VERSION,
            build_id: crate::BUILD,
            // `hello` needs no session; no route of the hub is coarse (rate limited on its own) yet. The page
            // may ask GitHub, and nobody else, for the update badge (public release data, no token); a debug
            // build told so asks the fake of a demo machine instead (`Releases::of`).
            guard_rules: match releases {
                Releases::Github => GuardRules::new(IDENTITY.route("hello"), Vec::<String>::new())
                    .with_connect_src(RELEASES_ORIGIN),
                Releases::Fake(port) => {
                    GuardRules::new(IDENTITY.route("hello"), Vec::<String>::new())
                        .with_loopback_connect_src(port)
                }
            },
            ui: cfg.ui,
            runtime: HubRuntime::new(detector, launcher, prefs, monitor, updater, ci)
                .with_releases(releases),
            // There is no vault to choose, so no runtime is ever made again.
            build: Arc::new(move |()| {
                HubRuntime::new(
                    Arc::clone(&for_build.0),
                    Arc::clone(&for_build.1),
                    Arc::clone(&for_build.2),
                    Arc::clone(&for_build.3),
                    Arc::clone(&for_build.4),
                    Arc::clone(&for_build.5),
                )
                .with_releases(releases)
            }),
            vaults: None,
        },
        routes,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::key_of;

    #[test]
    fn the_key_is_the_value_of_key_in_the_query_as_it_is() {
        assert_eq!(key_of(Some("key=a-0123456789ab")), "a-0123456789ab");
        assert_eq!(key_of(Some("x=1&key=b.nvim-ff")), "b.nvim-ff");
        assert_eq!(key_of(Some("key=a%2Fb")), "a%2Fb");
        assert_eq!(key_of(Some("keys=a")), "");
        assert_eq!(key_of(Some("")), "");
        assert_eq!(key_of(None), "");
    }
}
