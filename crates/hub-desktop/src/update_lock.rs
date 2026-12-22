//! One update at a time on this machine, whoever asks: the page (the queue of [`crate::update::Updater`] in the hub that
//! runs) and `hub-desktop update` in a terminal are two processes. An install of the hub stops the hub that runs, and an
//! update of an app is a child of that hub: at the same time, the first would end the second in the middle.
//!
//! The lock is an advisory lock of the system on `<config>/updates/update.lock`: it goes with the process that holds it,
//! also when that is killed. An install that was handed over ([`Held::hand_over`]) outlives the process that held the
//! lock, so the file then says since when: for [`HAND_OVER`] it counts as held, unless a hub starts before (that install
//! got as far as starting it, or it failed and brought the old one back: [`after_hand_over`]).

use std::fs::{File, TryLockError};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The file of the lock, in the folder of the downloads.
pub const FILE: &str = "update.lock";

/// How long an install that was handed over counts as running: it copies a file, stops the hub and starts the new one.
pub const HAND_OVER: Duration = Duration::from_secs(120);

const MARK: &str = "handed over ";

/// Why the lock was not taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Another update runs.
    Busy,
    /// The file could not be made or locked: the reason.
    Failed(String),
}

/// The lock, held until this goes.
#[derive(Debug)]
pub struct Held(File);

impl Held {
    /// The install of the hub is about to run apart from this process: the lock counts as held for a while after this
    /// process let go of it.
    ///
    /// # Errors
    ///
    /// The file could not be written.
    pub fn hand_over(&self) -> std::io::Result<()> {
        self.clear()?;
        writeln!(&self.0, "{MARK}{}", now())?;
        (&self.0).flush()
    }

    /// Take the note of a hand-over away (it did not start after all, or it is over).
    ///
    /// # Errors
    ///
    /// The file could not be written.
    pub fn clear(&self) -> std::io::Result<()> {
        self.0.set_len(0)?;
        (&self.0).seek(SeekFrom::Start(0)).map(|_| ())
    }
}

/// Take the lock in `dir` (made if it is missing), without waiting.
///
/// # Errors
///
/// [`Refused`].
pub fn take(dir: &Path) -> Result<Held, Refused> {
    let held = lock(dir)?;
    let mut said = String::new();
    // What cannot be read names no hand-over.
    let _ = (&held.0).take(64).read_to_string(&mut said);
    if hands_over(&said, now()) {
        return Err(Refused::Busy);
    }
    held.clear().map_err(|e| failed(dir, &e))?;
    Ok(held)
}

/// Take the lock in `dir` when a hub starts: a hand-over before it is over.
///
/// # Errors
///
/// [`Refused`]: an update runs right now (this hub was started by its install).
pub fn after_hand_over(dir: &Path) -> Result<Held, Refused> {
    let held = lock(dir)?;
    held.clear().map_err(|e| failed(dir, &e))?;
    Ok(held)
}

fn lock(dir: &Path) -> Result<Held, Refused> {
    std::fs::create_dir_all(dir).map_err(|e| failed(dir, &e))?;
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join(FILE))
        .map_err(|e| failed(dir, &e))?;
    match file.try_lock() {
        Ok(()) => Ok(Held(file)),
        Err(TryLockError::WouldBlock) => Err(Refused::Busy),
        Err(TryLockError::Error(e)) => Err(failed(dir, &e)),
    }
}

fn failed(dir: &Path, error: &std::io::Error) -> Refused {
    Refused::Failed(format!("{}: {error}", dir.join(FILE).display()))
}

/// Whether the text of the file names a hand-over that may still run at `now` (seconds). One in the future (the clock
/// was set back) would block for as long as the clock was off: it names none.
fn hands_over(said: &str, now: u64) -> bool {
    said.trim_end()
        .strip_prefix(MARK)
        .and_then(|at| at.parse::<u64>().ok())
        .and_then(|at| now.checked_sub(at))
        .is_some_and(|age| age < HAND_OVER.as_secs())
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use appkit_scratch::Scratch;

    #[test]
    fn one_holds_the_lock_and_the_next_has_it_when_the_first_is_gone() {
        let dir = Scratch::new("hub-update-lock");
        let first = take(&dir).unwrap();
        assert_eq!(take(&dir).unwrap_err(), Refused::Busy);
        assert_eq!(after_hand_over(&dir).unwrap_err(), Refused::Busy);
        drop(first);
        take(&dir).unwrap();
    }

    #[test]
    fn a_hand_over_holds_on_after_its_process_until_a_hub_starts() {
        let dir = Scratch::new("hub-update-lock-over");
        let held = take(&dir).unwrap();
        held.hand_over().unwrap();
        drop(held);
        assert_eq!(take(&dir).unwrap_err(), Refused::Busy);
        // Asked once and refused, it still stands.
        assert_eq!(take(&dir).unwrap_err(), Refused::Busy);
        drop(after_hand_over(&dir).unwrap());
        take(&dir).unwrap();

        // One that did not start after all is taken back.
        let held = take(&dir).unwrap();
        held.hand_over().unwrap();
        held.clear().unwrap();
        drop(held);
        take(&dir).unwrap();
    }

    #[test]
    fn a_hand_over_is_over_after_its_time_and_never_in_the_future() {
        let limit = HAND_OVER.as_secs();
        assert!(hands_over("handed over 1000\n", 1000));
        assert!(hands_over("handed over 1000\n", 1000 + limit - 1));
        assert!(!hands_over("handed over 1000\n", 1000 + limit));
        assert!(!hands_over("handed over 1000\n", 999));
        for other in ["", "handed over", "handed over x", "1000"] {
            assert!(!hands_over(other, 1000), "{other:?}");
        }
    }
}
