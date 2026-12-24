//! Updates without a click, in the program: the side of a round that looks and acts ([`SystemHost`], the
//! detection and the updater behind [`crate::auto_update::Host`]), the loop that runs the rounds ([`watch`]) and
//! what the page reads and writes ([`Desk`]). The rules are in `auto_update.rs`; nothing here decides whether an
//! app is replaced.
//!
//! - A round runs on a thread of the blocking pool: it waits for programs, for the second look at an old beat
//!   ([`crate::auto_update::SECOND_LOOK`]) and for the jobs of the updater. The hub answers its page meanwhile.
//! - The updater asks before it replaces a program ([`crate::update::Asked::question`]) and waits for the answer
//!   in no step of its own, so the 35 s of a second look run into no time limit.
//! - Whether a build is newer: the installed program says its commit to `--version` (a program of the kit), the
//!   rolling release names its commit in its title, and GitHub says whether the one is ahead of the other. Anything
//!   else is "not known", and nothing is installed. What GitHub said is kept for a round's time
//!   ([`crate::auto_update::ROUND`]): an early round ([`RETRY`]) asks the machine again, not GitHub.
//! - Never in a hub of a test: `app.rs` starts the loop only where the CI watcher may run.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::auto_update::{
    self, presence, presence_settled, Available, Candidate, Clock, Facts, Found, Host, NotWritten,
    Part, Presence, Report, QUIET, ROUND,
};
use crate::catalog::{Entry, Setup};
use crate::detect::{AppState, Detector};
use crate::machine::Role;
use crate::update::{is_commit, Asked, Can, Only, PartView, Plan, Stand, Step, Updater};

/// When a round is run again early: something waited (an app was open, the page of the hub in use), or a choice
/// changed.
pub const RETRY: Duration = Duration::from_secs(10 * 60);
/// How often the loop looks whether a round is due.
pub const TICK: Duration = Duration::from_secs(60);

/// The sentence for a machine without a state folder.
pub const NO_FOLDER: &str = "This machine has no folder for the choice.";
/// The sentence for a choice that could not be written.
pub const NOT_SAVED: &str = "The choice could not be written.";

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// What a person can change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// The box of the hub: every app.
    All(bool),
    /// The box of one app.
    App(&'static str, bool),
    /// The note of the first start was shown.
    HintShown,
    /// What the rounds installed was seen.
    Seen,
}

/// Why a choice was not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// The file that is there cannot be used; it stays as it is. The sentence says why.
    Broken(&'static str),
    /// No folder, or the file could not be written.
    Failed(&'static str),
}

/// What the page reads and writes about updates without a click, and what the loop keeps for it.
pub struct Desk {
    /// The state folder of the family; none: nothing is automatic on this machine.
    dir: Option<PathBuf>,
    last: Mutex<Option<Report>>,
    /// When a person last did something on the page of the hub, in seconds since 1970 (0: not since the start).
    touched: AtomicU64,
    /// A choice changed: a round is due.
    asked: AtomicBool,
}

impl Desk {
    #[must_use]
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self {
            dir,
            last: Mutex::new(None),
            touched: AtomicU64::new(0),
            asked: AtomicBool::new(false),
        }
    }

    #[must_use]
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// A person did something on the page (a request that changes something).
    pub fn touch(&self) {
        self.touched.store(unix_now(), Ordering::Relaxed);
    }

    /// Whether the page was left alone for [`QUIET`] at `now`. A clock that was set back is "in use".
    #[must_use]
    pub fn left_alone(&self, now: u64) -> bool {
        let touched = self.touched.load(Ordering::Relaxed);
        touched == 0
            || now
                .checked_sub(touched)
                .is_some_and(|d| d >= QUIET.as_secs())
    }

    fn keep(&self, report: Report) {
        if let Ok(mut last) = self.last.lock() {
            *last = Some(report);
        }
    }

    /// Whether a choice changed since the last call.
    fn take_asked(&self) -> bool {
        self.asked.swap(false, Ordering::Relaxed)
    }

    /// Whether any box is ticked; a choice that cannot be read is "none" (the round says why).
    fn anything_on(&self) -> bool {
        let Some(dir) = &self.dir else {
            return false;
        };
        match auto_update::settings(dir) {
            Found::Read(chosen) => chosen.all || chosen.apps.values().any(|on| *on),
            // the round reads it again and reports the sentence
            Found::Broken(_) => true,
        }
    }

    /// Write one choice. Reads and writes files: call it on a thread that may block.
    ///
    /// # Errors
    ///
    /// [`Refused`]: nothing was written.
    pub fn choose(&self, choice: Choice) -> Result<(), Refused> {
        let Some(dir) = &self.dir else {
            return Err(Refused::Failed(NO_FOLDER));
        };
        for _ in 0..TRIES {
            let written = match choice {
                Choice::All(on) => auto_update::change(dir, |s| s.all = on).map(|_| ()),
                Choice::App(id, on) => auto_update::change(dir, |s| {
                    s.apps.insert(id.to_owned(), on);
                })
                .map(|_| ()),
                Choice::HintShown => auto_update::change(dir, |s| s.hint_shown = true).map(|_| ()),
                Choice::Seen => auto_update::remember(dir, |s| s.updated.clear()).map(|_| ()),
            };
            match written {
                Ok(()) => {
                    if matches!(choice, Choice::All(_) | Choice::App(..)) {
                        self.asked.store(true, Ordering::Relaxed);
                    }
                    return Ok(());
                }
                // somebody else writes: that takes milliseconds
                Err(NotWritten::Busy) => std::thread::sleep(PAUSE),
                Err(NotWritten::Broken(why)) => return Err(Refused::Broken(why)),
                Err(NotWritten::Failed(why)) => {
                    // it names a path: for the console, never for the page
                    eprintln!("auto update: {why}");
                    return Err(Refused::Failed(NOT_SAVED));
                }
            }
        }
        Err(Refused::Failed(NOT_SAVED))
    }

    /// What the page shows: the choice, why it cannot be used (`off`), why no program is installed here
    /// (`no_programs`), what the last round came to (`lines`; `round` is `waiting` before the first one) and what
    /// the rounds installed since a person last looked (`updated`). Reads files: call it on a thread that may
    /// block.
    #[must_use]
    pub fn view(&self, role: Role) -> Value {
        let no_programs = match role {
            Role::Private => None,
            Role::Workstation => Some("workstation"),
            Role::Unclear => Some("role_unclear"),
        };
        let last = self.last.lock().ok().and_then(|last| last.clone());
        let round = if last.is_some() { "ran" } else { "waiting" };
        let last = last.unwrap_or_default();
        let (chosen, memory, off) = match &self.dir {
            None => (None, None, Some(NO_FOLDER)),
            Some(dir) => match (auto_update::settings(dir), auto_update::state(dir)) {
                // Only what a round could not write down is still true now: a file it could not read is read
                // again here.
                (Found::Read(chosen), Found::Read(memory)) => {
                    let unwritten = last.off.filter(|_| !last.lines.is_empty());
                    (Some(chosen), Some(memory), unwritten)
                }
                (Found::Broken(why), _) | (_, Found::Broken(why)) => (None, None, Some(why)),
            },
        };
        let chosen = chosen.unwrap_or_default();
        let memory = memory.unwrap_or_default();
        json!({
            "all": chosen.all,
            "apps": chosen.apps,
            "hint_shown": chosen.hint_shown,
            "off": off,
            "no_programs": no_programs,
            "round": round,
            "lines": last.lines,
            "updated": memory.updated,
        })
    }
}

const TRIES: u32 = 20;
const PAUSE: Duration = Duration::from_millis(50);

/// The clock of the machine; waiting blocks the thread (a round runs on one that may).
struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> u64 {
        unix_now()
    }

    fn wait(&self, time: Duration) {
        std::thread::sleep(time);
    }
}

/// The commit a program of the kit says it was built from: `tasks-hub 0.3.0 (build abc1234)`. A release or a
/// build of a changed clone names none that can be compared.
#[must_use]
pub fn build_of(version_line: &str) -> Option<&str> {
    let (_, rest) = version_line.trim().rsplit_once("(build ")?;
    let build = rest.strip_suffix(')')?;
    is_commit(build).then_some(build)
}

/// What GitHub said about one installed build, and when.
struct Known {
    own: String,
    available: Available,
    at: SystemTime,
}

/// The detection and the updater of this hub as a round sees them.
pub struct SystemHost {
    updater: Arc<Updater>,
    detector: Arc<Detector>,
    desk: Arc<Desk>,
    runtime: tokio::runtime::Handle,
    clock: Box<dyn Clock + Send + Sync>,
    known: Mutex<BTreeMap<&'static str, Known>>,
    /// The app whose job this round waits for.
    current: Mutex<Option<&'static str>>,
}

impl SystemHost {
    /// `runtime`: where the detection and the updater run; the host itself is called from a thread that may
    /// block, never from a task of that runtime.
    #[must_use]
    pub fn new(
        updater: Arc<Updater>,
        detector: Arc<Detector>,
        desk: Arc<Desk>,
        runtime: tokio::runtime::Handle,
    ) -> Self {
        Self {
            updater,
            detector,
            desk,
            runtime,
            clock: Box::new(SystemClock),
            known: Mutex::new(BTreeMap::new()),
            current: Mutex::new(None),
        }
    }

    /// With another clock (a test does not wait 35 s for a second look).
    #[must_use]
    pub fn with_clock(mut self, clock: Box<dyn Clock + Send + Sync>) -> Self {
        self.clock = clock;
        self
    }

    /// What the app says about itself in the folder of the family; an app the detection can look at is asked
    /// once, any other twice when its beat is old.
    fn presence_of(&self, state: &AppState) -> Presence {
        let Some(dir) = self.desk.dir() else {
            return Presence::Unknown;
        };
        if state.run.is_some() {
            presence(dir, state.entry.id, self.clock.now())
        } else {
            presence_settled(dir, state.entry.id, self.clock.as_ref())
        }
    }

    /// Whether the rolling build is newer than the installed program.
    fn available(&self, state: &AppState) -> Available {
        let entry = state.entry;
        let Some(program) = state.native.as_deref() else {
            return Available::Unknown("not_known");
        };
        let dir = program.parent().unwrap_or(program);
        let said = self.runtime.block_on(self.updater.ask(Step::new(
            program,
            &["--version".as_ref()],
            dir,
        )));
        let line = said
            .filter(crate::update::Ran::ok)
            .and_then(|ran| ran.lines.last().cloned())
            .unwrap_or_default();
        let Some(own) = build_of(&line) else {
            return Available::Unknown("not_known");
        };
        if let Ok(known) = self.known.lock()
            && let Some(known) = known.get(entry.id)
            && known.own == own
            && known.at.elapsed().is_ok_and(|age| age < ROUND)
        {
            return known.available.clone();
        }
        let repo = format!("{}/{}", entry.repo.owner, entry.repo.name);
        let stand = self
            .runtime
            .block_on(self.updater.stand_of(&repo, own, dir));
        let available = match stand {
            Ok(Stand::Newer(newest)) => Available::Newer(newest),
            Ok(Stand::Current(_)) => Available::Current,
            Ok(Stand::Unknown(_)) => Available::Unknown("not_known"),
            // not kept: the next round asks again
            Err(_) => return Available::Unknown("no_answer"),
        };
        if let Ok(mut known) = self.known.lock() {
            known.insert(
                entry.id,
                Known {
                    own: own.to_owned(),
                    available: available.clone(),
                    at: SystemTime::now(),
                },
            );
        }
        available
    }

    /// The native build of an app as a round sees it. `ask`: whether anybody is asked about it (the app, its
    /// program, GitHub); an app that is switched off is only listed.
    fn facts(&self, state: &AppState, can: Can, ask: bool) -> Facts {
        let needs_person = state.entry.install.setup != Some(Setup::Program);
        let available = if ask && can.is_ok() && !needs_person {
            self.available(state)
        } else {
            Available::Unknown("not_known")
        };
        // Only an app with a newer build is asked what it is doing: the second look at an old beat takes its time.
        let presence = if matches!(available, Available::Newer(_)) {
            self.presence_of(state)
        } else {
            Presence::Unknown
        };
        Facts {
            can: Some(can),
            needs_person,
            run: state.run,
            presence,
            available,
        }
    }

    /// Wait for a job of the updater, answering its question with `go`.
    fn wait_for(&self, mut asked: Asked, part: &str, go: &dyn Fn() -> bool) -> Part {
        enum Next {
            Question(crate::update::Question),
            Done(Option<Vec<PartView>>),
        }
        loop {
            let next = self.runtime.block_on(async {
                tokio::select! {
                    Some(question) = asked.question.recv() => Next::Question(question),
                    done = &mut asked.done => Next::Done(done.ok()),
                }
            });
            match next {
                // the job waits; a look may take its time (this thread may block)
                Next::Question(question) => {
                    let _ = question.send(go());
                }
                Next::Done(parts) => {
                    return parts
                        .unwrap_or_default()
                        .into_iter()
                        .find(|p| p.part == part)
                        .map_or(LOST, |p| Part {
                            outcome: p.outcome,
                            result: p.result,
                        });
                }
            }
        }
    }

    fn entry(&self, id: &str) -> Option<&'static Entry> {
        crate::catalog::find(id).filter(|e| !self.detector.hides(e.id))
    }
}

/// An update of the app is queued or running already (a click came first).
const TAKEN: Part = Part {
    outcome: "skipped",
    result: "busy",
};
/// The job ended without saying what came of the part.
const LOST: Part = Part {
    outcome: "skipped",
    result: "not_ready",
};

impl Host for SystemHost {
    fn candidates(&self, wanted: &dyn Fn(&str) -> bool) -> Vec<Candidate> {
        self.detector.invalidate();
        let apps = self.runtime.block_on(self.detector.apps());
        apps.iter()
            .map(|state| {
                let plan = Plan::of(state, self.updater.config());
                let ask = wanted(state.entry.id);
                Candidate {
                    id: state.entry.id,
                    native: plan.native.map(|can| self.facts(state, can, ask)),
                    web: plan.web,
                }
            })
            .collect()
    }

    fn quiet(&self) -> bool {
        let current = self.current.lock().ok().and_then(|c| *c);
        self.desk.left_alone(self.clock.now()) && !self.updater.active_besides(current)
    }

    fn now(&self) -> u64 {
        self.clock.now()
    }

    fn look(&self, id: &'static str) -> Option<Facts> {
        let entry = self.entry(id)?;
        let state = self.runtime.block_on(self.detector.look_one(entry));
        let can = Plan::of(&state, self.updater.config()).native?;
        Some(self.facts(&state, can, true))
    }

    fn install(&self, id: &'static str, go: &dyn Fn() -> bool) -> Part {
        let Some(asked) = self.updater.request_part(id, Only::Native) else {
            return TAKEN;
        };
        if let Ok(mut current) = self.current.lock() {
            *current = Some(id);
        }
        let part = self.wait_for(asked, "native", go);
        if let Ok(mut current) = self.current.lock() {
            *current = None;
        }
        part
    }

    fn pull(&self, id: &'static str) -> Part {
        let Some(asked) = self.updater.request_part(id, Only::Web) else {
            return TAKEN;
        };
        // a pull replaces no program: it asks nothing
        self.wait_for(asked, "web", &|| true)
    }
}

/// Runs the first round `first` after the start and then one every `every`, or after `retry` when the last one
/// left something waiting or a choice changed, until the task is ended (the end of the hub). Whether a round is
/// due is read from the clock of the machine every `tick`: a machine that slept runs its round when it is awake.
/// While no box is ticked nothing is looked at.
pub async fn watch(
    host: Arc<SystemHost>,
    desk: Arc<Desk>,
    first: Duration,
    every: Duration,
    retry: Duration,
    tick: Duration,
) {
    tokio::time::sleep(first).await;
    let mut last: Option<SystemTime> = None;
    let mut wait = every;
    loop {
        if desk.take_asked() {
            wait = wait.min(retry);
        }
        // a clock that was set back: the round is due
        let due = last.is_none_or(|at| at.elapsed().map_or(true, |since| since >= wait));
        if due {
            last = Some(SystemTime::now());
            let (h, d) = (Arc::clone(&host), Arc::clone(&desk));
            let report = tokio::task::spawn_blocking(move || {
                let dir = d.dir()?;
                d.anything_on().then(|| auto_update::round(dir, h.as_ref()))
            })
            .await
            .ok()
            .flatten();
            wait = every;
            if let Some(report) = report {
                if report.lines.iter().any(|line| line.what == "waits") {
                    wait = retry;
                }
                for line in &report.lines {
                    if line.what != "up_to_date" {
                        println!(
                            "auto update: {} {}: {}{}",
                            line.id,
                            line.part,
                            line.what,
                            line.code.map(|c| format!(" ({c})")).unwrap_or_default()
                        );
                    }
                }
                desk.keep(report);
            } else {
                desk.keep(Report::default());
            }
        }
        tokio::time::sleep(tick).await;
    }
}

#[cfg(test)]
mod tests {
    use appkit_scratch::Scratch;

    use super::*;

    /// A machine with no app.
    struct Nobody;

    impl Host for Nobody {
        fn candidates(&self, _wanted: &dyn Fn(&str) -> bool) -> Vec<Candidate> {
            Vec::new()
        }
        fn quiet(&self) -> bool {
            true
        }
        fn now(&self) -> u64 {
            0
        }
        fn look(&self, _id: &'static str) -> Option<Facts> {
            None
        }
        fn install(&self, _id: &'static str, _go: &dyn Fn() -> bool) -> Part {
            LOST
        }
        fn pull(&self, _id: &'static str) -> Part {
            LOST
        }
    }

    #[test]
    fn only_a_commit_in_the_version_line_is_a_build() {
        assert_eq!(build_of("tasks-hub 0.3.0 (build abc1234)"), Some("abc1234"));
        assert_eq!(
            build_of("tasks-hub 0.3.0 (build abc1234)\n"),
            Some("abc1234")
        );
        assert_eq!(build_of("tasks-hub 0.3.0"), None);
        assert_eq!(build_of("tasks-hub 0.3.0 (build abc1234-dirty)"), None);
        assert_eq!(build_of("tasks-hub 0.3.0 (build dev)"), None);
        assert_eq!(build_of("tasks-hub 0.3.0 (build abc1234) more"), None);
        assert_eq!(build_of(""), None);
    }

    #[test]
    fn the_page_counts_as_in_use_for_five_minutes_after_a_change() {
        let desk = Desk::new(None);
        assert!(desk.left_alone(1_000), "nobody touched it since the start");
        desk.touched.store(1_000, Ordering::Relaxed);
        assert!(!desk.left_alone(1_000));
        assert!(!desk.left_alone(1_000 + QUIET.as_secs() - 1));
        assert!(desk.left_alone(1_000 + QUIET.as_secs()));
        assert!(!desk.left_alone(900), "a clock that was set back");
    }

    #[test]
    fn a_choice_is_written_and_a_broken_file_is_left_as_it_is() {
        let dir = Scratch::new("auto-host-desk");
        let desk = Desk::new(Some(dir.path().to_path_buf()));
        let view = desk.view(Role::Private);
        assert_eq!(view["all"], false);
        assert_eq!(view["hint_shown"], false);
        assert_eq!(view["off"], Value::Null);
        assert_eq!(view["no_programs"], Value::Null);
        assert_eq!(view["round"], "waiting");
        assert!(!desk.anything_on());

        desk.choose(Choice::App("tasks", true)).unwrap();
        desk.choose(Choice::HintShown).unwrap();
        assert!(desk.take_asked(), "a new choice asks for a round");
        assert!(!desk.take_asked());
        let view = desk.view(Role::Workstation);
        assert_eq!(view["apps"]["tasks"], true);
        assert_eq!(view["hint_shown"], true);
        assert_eq!(view["no_programs"], "workstation");
        assert!(desk.anything_on());

        let file = dir.path().join(auto_update::FILE);
        std::fs::write(&file, "{ not json").unwrap();
        assert_eq!(
            desk.choose(Choice::All(true)),
            Err(Refused::Broken(auto_update::NOT_THIS_SHAPE))
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ not json");
        let view = desk.view(Role::Private);
        assert_eq!(view["off"], auto_update::NOT_THIS_SHAPE);
        assert_eq!(view["all"], false);
        assert_eq!(view["apps"], json!({}));

        // Repaired: what the last round said about the file it could not read is no longer shown.
        desk.keep(auto_update::round(dir.path(), &Nobody));
        assert_eq!(desk.view(Role::Private)["off"], auto_update::NOT_THIS_SHAPE);
        std::fs::write(&file, "{}").unwrap();
        let view = desk.view(Role::Private);
        assert_eq!(view["off"], Value::Null, "{view}");
        assert_eq!(view["round"], "ran");

        let nowhere = Desk::new(None);
        assert_eq!(nowhere.view(Role::Private)["off"], NO_FOLDER);
        assert_eq!(
            nowhere.choose(Choice::All(true)),
            Err(Refused::Failed(NO_FOLDER))
        );
    }
}
