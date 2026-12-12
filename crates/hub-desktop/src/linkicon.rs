//! The links of the hub (desktop, Start menu) show the mark with one node per installed app, in the
//! colour of that app, as the bar and the tab of the page do (`ui/src/lib/hubmark.ts`).
//!
//! The hub draws that mark itself (`hubicon.rs`, colours from `assets/icons/hub-colors.json`) into
//! an icon file in its own config folder (`link-icons/hub-<apps>.ico`) and lets the links name it,
//! through appkit (`shell_link::set_icon`), which changes only a link whose target is this program
//! and writes nothing when the link names that icon already. The name of the file follows the apps,
//! so that the shell, which keeps icons by file name, draws a new set anew. The hub looks at the
//! apps now and then ([`watch`]) and writes a file and touches the links only when the set changed
//! since its last look; the files of earlier sets go once every link names the new one.
//!
//! With no installed app, or when the file cannot be written, a link names the icon of the program
//! with as many spokes (`assets/hub-desktop.res`, `tests/it/program_icon.rs`: the icon with `n` spokes
//! is the one at index `n`, `hub-desktop.exe,<n>`) in the colours of their places. Only links to the
//! running program itself: a hub started from a build folder never names its icons on the links of
//! the installed one. A link that is not there is not made, one of the person's own is not changed,
//! and an error is a line in the log, never a reason to stop.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use appkit_hub::shell_link::{self, Icon};

use crate::hubicon::{self, Colors};

/// The fewest and the most spokes: no app shows the icon of the program (five), more than ten
/// show ten.
pub const DEFAULT_SPOKES: usize = 5;
pub const MOST_SPOKES: usize = 10;

/// How long after the start the hub looks first, and then how often.
pub const FIRST_LOOK: Duration = Duration::from_secs(10);
pub const EVERY: Duration = Duration::from_secs(60);

/// The folder of the icon files, in the config folder of the hub.
pub const FOLDER: &str = "link-icons";

/// The spokes for `installed` apps, as the page draws them.
#[must_use]
pub fn spokes(installed: usize) -> usize {
    match installed {
        0 => DEFAULT_SPOKES,
        n => n.min(MOST_SPOKES),
    }
}

/// The links of one program and the apps they were last given.
#[derive(Debug)]
pub struct LinkIcons {
    links: Vec<PathBuf>,
    program: PathBuf,
    folder: PathBuf,
    last: Mutex<Option<Vec<String>>>,
}

/// What a look did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Done {
    /// The link names this icon now.
    Named(PathBuf, Icon),
    /// The link could not be changed; the text says why.
    Failed(PathBuf, String),
    /// The icon file of the apps could not be written (the text says why): the links name the icon
    /// of the program with as many spokes.
    NoFile(String),
}

impl LinkIcons {
    /// The links at `links` of the program `program` (an absolute path); the icon files go into
    /// [`FOLDER`] in `config_dir`.
    #[must_use]
    pub fn new(links: Vec<PathBuf>, program: PathBuf, config_dir: &Path) -> Self {
        Self {
            links,
            program,
            folder: config_dir.join(FOLDER),
            last: Mutex::new(None),
        }
    }

    /// The links `install` puts on this machine, of the running program, with the icon files in
    /// `config_dir`: `None` when the running program is not known.
    #[must_use]
    pub fn of_this_program(config_dir: &Path) -> Option<Self> {
        let program = std::env::current_exe().ok()?;
        Some(Self::new(
            appkit_hub::background::link_paths(&crate::IDENTITY),
            program,
            config_dir,
        ))
    }

    /// Give the links the mark of the installed apps `installed` (ids of the catalog), when they
    /// differ from the last look. What was done, link by link; nothing when they are the same.
    pub fn follow<S: AsRef<str>>(&self, installed: &[S]) -> Vec<Done> {
        let colors = Colors::built_in();
        let apps = match colors {
            Some(table) => table.ordered(installed),
            None => {
                let mut ids: Vec<String> =
                    installed.iter().map(|s| s.as_ref().to_owned()).collect();
                ids.dedup();
                ids
            }
        };
        {
            let Ok(mut last) = self.last.lock() else {
                return Vec::new();
            };
            if last.as_ref() == Some(&apps) {
                return Vec::new();
            }
            // Also after a failure: a link that cannot be written is not tried again every minute,
            // only when the apps change again.
            *last = Some(apps.clone());
        }
        let Some(name) = self.program.file_name().and_then(|n| n.to_str()) else {
            return Vec::new();
        };
        let mut done = Vec::new();
        let file = match colors {
            Some(table) if !apps.is_empty() => match self.write_file(table, &apps) {
                Ok(file) => Some(file),
                Err(e) => {
                    done.push(Done::NoFile(e));
                    None
                }
            },
            _ => None,
        };
        let icon = match &file {
            Some(file) => Icon {
                file: file.to_string_lossy().into_owned(),
                index: 0,
            },
            None => Icon {
                file: self.program.to_string_lossy().into_owned(),
                index: i32::try_from(spokes(apps.len())).unwrap_or(0),
            },
        };
        let mut failed = false;
        for link in &self.links {
            if !self.names_this_program(link) {
                continue;
            }
            match shell_link::set_icon(link, name, &icon) {
                Ok(true) => done.push(Done::Named(link.clone(), icon.clone())),
                Ok(false) => {}
                Err(e) => {
                    failed = true;
                    done.push(Done::Failed(link.clone(), e));
                }
            }
        }
        // A link that could not follow may still name an older file: those stay until all follow.
        if !failed {
            self.sweep(file.as_deref());
        }
        done
    }

    /// The icon file of `apps`, written when it does not hold this drawing yet (a hub of another
    /// build may have drawn it otherwise). One that does is left alone: the first look after every
    /// start comes here, and the shell may be reading the file the links name.
    fn write_file(&self, colors: &Colors, apps: &[String]) -> Result<PathBuf, String> {
        let names: Vec<String> = apps.iter().map(|a| plain(a)).collect();
        let file = self.folder.join(format!("hub-{}.ico", names.join("-")));
        let part = self
            .folder
            .join(format!("hub-{}.ico.part", names.join("-")));
        let bytes = hubicon::ico(colors, &colors.nodes(apps));
        if std::fs::read(&file).is_ok_and(|there| there == bytes) {
            return Ok(file);
        }
        std::fs::create_dir_all(&self.folder)
            .and_then(|()| std::fs::write(&part, bytes))
            .and_then(|()| std::fs::rename(&part, &file))
            .map_err(|e| {
                let _ = std::fs::remove_file(&part);
                format!("{}: {e}", file.display())
            })?;
        Ok(file)
    }

    /// Remove the icon files of the folder but `keep`: only files named as this hub names them.
    fn sweep(&self, keep: Option<&Path>) {
        let Ok(entries) = std::fs::read_dir(&self.folder) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let ours = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("hub-") && n.ends_with(".ico"));
            if ours && Some(path.as_path()) != keep {
                let _ = std::fs::remove_file(&path);
            }
        }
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

/// An id as a piece of a file name: letters and digits only (the ids of the catalog are such).
fn plain(id: &str) -> String {
    id.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Look at the installed apps after [`FIRST_LOOK`] and then every [`EVERY`], and let the links
/// follow them. `installed` answers their ids (the apps the page counts as installed).
pub async fn watch<F, Fut>(icons: Arc<LinkIcons>, installed: F, first: Duration, every: Duration)
where
    F: Fn() -> Fut,
    Fut: std::future::Future<Output = Vec<&'static str>>,
{
    tokio::time::sleep(first).await;
    loop {
        let apps = installed().await;
        let icons = Arc::clone(&icons);
        // The links and the icon file are files: read and written on a thread of their own.
        if let Ok(done) = tokio::task::spawn_blocking(move || icons.follow(&apps)).await {
            for line in done {
                match line {
                    Done::Named(link, icon) => {
                        println!(
                            "the link {} shows {},{} now",
                            link.display(),
                            icon.file,
                            icon.index
                        );
                    }
                    Done::Failed(link, e) => {
                        eprintln!(
                            "note: the icon of the link {} was not changed: {e}",
                            link.display()
                        );
                    }
                    Done::NoFile(e) => {
                        eprintln!(
                            "note: the icon of the installed apps was not written ({e}); the links show the spokes alone"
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

    #[test]
    fn a_piece_of_a_file_name_has_letters_and_digits_only() {
        assert_eq!(plain("tasks"), "tasks");
        assert_eq!(plain("../A b:c"), "abc");
    }
}
