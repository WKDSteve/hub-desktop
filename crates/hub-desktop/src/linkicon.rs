//! The links of the hub (desktop, Start menu) show the icon with as many spokes as there are
//! installed apps, as the bar and the tab of the page do (`logoFor` in `ui/src/lib/icons.ts`).
//!
//! The program carries the icon of the hub as its first icon and one per count of spokes after it
//! (`assets/hub-desktop.res`, `tests/program_icon.rs`): the icon with `n` spokes is the one at index
//! `n` (`hub-desktop.exe,<n>`). A link names it through appkit (`shell_link::set_icon`), which
//! changes only a link whose target is this program and writes nothing when the link names that
//! icon already. The hub looks at the number now and then ([`watch`]) and touches the links only
//! when the number of spokes changed since its last look. Only links to the running program itself:
//! a hub started from a build folder never names its icons on the links of the installed one. A
//! link that is not there is not made, one of the person's own is not changed, and an error is a
//! line in the log, never a reason to stop.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use appkit_hub::shell_link::{self, Icon};

/// The fewest and the most spokes: no app shows the icon of the program (five), more than ten
/// show ten.
pub const DEFAULT_SPOKES: usize = 5;
pub const MOST_SPOKES: usize = 10;

/// How long after the start the hub looks first, and then how often.
pub const FIRST_LOOK: Duration = Duration::from_secs(10);
pub const EVERY: Duration = Duration::from_secs(60);

/// The spokes for `installed` apps, as the page draws them.
#[must_use]
pub fn spokes(installed: usize) -> usize {
    match installed {
        0 => DEFAULT_SPOKES,
        n => n.min(MOST_SPOKES),
    }
}

/// The links of one program and the spokes they were last given.
#[derive(Debug)]
pub struct LinkIcons {
    links: Vec<PathBuf>,
    program: PathBuf,
    last: Mutex<Option<usize>>,
}

/// What a look did to one link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Done {
    /// The link names the icon with this many spokes now.
    Named(PathBuf, usize),
    /// The link could not be changed; the text says why.
    Failed(PathBuf, String),
}

impl LinkIcons {
    /// The links at `links` of the program `program` (an absolute path).
    #[must_use]
    pub fn new(links: Vec<PathBuf>, program: PathBuf) -> Self {
        Self {
            links,
            program,
            last: Mutex::new(None),
        }
    }

    /// The links `install` puts on this machine, of the running program: `None` when the running
    /// program is not known.
    #[must_use]
    pub fn of_this_program() -> Option<Self> {
        let program = std::env::current_exe().ok()?;
        Some(Self::new(
            appkit_hub::background::link_paths(&crate::IDENTITY),
            program,
        ))
    }

    /// Give the links the icon for `installed` apps, when the spokes differ from the last look.
    /// What was done, link by link; nothing when the spokes are the same.
    pub fn follow(&self, installed: usize) -> Vec<Done> {
        let spokes = spokes(installed);
        {
            let Ok(mut last) = self.last.lock() else {
                return Vec::new();
            };
            if *last == Some(spokes) {
                return Vec::new();
            }
            // Also after a failure: a link that cannot be written is not tried again every minute,
            // only when the number changes again.
            *last = Some(spokes);
        }
        let Some(name) = self.program.file_name().and_then(|n| n.to_str()) else {
            return Vec::new();
        };
        let icon = Icon {
            file: self.program.to_string_lossy().into_owned(),
            index: i32::try_from(spokes).unwrap_or(0),
        };
        let mut done = Vec::new();
        for link in &self.links {
            if !self.names_this_program(link) {
                continue;
            }
            match shell_link::set_icon(link, name, &icon) {
                Ok(true) => done.push(Done::Named(link.clone(), spokes)),
                Ok(false) => {}
                Err(e) => done.push(Done::Failed(link.clone(), e)),
            }
        }
        done
    }

    /// Whether the link at `link` starts this very program (the path compared without case, as
    /// Windows does), not only a program of the same name.
    fn names_this_program(&self, link: &Path) -> bool {
        let Ok(bytes) = std::fs::read(link) else {
            return false;
        };
        shell_link::target_path(&bytes)
            .is_some_and(|target| target.eq_ignore_ascii_case(&self.program.to_string_lossy()))
    }
}

/// Look at the number of installed apps after [`FIRST_LOOK`] and then every [`EVERY`], and let
/// the links follow it. `count` answers the number (the apps the page counts as installed).
pub async fn watch<F, Fut>(icons: Arc<LinkIcons>, count: F, first: Duration, every: Duration)
where
    F: Fn() -> Fut,
    Fut: std::future::Future<Output = usize>,
{
    tokio::time::sleep(first).await;
    loop {
        let installed = count().await;
        let icons = Arc::clone(&icons);
        // The links are files: read and written on a thread of their own.
        if let Ok(done) = tokio::task::spawn_blocking(move || icons.follow(installed)).await {
            for line in done {
                match line {
                    Done::Named(link, spokes) => {
                        println!("the link {} shows {spokes} spokes now", link.display());
                    }
                    Done::Failed(link, e) => {
                        eprintln!(
                            "note: the icon of the link {} was not changed: {e}",
                            link.display()
                        );
                    }
                }
            }
        }
        tokio::time::sleep(every).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spokes_are_those_of_the_page() {
        assert_eq!(spokes(0), 5);
        for n in 1..=10 {
            assert_eq!(spokes(n), n);
        }
        assert_eq!(spokes(11), 10);
        assert_eq!(spokes(usize::MAX), 10);
    }
}
