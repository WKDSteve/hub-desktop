//! Updates without a click: what a person switched on, when the hub looks, and what it then does.
//!
//! There is one updater (`update.rs`). This module only decides *whether* it is asked, for which app, and
//! remembers what came of it; what is downloaded, how it is checked and how it is installed is the code behind
//! the button, reached through [`Host`]. Nothing here starts a program.
//!
//! - **The choice** is `auto-update.json` in the state folder of the family ([`state_dir`]:
//!   `$XDG_STATE_HOME/appkit-family`, else `<home>/.local/state/appkit-family`; never below AppData, so an app
//!   and the hub read the same file whoever started them). `all` is the box of the hub, `apps.<id>` the box of
//!   one app; everything is off until a person ticks it. A file that cannot be read or is not of this shape
//!   means **everything off**, with a sentence for the page, and it is never written over ([`change`] refuses).
//! - **When**: a round [`FIRST_ROUND`] after the hub started and then every [`ROUND`]. The choice is read at
//!   the start of each round.
//! - **Never in the middle of work** ([`decide`]): the native build of an app is only replaced while the app
//!   is known not to run. An app that runs waits ("until the app is closed"); the hub never stops or restarts
//!   one. Whether it runs is what the detection says ([`Run`]); an app the detection cannot look at counts as
//!   not running only if it tells the family so itself, through its file in `busy/` ([`Presence`]): a beat
//!   that is older than [`BUSY_FRESH`] is an app that is gone, no file at all is an app that never said
//!   anything, and that one is never touched without a click. No process id is compared (the system hands
//!   them out again): only the age of the beat counts. The hub's own page must have been left alone for
//!   [`QUIET`].
//! - **The same checks, and one more**: a build whose attestation could not be checked is installed by the
//!   button with a note; without a click it is not installed, the tile says so. A build that is not known to
//!   be newer than what is installed is not installed either. A setup with a window of its own waits for a
//!   person and is never started without one.
//! - **No loop**: when the sums, the install or an attestation that does not verify stop a version, it is remembered
//!   ([`State::failed`]) and not tried again without a click; a newer one is. The network, a time limit and a
//!   lock that is held are not a failed version: the next round tries again.
//! - **The machine**: where the hub installs no program (the workstation, an unclear machine) a round never
//!   asks for a native build; the clone of a web variant is still pulled.
//! - **The hub itself** is not updated by a round: its install is handed over and nobody watches whether the
//!   new program starts. It gets a hint ([`Verdict::Hint`] with [`HUB_BY_HAND`]).

use std::collections::BTreeMap;
use std::fs::{File, TryLockError};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::config::Env;
use crate::detect::Run;
use crate::update::Can;

/// The folder of the family below the state folder of the person.
pub const FAMILY_DIR: &str = "appkit-family";
/// The choices of a person.
pub const FILE: &str = "auto-update.json";
/// What the rounds of the hub remember. Only the hub writes it.
pub const STATE_FILE: &str = "auto-update-state.json";
/// Taken by whoever writes [`FILE`] or [`STATE_FILE`].
pub const LOCK_FILE: &str = "auto-update.lock";
/// The folder an app says in what it is doing: `busy/<id>.json`.
pub const BUSY_DIR: &str = "busy";

/// A choice or a memory is a few lines; a device or a huge file is not one.
const MAX_BYTES: u64 = 64 * 1024;

/// After the start of the hub, before the first round.
pub const FIRST_ROUND: Duration = Duration::from_secs(2 * 60);
/// Between two rounds.
pub const ROUND: Duration = Duration::from_secs(6 * 60 * 60);
/// How long the page of the hub must have been left alone.
pub const QUIET: Duration = Duration::from_secs(5 * 60);
/// A beat older than this is an app that no longer runs.
pub const BUSY_FRESH: Duration = Duration::from_secs(2 * 60);
/// How often an app renews its beat.
pub const BUSY_BEAT: Duration = Duration::from_secs(30);

/// Why the hub is not updated by a round.
pub const HUB_BY_HAND: &str = "hub_by_hand";

/// The state folder of the family: `$XDG_STATE_HOME/appkit-family`, else `<home>/.local/state/appkit-family`.
/// Only an absolute folder counts; none: nothing is automatic on this machine.
#[must_use]
pub fn state_dir(env: &Env) -> Option<PathBuf> {
    let absolute = |name: &str| env.path(name).filter(|p| p.is_absolute());
    absolute("XDG_STATE_HOME")
        .or_else(|| {
            absolute("USERPROFILE")
                .or_else(|| absolute("HOME"))
                .map(|home| home.join(".local").join("state"))
        })
        .map(|state| state.join(FAMILY_DIR))
}

/// What a person chose. Unknown keys are kept out of the way, not an error: a newer app may write more.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Settings {
    /// The box of the hub: every app.
    #[serde(default)]
    pub all: bool,
    /// The box of one app, by its id of the catalog.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub apps: BTreeMap<String, bool>,
    /// The note of the first start was shown.
    #[serde(default)]
    pub hint_shown: bool,
}

impl Settings {
    /// Whether `id` is updated without a click.
    #[must_use]
    pub fn on(&self, id: &str) -> bool {
        self.all || self.apps.get(id).copied().unwrap_or(false)
    }
}

/// What the rounds remember.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct State {
    /// The version of an app whose sums, attestation or install failed in a round: not tried again without a
    /// click.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub failed: BTreeMap<String, String>,
    /// The version a round installed, until a person has seen it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub updated: BTreeMap<String, String>,
}

/// A file of this module as it was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found<T> {
    /// What it says; a missing file says nothing (`T::default()`).
    Read(T),
    /// It is there and cannot be used: why, as a sentence without a path.
    Broken(&'static str),
}

impl<T: Default> Found<T> {
    /// What counts: a broken file counts as an empty one. For [`Settings`] that is "everything off".
    #[must_use]
    pub fn or_off(self) -> T {
        match self {
            Self::Read(value) => value,
            Self::Broken(_) => T::default(),
        }
    }
}

/// The sentence for a file that is too large, a folder, or not readable.
pub const UNREADABLE: &str = "The file cannot be read.";
/// The sentence for a file that is not JSON of the shape this hub writes.
pub const NOT_THIS_SHAPE: &str = "The file is not valid.";

fn find<T: Default + for<'de> Deserialize<'de>>(path: &Path) -> Found<T> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Found::Read(T::default()),
        Err(_) => return Found::Broken(UNREADABLE),
    };
    let mut text = String::new();
    match file.take(MAX_BYTES + 1).read_to_string(&mut text) {
        Ok(read) if read as u64 <= MAX_BYTES => {}
        _ => return Found::Broken(UNREADABLE),
    }
    // Only an object is of this shape: serde would fill a struct from a list too, and `[true]` is not a choice.
    let object = match serde_json::from_str::<serde_json::Value>(&text) {
        Ok(value) if value.is_object() => value,
        _ => return Found::Broken(NOT_THIS_SHAPE),
    };
    match serde_json::from_value(object) {
        Ok(value) => Found::Read(value),
        Err(_) => Found::Broken(NOT_THIS_SHAPE),
    }
}

/// The choices in `dir`.
#[must_use]
pub fn settings(dir: &Path) -> Found<Settings> {
    find(&dir.join(FILE))
}

/// The memory of the rounds in `dir`.
#[must_use]
pub fn state(dir: &Path) -> Found<State> {
    find(&dir.join(STATE_FILE))
}

/// Why a file was not written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotWritten {
    /// The file that is there cannot be used, and a person may want what is in it: it stays as it is.
    Broken(&'static str),
    /// Somebody else writes right now.
    Busy,
    /// The folder or the file, as text for the log (it names a path: never for the page).
    Failed(String),
}

fn write<T>(dir: &Path, name: &str, change: impl FnOnce(&mut T)) -> Result<T, NotWritten>
where
    T: Default + Serialize + for<'de> Deserialize<'de>,
{
    let failed = |e: &std::io::Error| NotWritten::Failed(format!("{}: {e}", dir.display()));
    std::fs::create_dir_all(dir).map_err(|e| failed(&e))?;
    let lock = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join(LOCK_FILE))
        .map_err(|e| failed(&e))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Err(NotWritten::Busy),
        Err(TryLockError::Error(e)) => return Err(failed(&e)),
    }
    let path = dir.join(name);
    let mut value = match find::<T>(&path) {
        Found::Read(value) => value,
        Found::Broken(why) => return Err(NotWritten::Broken(why)),
    };
    change(&mut value);
    let text = serde_json::to_string_pretty(&value)
        .map_err(|e| NotWritten::Failed(format!("{name}: {e}")))?;
    // Beside it, then over it: a reader never sees half a file.
    let beside = dir.join(format!("{name}.{}.tmp", std::process::id()));
    std::fs::write(&beside, text + "\n").map_err(|e| failed(&e))?;
    std::fs::rename(&beside, &path).map_err(|e| {
        let _ = std::fs::remove_file(&beside);
        failed(&e)
    })?;
    Ok(value)
}

/// Read the choices in `dir`, let `change` change them and write them, under the lock of the family.
///
/// # Errors
///
/// [`NotWritten`]; a file that cannot be used is never written over.
pub fn change(dir: &Path, change: impl FnOnce(&mut Settings)) -> Result<Settings, NotWritten> {
    write(dir, FILE, change)
}

/// As [`change`], for the memory of the rounds.
///
/// # Errors
///
/// [`NotWritten`].
pub fn remember(dir: &Path, change: impl FnOnce(&mut State)) -> Result<State, NotWritten> {
    write(dir, STATE_FILE, change)
}

/// What an app says it is doing: `busy/<id>.json`, written by the app when it starts, renewed every
/// [`BUSY_BEAT`] and removed when it ends.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Beat {
    /// When it was written last, in seconds since 1970.
    pub at: u64,
    /// `idle`, or what is open: `unsaved`, `recording`, `playback`, `testrun`.
    pub reason: String,
    /// The process that wrote it and when that started: for a person who reads the file. The hub compares
    /// neither (a process id is handed out again).
    #[serde(default)]
    pub pid: Option<u32>,
    #[serde(default)]
    pub started: Option<u64>,
}

/// What the file of an app in `busy/` says about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    /// It runs and has nothing open.
    Idle,
    /// It runs and something is open.
    Busy,
    /// It said something once and no longer does: it is gone.
    Gone,
    /// It never said anything (or what is there cannot be read): nothing is known.
    Unknown,
}

/// Only the ids of the catalog name a file: letters, digits and `-`.
fn plain_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// What the app `id` says in `dir`, at `now` (seconds since 1970).
#[must_use]
pub fn presence(dir: &Path, id: &str, now: u64) -> Presence {
    if !plain_id(id) {
        return Presence::Unknown;
    }
    let path = dir.join(BUSY_DIR).join(format!("{id}.json"));
    let Ok(file) = File::open(path) else {
        return Presence::Unknown;
    };
    let mut text = String::new();
    if file.take(MAX_BYTES).read_to_string(&mut text).is_err() {
        return Presence::Unknown;
    }
    // An object only, as for the choice: a list is not a beat.
    let beat = match serde_json::from_str::<serde_json::Value>(&text) {
        Ok(value) if value.is_object() => serde_json::from_value::<Beat>(value),
        _ => return Presence::Unknown,
    };
    let Ok(beat) = beat else {
        return Presence::Unknown;
    };
    // A beat from the future is a clock that was set back: it counts as fresh, the careful side.
    if now.saturating_sub(beat.at) > BUSY_FRESH.as_secs() {
        Presence::Gone
    } else if beat.reason == "idle" {
        Presence::Idle
    } else {
        Presence::Busy
    }
}

/// Whether there is something newer than what is installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Available {
    /// Yes: its version, as the release names it.
    Newer(String),
    /// What is installed is the newest.
    Current,
    /// It cannot be told (the installed build is not known, nobody answers): the code says why.
    Unknown(&'static str),
}

/// What a round knows about the native build of one app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    /// Whether the hub may install it here, as for the button (`Plan::native`); none: not installed.
    pub can: Option<Can>,
    /// A setup with a window of its own: it waits for a person.
    pub needs_person: bool,
    /// What the detection says; none: it cannot look at this app.
    pub run: Option<Run>,
    pub presence: Presence,
    pub available: Available,
}

/// What a round does about the native build of one app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Ask the updater for this version.
    Install(String),
    /// Later, by itself: `app_open` (until the app is closed), `hub_in_use`.
    Wait(&'static str),
    /// Not without a click; the tile says why: `not_told` (the app never said whether it runs), `needs_person`,
    /// `failed_before`, `not_known`, or the code of the plan (`workstation`, `role_unclear`, ...).
    Hint(&'static str),
    /// Nothing to do.
    Nothing,
}

/// What a round does about the native build of an app that is switched on. `failed` is the version that
/// failed before, `quiet` whether the page of the hub was left alone for [`QUIET`].
#[must_use]
pub fn decide(facts: &Facts, failed: Option<&str>, quiet: bool) -> Verdict {
    match facts.can {
        None => return Verdict::Nothing,
        Some(Err(code)) => return Verdict::Hint(code),
        Some(Ok(())) => {}
    }
    let version = match &facts.available {
        Available::Current => return Verdict::Nothing,
        Available::Unknown(_) => return Verdict::Hint("not_known"),
        Available::Newer(version) => version,
    };
    if facts.needs_person {
        return Verdict::Hint("needs_person");
    }
    if failed == Some(version.as_str()) {
        return Verdict::Hint("failed_before");
    }
    // Only an app that is known not to run is replaced.
    match (facts.run, facts.presence) {
        (Some(Run::Running | Run::PortBusy), _) | (_, Presence::Idle | Presence::Busy) => {
            return Verdict::Wait("app_open");
        }
        (Some(Run::Stopped), _) | (None, Presence::Gone) => {}
        (None, Presence::Unknown) => return Verdict::Hint("not_told"),
    }
    if !quiet {
        return Verdict::Wait("hub_in_use");
    }
    Verdict::Install(version.clone())
}

/// What the updater said about one part, as the page gets it: `ok`, `skipped` or `failed`, and the code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    pub outcome: &'static str,
    pub result: &'static str,
}

/// How a part that was asked for without a click ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    Done,
    /// This version is not tried again without a click.
    FailedForGood(&'static str),
    /// The next round tries again.
    NotNow(&'static str),
}

/// The codes that say something about the build itself: its sums, an attestation that does not verify, its
/// install. Everything else (the network, a time limit, a lock that is held, a click in between) says nothing
/// about the version; neither does `attestation_required`, which is an attestation that could not be asked
/// for (offline, not signed in): nothing was installed, and the next round asks again.
const FOR_GOOD: [&str; 4] = [
    "sums_mismatch",
    "checksum_failed",
    "attestation_failed",
    "install_failed",
];

/// What the outcome of a part means for the next round.
#[must_use]
pub fn ended(part: Part) -> Ended {
    match part.outcome {
        "ok" => Ended::Done,
        "failed" if FOR_GOOD.contains(&part.result) => Ended::FailedForGood(part.result),
        _ => Ended::NotNow(part.result),
    }
}

/// One app as a round sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub id: &'static str,
    /// The native build; none: not installed.
    pub native: Option<Facts>,
    /// Whether the clone of the web variant can be pulled, as for the button; none: there is none.
    pub web: Option<Can>,
}

/// The side of a round that looks and acts: the detection and the updater in the program, an answer in a test.
pub trait Host {
    /// Every listed app. Whether there is something newer is asked here, for the apps `wanted` says yes to
    /// only: a round asks nobody about an app that is switched off.
    fn candidates(&self, wanted: &dyn Fn(&str) -> bool) -> Vec<Candidate>;
    /// Whether the page of the hub was left alone for [`QUIET`] and no update is queued or running.
    fn quiet(&self) -> bool;
    /// The native build of `id`, through the queue of the button, with the attestation required. Returns when
    /// the job has ended.
    fn install(&self, id: &'static str) -> Part;
    /// The clone of the web variant of `id` (`git pull --ff-only`), through the same queue.
    fn pull(&self, id: &'static str) -> Part;
}

/// What a round did about one app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Line {
    pub id: &'static str,
    /// `native` or `web`.
    pub part: &'static str,
    /// `installed`, `updated`, `up_to_date`, `waits`, `hint`, `failed`, `later`.
    pub what: &'static str,
    /// The code behind `waits`, `hint`, `failed` and `later`.
    pub code: Option<&'static str>,
    /// The version, where one was installed or failed.
    pub version: Option<String>,
}

/// What a round came to, for the page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Report {
    /// Why nothing was looked at (the sentence of a broken file), or why what the round did could not be
    /// written down.
    pub off: Option<&'static str>,
    pub lines: Vec<Line>,
}

/// One round: read the choice, look, and ask the updater where everything says yes.
///
/// A broken choice or a broken memory ends the round before anybody is asked: without the choice nothing is
/// on, and without the memory a failed version would be tried again and again.
pub fn round(dir: &Path, host: &dyn Host) -> Report {
    let chosen = match settings(dir) {
        Found::Read(chosen) => chosen,
        Found::Broken(why) => {
            return Report {
                off: Some(why),
                lines: Vec::new(),
            }
        }
    };
    let memory = match state(dir) {
        Found::Read(memory) => memory,
        Found::Broken(why) => {
            return Report {
                off: Some(why),
                lines: Vec::new(),
            }
        }
    };
    let mut lines = Vec::new();
    let mut off = None;
    for app in host.candidates(&|id| chosen.on(id)) {
        if !chosen.on(app.id) {
            continue;
        }
        if let Some(facts) = &app.native {
            let failed = memory.failed.get(app.id).map(String::as_str);
            let (what, code, version) = match decide(facts, failed, host.quiet()) {
                Verdict::Nothing => ("up_to_date", None, None),
                Verdict::Wait(code) => ("waits", Some(code), None),
                Verdict::Hint(code) => ("hint", Some(code), None),
                Verdict::Install(version) => match ended(host.install(app.id)) {
                    Ended::Done => {
                        off = off.or(note(dir, app.id, &version, true));
                        ("installed", None, Some(version))
                    }
                    Ended::FailedForGood(code) => {
                        off = off.or(note(dir, app.id, &version, false));
                        ("failed", Some(code), Some(version))
                    }
                    Ended::NotNow(code) => ("later", Some(code), None),
                },
            };
            lines.push(Line {
                id: app.id,
                part: "native",
                what,
                code,
                version,
            });
        }
        match app.web {
            None => {}
            Some(Err(code)) => lines.push(Line {
                id: app.id,
                part: "web",
                what: "hint",
                code: Some(code),
                version: None,
            }),
            Some(Ok(())) => {
                let part = host.pull(app.id);
                let (what, code) = match (part.outcome, part.result) {
                    ("ok", "updated") => ("updated", None),
                    ("ok", _) => ("up_to_date", None),
                    (_, code) => ("later", Some(code)),
                };
                lines.push(Line {
                    id: app.id,
                    part: "web",
                    what,
                    code,
                    version: None,
                });
            }
        }
    }
    Report { off, lines }
}

/// Write one outcome into the memory of the rounds, at once (an install takes minutes, and what a page or a
/// later round wrote meanwhile stays). A memory that cannot be written is a sentence for the report: the next
/// round would not know what failed.
fn note(dir: &Path, id: &str, version: &str, done: bool) -> Option<&'static str> {
    for _ in 0..NOTE_TRIES {
        let written = remember(dir, |state| {
            if done {
                state.failed.remove(id);
                state.updated.insert(id.to_owned(), version.to_owned());
            } else {
                state.failed.insert(id.to_owned(), version.to_owned());
            }
        });
        match written {
            Ok(_) => return None,
            // somebody else writes: that takes milliseconds
            Err(NotWritten::Busy) => std::thread::sleep(NOTE_PAUSE),
            Err(NotWritten::Broken(why)) => return Some(why),
            Err(NotWritten::Failed(_)) => return Some(UNREADABLE),
        }
    }
    Some(UNREADABLE)
}

const NOTE_TRIES: u32 = 20;
const NOTE_PAUSE: Duration = Duration::from_millis(50);

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use appkit_scratch::Scratch;

    use super::*;

    fn facts() -> Facts {
        Facts {
            can: Some(Ok(())),
            needs_person: false,
            run: Some(Run::Stopped),
            presence: Presence::Unknown,
            available: Available::Newer("abc1234".into()),
        }
    }

    fn install() -> Verdict {
        Verdict::Install("abc1234".into())
    }

    #[test]
    fn the_state_folder_is_below_the_state_home_and_never_a_relative_one() {
        let of = |pairs: &[(&str, &str)]| state_dir(&Env::from_pairs(pairs.iter().copied()));
        let abs = if cfg!(windows) { "C:\\u" } else { "/u" };
        assert_eq!(
            of(&[("XDG_STATE_HOME", abs), ("USERPROFILE", "C:\\other")]),
            Some(Path::new(abs).join(FAMILY_DIR))
        );
        assert_eq!(
            of(&[("USERPROFILE", abs)]),
            Some(Path::new(abs).join(".local").join("state").join(FAMILY_DIR))
        );
        assert_eq!(
            of(&[("XDG_STATE_HOME", "state"), ("HOME", abs)]),
            Some(Path::new(abs).join(".local").join("state").join(FAMILY_DIR)),
            "a relative state home is not one"
        );
        assert_eq!(of(&[("XDG_STATE_HOME", "state")]), None);
        assert_eq!(of(&[]), None);
    }

    #[test]
    fn everything_is_off_until_a_box_is_ticked() {
        let dir = Scratch::new("auto-update-default");
        let found = settings(dir.path());
        assert_eq!(found, Found::Read(Settings::default()));
        let chosen = found.or_off();
        assert!(!chosen.on("tasks") && !chosen.all && !chosen.hint_shown);

        change(dir.path(), |s| {
            s.apps.insert("tasks".into(), true);
        })
        .unwrap();
        let chosen = settings(dir.path()).or_off();
        assert!(chosen.on("tasks"));
        assert!(
            !chosen.on("rules"),
            "the box of one app is not the box of another"
        );

        change(dir.path(), |s| s.all = true).unwrap();
        let chosen = settings(dir.path()).or_off();
        assert!(chosen.on("rules") && chosen.on("tasks"));
        assert_eq!(
            chosen.apps.get("tasks"),
            Some(&true),
            "a change keeps what was there"
        );
    }

    #[test]
    fn a_broken_choice_is_everything_off_and_is_never_written_over() {
        let dir = Scratch::new("auto-update-broken");
        let path = dir.path().join(FILE);
        for (text, why) in [
            ("{ \"all\": true,", NOT_THIS_SHAPE),
            ("{ \"all\": \"yes\" }", NOT_THIS_SHAPE),
            ("[true]", NOT_THIS_SHAPE),
            ("", NOT_THIS_SHAPE),
        ] {
            std::fs::write(&path, text).unwrap();
            let found = settings(dir.path());
            assert_eq!(found, Found::Broken(why), "{text}");
            assert!(!found.or_off().on("tasks"), "{text}");
            assert_eq!(
                change(dir.path(), |s| s.all = true),
                Err(NotWritten::Broken(why))
            );
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                text,
                "the file stays as it was"
            );
        }
        // too large to be a choice
        std::fs::write(
            &path,
            format!("{{\"all\":true,\"x\":\"{}\"}}", "a".repeat(70_000)),
        )
        .unwrap();
        assert_eq!(settings(dir.path()), Found::Broken(UNREADABLE));
        // a key of a newer app is no reason
        std::fs::write(&path, "{ \"all\": true, \"later\": 1 }").unwrap();
        assert!(settings(dir.path()).or_off().all);
    }

    #[test]
    fn an_app_is_only_replaced_while_it_is_known_not_to_run() {
        assert_eq!(decide(&facts(), None, true), install());
        for run in [Run::Running, Run::PortBusy] {
            let f = Facts {
                run: Some(run),
                ..facts()
            };
            assert_eq!(decide(&f, None, true), Verdict::Wait("app_open"), "{run:?}");
        }
        // the detection says stopped, the app itself says it is there: it is there
        for presence in [Presence::Idle, Presence::Busy] {
            let f = Facts {
                presence,
                ..facts()
            };
            assert_eq!(
                decide(&f, None, true),
                Verdict::Wait("app_open"),
                "{presence:?}"
            );
        }
        // an app the detection cannot look at
        let blind = |presence| Facts {
            run: None,
            presence,
            ..facts()
        };
        assert_eq!(decide(&blind(Presence::Gone), None, true), install());
        assert_eq!(
            decide(&blind(Presence::Idle), None, true),
            Verdict::Wait("app_open")
        );
        assert_eq!(
            decide(&blind(Presence::Busy), None, true),
            Verdict::Wait("app_open")
        );
        assert_eq!(
            decide(&blind(Presence::Unknown), None, true),
            Verdict::Hint("not_told"),
            "an app that never said anything is never touched without a click"
        );
    }

    #[test]
    fn nothing_is_installed_while_the_hub_is_in_use() {
        assert_eq!(decide(&facts(), None, false), Verdict::Wait("hub_in_use"));
    }

    #[test]
    fn what_cannot_be_checked_or_needs_a_person_is_a_hint() {
        let f = Facts {
            available: Available::Unknown("no_answer"),
            ..facts()
        };
        assert_eq!(decide(&f, None, true), Verdict::Hint("not_known"));
        let f = Facts {
            available: Available::Current,
            ..facts()
        };
        assert_eq!(decide(&f, None, true), Verdict::Nothing);
        let f = Facts {
            needs_person: true,
            ..facts()
        };
        assert_eq!(decide(&f, None, true), Verdict::Hint("needs_person"));
    }

    #[test]
    fn the_workstation_and_an_unclear_machine_never_get_a_program() {
        for code in ["workstation", "role_unclear", "windows_only", "no_gh"] {
            let f = Facts {
                can: Some(Err(code)),
                ..facts()
            };
            assert_eq!(decide(&f, None, true), Verdict::Hint(code));
        }
        let f = Facts {
            can: None,
            ..facts()
        };
        assert_eq!(decide(&f, None, true), Verdict::Nothing);
    }

    #[test]
    fn a_version_that_failed_is_not_tried_again_and_a_newer_one_is() {
        assert_eq!(
            decide(&facts(), Some("abc1234"), true),
            Verdict::Hint("failed_before")
        );
        assert_eq!(decide(&facts(), Some("0ld0ld0"), true), install());
    }

    #[test]
    fn only_the_build_itself_fails_for_good() {
        let part = |outcome, result| ended(Part { outcome, result });
        for code in [
            "sums_mismatch",
            "checksum_failed",
            "attestation_failed",
            "install_failed",
        ] {
            assert_eq!(part("failed", code), Ended::FailedForGood(code));
        }
        for code in [
            "attestation_required",
            "download_failed",
            "no_answer",
            "update_elsewhere",
            "busy",
            "setup_timeout",
            "no_release",
            "no_work_folder",
            "close_first",
        ] {
            assert_eq!(part("failed", code), Ended::NotNow(code), "{code}");
        }
        assert_eq!(
            part("skipped", "update_elsewhere"),
            Ended::NotNow("update_elsewhere")
        );
        assert_eq!(part("ok", "installed"), Ended::Done);
    }

    fn beat(dir: &Path, id: &str, text: &str) {
        std::fs::create_dir_all(dir.join(BUSY_DIR)).unwrap();
        std::fs::write(dir.join(BUSY_DIR).join(format!("{id}.json")), text).unwrap();
    }

    #[test]
    fn an_app_says_itself_whether_it_is_there_and_only_the_age_of_its_beat_counts() {
        let dir = Scratch::new("auto-update-busy");
        let now = 1_000_000;
        assert_eq!(presence(dir.path(), "takt", now), Presence::Unknown);

        beat(
            dir.path(),
            "takt",
            &format!("{{\"at\":{},\"reason\":\"idle\",\"pid\":4}}", now - 10),
        );
        assert_eq!(presence(dir.path(), "takt", now), Presence::Idle);
        for reason in [
            "unsaved",
            "recording",
            "playback",
            "testrun",
            "something new",
        ] {
            beat(
                dir.path(),
                "takt",
                &format!("{{\"at\":{},\"reason\":\"{reason}\"}}", now - 10),
            );
            assert_eq!(
                presence(dir.path(), "takt", now),
                Presence::Busy,
                "{reason}"
            );
        }
        // exactly at the limit it still counts, a second later it is gone: whatever its pid says
        let limit = now - BUSY_FRESH.as_secs();
        beat(
            dir.path(),
            "takt",
            &format!("{{\"at\":{limit},\"reason\":\"unsaved\"}}"),
        );
        assert_eq!(presence(dir.path(), "takt", now), Presence::Busy);
        let me = std::process::id();
        beat(
            dir.path(),
            "takt",
            &format!(
                "{{\"at\":{},\"reason\":\"unsaved\",\"pid\":{me}}}",
                limit - 1
            ),
        );
        assert_eq!(presence(dir.path(), "takt", now), Presence::Gone);
        // a clock that was set back
        beat(
            dir.path(),
            "takt",
            &format!("{{\"at\":{},\"reason\":\"idle\"}}", now + 500),
        );
        assert_eq!(presence(dir.path(), "takt", now), Presence::Idle);
        // not a beat
        beat(dir.path(), "takt", "{ \"reason\": \"idle\" }");
        assert_eq!(presence(dir.path(), "takt", now), Presence::Unknown);
        beat(dir.path(), "takt", &format!("[{now}, \"idle\"]"));
        assert_eq!(presence(dir.path(), "takt", now), Presence::Unknown);
        // an id is never a path
        beat(
            dir.path(),
            "takt",
            &format!("{{\"at\":{now},\"reason\":\"idle\"}}"),
        );
        assert_eq!(presence(dir.path(), "../busy/takt", now), Presence::Unknown);
        assert_eq!(presence(dir.path(), "", now), Presence::Unknown);
    }

    /// A host that answers from a list and writes down what it was asked.
    struct Fake {
        apps: Vec<Candidate>,
        quiet: bool,
        install: Part,
        pull: Part,
        asked: RefCell<Vec<String>>,
        /// Called in the middle of an install (which takes minutes in the program).
        meanwhile: Option<Box<dyn Fn()>>,
    }

    impl Fake {
        fn new(apps: Vec<Candidate>) -> Self {
            Self {
                apps,
                quiet: true,
                install: Part {
                    outcome: "ok",
                    result: "installed",
                },
                pull: Part {
                    outcome: "ok",
                    result: "up_to_date",
                },
                asked: RefCell::new(Vec::new()),
                meanwhile: None,
            }
        }

        fn asked(&self) -> Vec<String> {
            self.asked.borrow().clone()
        }
    }

    impl Host for Fake {
        fn candidates(&self, wanted: &dyn Fn(&str) -> bool) -> Vec<Candidate> {
            for app in &self.apps {
                if wanted(app.id) {
                    self.asked.borrow_mut().push(format!("look {}", app.id));
                }
            }
            self.apps.clone()
        }

        fn quiet(&self) -> bool {
            self.quiet
        }

        fn install(&self, id: &'static str) -> Part {
            self.asked.borrow_mut().push(format!("install {id}"));
            if let Some(meanwhile) = &self.meanwhile {
                meanwhile();
            }
            self.install
        }

        fn pull(&self, id: &'static str) -> Part {
            self.asked.borrow_mut().push(format!("pull {id}"));
            self.pull
        }
    }

    fn native(id: &'static str) -> Candidate {
        Candidate {
            id,
            native: Some(facts()),
            web: None,
        }
    }

    fn whats(
        report: &Report,
    ) -> Vec<(
        &'static str,
        &'static str,
        &'static str,
        Option<&'static str>,
    )> {
        report
            .lines
            .iter()
            .map(|l| (l.id, l.part, l.what, l.code))
            .collect()
    }

    #[test]
    fn a_round_asks_for_nothing_that_is_switched_off() {
        let dir = Scratch::new("auto-update-round-off");
        let host = Fake::new(vec![native("tasks"), native("rules")]);
        let report = round(dir.path(), &host);
        assert_eq!(report, Report::default());
        assert_eq!(
            host.asked(),
            Vec::<String>::new(),
            "nobody is even asked what is newer"
        );

        change(dir.path(), |s| {
            s.apps.insert("rules".into(), true);
        })
        .unwrap();
        let report = round(dir.path(), &host);
        assert_eq!(whats(&report), [("rules", "native", "installed", None)]);
        assert_eq!(host.asked(), ["look rules", "install rules"]);
        assert_eq!(
            state(dir.path())
                .or_off()
                .updated
                .get("rules")
                .map(String::as_str),
            Some("abc1234")
        );
    }

    #[test]
    fn a_broken_choice_or_memory_ends_the_round_before_anybody_is_asked() {
        for name in [FILE, STATE_FILE] {
            let dir = Scratch::new("auto-update-round-broken");
            change(dir.path(), |s| s.all = true).unwrap();
            std::fs::write(dir.path().join(name), "{ \"all\": tr").unwrap();
            let host = Fake::new(vec![native("tasks")]);
            let report = round(dir.path(), &host);
            assert_eq!(report.off, Some(NOT_THIS_SHAPE), "{name}");
            assert!(report.lines.is_empty());
            assert_eq!(host.asked(), Vec::<String>::new(), "{name}");
            assert_eq!(
                std::fs::read_to_string(dir.path().join(name)).unwrap(),
                "{ \"all\": tr",
                "{name} stays as it was"
            );
        }
    }

    #[test]
    fn a_failed_version_is_tried_once_and_the_network_is_tried_again() {
        let dir = Scratch::new("auto-update-round-failed");
        change(dir.path(), |s| s.all = true).unwrap();

        // the network: every round tries
        let mut host = Fake::new(vec![native("tasks")]);
        host.install = Part {
            outcome: "failed",
            result: "download_failed",
        };
        for _ in 0..2 {
            let report = round(dir.path(), &host);
            assert_eq!(
                whats(&report),
                [("tasks", "native", "later", Some("download_failed"))]
            );
        }
        assert_eq!(
            host.asked()
                .iter()
                .filter(|a| *a == "install tasks")
                .count(),
            2
        );
        assert!(state(dir.path()).or_off().failed.is_empty());

        // the install: once
        let mut host = Fake::new(vec![native("tasks")]);
        host.install = Part {
            outcome: "failed",
            result: "install_failed",
        };
        let report = round(dir.path(), &host);
        assert_eq!(
            whats(&report),
            [("tasks", "native", "failed", Some("install_failed"))]
        );
        assert_eq!(report.lines[0].version.as_deref(), Some("abc1234"));
        for _ in 0..3 {
            let report = round(dir.path(), &host);
            assert_eq!(
                whats(&report),
                [("tasks", "native", "hint", Some("failed_before"))]
            );
        }
        assert_eq!(
            host.asked()
                .iter()
                .filter(|a| *a == "install tasks")
                .count(),
            1
        );

        // a newer version is a new try, and its success forgets the failure
        let mut newer = facts();
        newer.available = Available::Newer("def5678".into());
        let host = Fake::new(vec![Candidate {
            id: "tasks",
            native: Some(newer),
            web: None,
        }]);
        let report = round(dir.path(), &host);
        assert_eq!(whats(&report), [("tasks", "native", "installed", None)]);
        let memory = state(dir.path()).or_off();
        assert!(memory.failed.is_empty());
        assert_eq!(
            memory.updated.get("tasks").map(String::as_str),
            Some("def5678")
        );
    }

    #[test]
    fn what_is_written_during_an_install_stays() {
        let dir = Scratch::new("auto-update-round-meanwhile");
        change(dir.path(), |s| s.all = true).unwrap();
        remember(dir.path(), |s| {
            s.failed.insert("tasks".into(), "0ld0ld0".into());
        })
        .unwrap();
        let mut host = Fake::new(vec![native("tasks")]);
        let path = dir.path().to_path_buf();
        host.meanwhile = Some(Box::new(move || {
            remember(&path, |s| {
                s.updated.insert("rules".into(), "seen123".into());
            })
            .unwrap();
        }));
        let report = round(dir.path(), &host);
        assert_eq!(report.off, None);
        let memory = state(dir.path()).or_off();
        assert_eq!(
            memory.updated.get("rules").map(String::as_str),
            Some("seen123")
        );
        assert_eq!(
            memory.updated.get("tasks").map(String::as_str),
            Some("abc1234")
        );
        assert!(
            memory.failed.is_empty(),
            "a success forgets the failure of the version before"
        );
    }

    #[test]
    fn a_round_never_installs_into_an_open_app_or_a_hub_in_use() {
        let dir = Scratch::new("auto-update-round-open");
        change(dir.path(), |s| s.all = true).unwrap();
        let mut open = facts();
        open.run = Some(Run::Running);
        let host = Fake::new(vec![Candidate {
            id: "tasks",
            native: Some(open),
            web: None,
        }]);
        assert_eq!(
            whats(&round(dir.path(), &host)),
            [("tasks", "native", "waits", Some("app_open"))]
        );
        assert_eq!(host.asked(), ["look tasks"]);

        let mut host = Fake::new(vec![native("tasks")]);
        host.quiet = false;
        assert_eq!(
            whats(&round(dir.path(), &host)),
            [("tasks", "native", "waits", Some("hub_in_use"))]
        );
        assert_eq!(host.asked(), ["look tasks"]);
    }

    #[test]
    fn where_no_program_is_installed_the_clone_is_still_pulled() {
        let dir = Scratch::new("auto-update-round-workstation");
        change(dir.path(), |s| s.all = true).unwrap();
        let mut blocked = facts();
        blocked.can = Some(Err("workstation"));
        let mut host = Fake::new(vec![
            Candidate {
                id: "tasks",
                native: Some(blocked),
                web: Some(Ok(())),
            },
            Candidate {
                id: "rules",
                native: None,
                web: Some(Err("dirty")),
            },
        ]);
        host.pull = Part {
            outcome: "ok",
            result: "updated",
        };
        let report = round(dir.path(), &host);
        assert_eq!(
            whats(&report),
            [
                ("tasks", "native", "hint", Some("workstation")),
                ("tasks", "web", "updated", None),
                ("rules", "web", "hint", Some("dirty")),
            ]
        );
        assert_eq!(host.asked(), ["look tasks", "look rules", "pull tasks"]);
    }
}
