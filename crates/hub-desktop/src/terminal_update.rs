//! `hub-desktop update` in a terminal: the newest version of the hub, whether a hub runs or not.
//!
//! What is downloaded, how it is checked and which release it is are the same code as behind **Update the hub** in the
//! page ([`Updater::prepare_self`]); `--build` makes the new program from the clone instead ([`Updater::build_self`]).
//! Only the end differs, because of who runs:
//!
//! - Run from the installed program (the command `hub-desktop`), the file to replace is the one this command runs from.
//!   The kit's `install` copies the new program beside it and moves it over, tries that for about half a second, and
//!   Windows refuses it while the file runs. So the install is started apart ([`Updater::hand_over`]) and this command
//!   ends at once; it cannot know what comes of it, and says where that is seen.
//! - Run from any other file (a build, a downloaded one), it waits for the install and then asks the installed program
//!   for its version.
//!
//! Installed is only on the private machine, on Windows, and not where the result would be wrong: elevated (it installs
//! for one user) or in a Claude session (the app keeps what is written below AppData for itself). `--check` changes
//! nothing and runs anywhere.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::channel::Channel;
use crate::config::Env;
use crate::detect::Detector;
use crate::launch::{Browser, LaunchConfig, Launcher};
use crate::machine::Role;
use crate::selfbuild::BuildTools;
use crate::update::{
    Outcome, Prepared, Runner, SelfBuild, Stand, Step, SystemRunner, Tools, UpdateConfig, Updater,
    Voice, SELF_ID,
};

/// The exit code of `update --check` when there is a newer version (0: there is none, 1: it cannot be told).
pub const NEWER_EXIT: i32 = 10;

/// What a debug build takes for the answer whether it runs elevated (`0` or `1`): the hosted runners of the CI run
/// everything elevated. A release build ignores it.
pub const ELEVATED_VAR: &str = "HUB_DESKTOP_ELEVATED";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    /// The newest release of the hub's channel.
    Release,
    /// The newest commit of `main`, built in the clone.
    Build,
    /// Only say whether there is a newer release.
    Check,
}

/// What the command found out about where it runs.
#[derive(Debug, Clone, Default)]
pub struct Place {
    /// The file this command runs from.
    pub running: Option<PathBuf>,
    /// Where `install` puts the program.
    pub installed: Option<PathBuf>,
    /// A Claude session (`CLAUDECODE`).
    pub claude: bool,
    /// Whether it runs elevated, if that is known without asking.
    pub elevated: Option<bool>,
    /// `whoami.exe` of Windows, which is asked otherwise.
    pub whoami: Option<PathBuf>,
    /// The clone of the hub, `$REPOS_DIR/hub-desktop`.
    pub clone: Option<PathBuf>,
    pub build: BuildTools,
}

impl Place {
    #[must_use]
    pub fn of(env: &Env) -> Self {
        let elevated = match env.get(ELEVATED_VAR).and_then(|v| v.to_str()) {
            Some("0") if cfg!(debug_assertions) => Some(false),
            Some("1") if cfg!(debug_assertions) => Some(true),
            _ => None,
        };
        let root = |name: &str| env.path(name).and_then(crate::paths::usable_root);
        Self {
            running: std::env::current_exe().ok(),
            installed: crate::background::installed_program(env).ok(),
            claude: env.get("CLAUDECODE").is_some(),
            elevated,
            whoami: root("SystemRoot").map(|dir| dir.join("System32").join("whoami.exe")),
            clone: root("REPOS_DIR").map(|dir| dir.join("hub-desktop")),
            build: BuildTools::find(env),
        }
    }

    /// Whether this command runs from the file an install replaces.
    fn runs_installed(&self) -> bool {
        match (
            real(self.running.as_deref()),
            real(self.installed.as_deref()),
        ) {
            (Some(running), Some(installed)) => running == installed,
            _ => false,
        }
    }

    /// Whether this command runs from the files a build writes.
    fn runs_from_build(&self, clone: &Path) -> bool {
        match (
            real(self.running.as_deref()),
            real(Some(&clone.join("target"))),
        ) {
            (Some(running), Some(target)) => running.starts_with(target),
            _ => false,
        }
    }
}

fn real(path: Option<&Path>) -> Option<PathBuf> {
    std::fs::canonicalize(path?).ok()
}

/// Why nothing (more) was done, for the person at the terminal. The codes are those of the page
/// (`ui/src/lib/updating.ts`) and the ones only a terminal meets.
fn reason(code: &str) -> &str {
    match code {
        "workstation" => "nothing is installed on the workstation (NVIM_MACHINE_ROLE)",
        "role_unclear" => {
            "the role of this machine is unclear (NVIM_MACHINE_ROLE), and nothing is installed on a guess"
        }
        "windows_only" => "the hub updates itself on Windows only; use install.sh of the release",
        "claude_session" => {
            "this is a Claude session: the app keeps what is installed there for itself. Run it in a terminal of your own"
        }
        "elevated" => {
            "this terminal is elevated, and the hub is installed for one user: run it in a normal one"
        }
        "elevation_unknown" => "it cannot be told whether this terminal is elevated (whoami.exe)",
        "local_build" => {
            "this hub is a local build that names no release to follow; `hub-desktop update --build` builds the newest one from the clone"
        }
        "no_gh" => "the GitHub CLI (gh) is not on the PATH",
        "no_answer" => "GitHub did not answer (offline, not signed in with `gh auth login`, or rate limited)",
        "no_work_folder" => "the folder of the downloads cannot be used",
        "update_elsewhere" => {
            "another update runs (from the page of the hub or another terminal); try again when it is done"
        }
        "download_failed" => "the release could not be downloaded",
        "checksum_failed" => "the file does not match SHA256SUMS",
        "attestation_failed" => {
            "the attestation of the file does not verify: it was not built by the workflow of the hub"
        }
        "attestation_required" => {
            "the attestation could not be checked, and update.require_attestation is set in config.json"
        }
        "install_failed" => "the install failed",
        "other_version" => "the installed program is not the new one",
        "no_clone" => "REPOS_DIR names no folder with the clone (hub-desktop)",
        "not_a_clone" => "$REPOS_DIR/hub-desktop is no git clone",
        "not_on_main" => "the clone is not on main",
        "dirty" => "the clone has local changes",
        "git_failed" => "git failed",
        "pull_failed" => "the pull failed (offline, or no fast-forward)",
        "no_git" => "git is not on the PATH",
        "no_pnpm" => "pnpm is not on the PATH (pnpm.exe, its own folder, or the package of npm with node)",
        "no_cargo" => "cargo is not on the PATH",
        "runs_from_build" => {
            "this command runs from the file the build writes; run the installed `hub-desktop update --build`"
        }
        "pnpm_install_failed" => "pnpm install failed",
        "ui_build_failed" => "the build of the interface failed",
        "cargo_failed" => "cargo build failed",
        "build_does_not_run" => "the program that was built does not run",
        "another_build" => "the program in target/release is not the one that was built",
        other => other,
    }
}

/// `hub-desktop update` as it is called: the settings and the programs of this machine, the lines on stdout.
///
/// # Errors
///
/// Why nothing was updated, for the person at the terminal.
pub async fn run(env: &Env, what: What) -> Result<i32, String> {
    let dir = appkit_hub::instance::config_folder(env, &crate::IDENTITY)?;
    let file = crate::config::load_file(&dir).map_err(|e| e.to_string())?;
    let cfg = UpdateConfig::new(Role::of(env), Tools::find(env), Some(dir.join("updates")))
        .requiring_attestation(file.app.update.require_attestation)
        .without_path(crate::family_cli::path_declined_here(env))
        .for_hub(SelfBuild::this(Channel::of(env)));
    let voice: Voice = Box::new(|line| println!("{line}"));
    let updater = updater(env, cfg, Arc::new(SystemRunner), voice);
    update(&updater, &Place::of(env), what).await
}

/// An updater of the hub alone, outside of a hub: nothing looks for an app or starts one through it.
#[must_use]
pub fn updater(env: &Env, cfg: UpdateConfig, runner: Arc<dyn Runner>, voice: Voice) -> Updater {
    let detector = Arc::new(Detector::new(env.clone(), None));
    let launcher = Arc::new(Launcher::new(
        Arc::clone(&detector),
        LaunchConfig::new(None, Browser::System),
    ));
    Updater::new(detector, launcher, cfg, runner).heard_by(voice)
}

/// Do `what`: the exit code.
///
/// # Errors
///
/// Why nothing was updated, for the person at the terminal.
pub async fn update(updater: &Updater, place: &Place, what: What) -> Result<i32, String> {
    let hub = &updater.config().hub;
    let say = |line: String| updater.say(SELF_ID, line);
    say(format!(
        "This is {}.",
        crate::version_line_of(&hub.version, hub.build.as_deref())
    ));
    if what == What::Check {
        return check(updater).await;
    }
    let refuse = |code: &str| format!("not updated: {}", reason(code));
    allowed(updater, place).await.map_err(refuse)?;
    let held = updater.lock().map_err(refuse)?;
    let ready = match what {
        What::Build => {
            let clone = place.clone.as_deref().filter(|c| c.is_dir());
            let clone = clone.ok_or_else(|| refuse("no_clone"))?;
            if place.runs_from_build(clone) {
                return Err(refuse("runs_from_build"));
            }
            updater.build_self(clone, &place.build).await
        }
        What::Release | What::Check => match updater.self_can() {
            Ok(()) => updater.prepare_self().await,
            Err(code) => Err(Outcome::Skipped(code)),
        },
    };
    let ready = match ready {
        Ok(ready) => ready,
        Err(Outcome::UpToDate) => {
            say("Up to date, nothing was changed.".to_owned());
            return Ok(0);
        }
        Err(Outcome::Failed(code) | Outcome::Skipped(code)) => {
            return Err(format!("{}; the installed hub is as it was", refuse(code)));
        }
        Err(other) => return Err(format!("not updated: {other:?}")),
    };
    let new = ready.version.clone();
    let program = ready.program.display().to_string();
    say(format!("New: {new}."));
    if !place.runs_installed() {
        return install_and_wait(updater, place, ready).await;
    }
    match updater.hand_over(ready, held.as_ref()) {
        Outcome::HandedOver => {
            say(format!(
                "It replaces the file this command runs from, so this command ends before it is done. In a few \
                 seconds `hub-desktop --version` says \"{new}\". If it still says the old one, the install failed \
                 and the old hub is as it was; to see why: \"{program}\" install"
            ));
            Ok(0)
        }
        _ => Err(refuse("install_failed")),
    }
}

/// `update --check`: whether there is a newer release. Nothing is written, not even the folder of the downloads.
async fn check(updater: &Updater) -> Result<i32, String> {
    let (line, code) = match updater.look_for_newer(&std::env::temp_dir()).await {
        Ok(Stand::Newer(what)) => (
            format!("There is a newer one: {what}. `hub-desktop update` installs it."),
            NEWER_EXIT,
        ),
        Ok(Stand::Current(why)) => (why, 0),
        Ok(Stand::Unknown(why)) => (why, 1),
        Err(code) => return Err(format!("not checked: {}", reason(code))),
    };
    updater.say(SELF_ID, line);
    Ok(code)
}

/// Whether anything may be installed from here; the code of why not.
async fn allowed(updater: &Updater, place: &Place) -> Result<(), &'static str> {
    match updater.config().role {
        Role::Private => {}
        Role::Workstation => return Err("workstation"),
        Role::Unclear => return Err("role_unclear"),
    }
    if !cfg!(windows) {
        return Err("windows_only");
    }
    if place.claude {
        return Err("claude_session");
    }
    let elevated = match (place.elevated, &place.whoami) {
        (Some(known), _) => Some(known),
        (None, Some(whoami)) => elevated(updater, whoami).await,
        (None, None) => None,
    };
    match elevated {
        Some(false) => Ok(()),
        Some(true) => Err("elevated"),
        None => Err("elevation_unknown"),
    }
}

/// Whether this process runs with the rights of an administrator, from the integrity level in `whoami /groups` (a SID,
/// the same in every language): high or system is elevated. `None`: it names none.
async fn elevated(updater: &Updater, whoami: &Path) -> Option<bool> {
    let args = ["/groups", "/fo", "csv", "/nh"].map(std::ffi::OsStr::new);
    let step = Step::new(whoami, &args, whoami.parent()?);
    let ran = updater.ask(step).await.filter(|ran| ran.ok())?;
    level_of(&ran.lines)
}

fn level_of(lines: &[String]) -> Option<bool> {
    lines
        .iter()
        .flat_map(|line| line.split(['"', ',']))
        .find_map(|field| field.strip_prefix("S-1-16-")?.parse::<u32>().ok())
        .map(|level| level >= 12288)
}

/// The `install` of the new program as a step of this command, and then what the installed program says it is.
async fn install_and_wait(
    updater: &Updater,
    place: &Place,
    ready: Prepared,
) -> Result<i32, String> {
    let failed = |code: &str| format!("not updated: {}", reason(code));
    // The hub it starts again stays.
    let step = Step::new(&ready.program, updater.own_install_args(), &ready.dir).keeping();
    match updater.step(SELF_ID, "installing", step).await {
        Ok(ran) if ran.ok() => {}
        _ => return Err(failed("install_failed")),
    }
    let installed = match &place.installed {
        Some(program) => updater.version_of(SELF_ID, program, &ready.dir).await,
        None => None,
    };
    if installed.as_deref() != Some(ready.version.as_str()) {
        return Err(failed("other_version"));
    }
    updater.say(SELF_ID, format!("Installed: {}.", ready.version));
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_integrity_level_says_whether_the_terminal_is_elevated() {
        let level =
            |line: &str| level_of(&[r#""Jeder","x","S-1-1-0","y""#.to_owned(), line.to_owned()]);
        let medium = r#""Mandatory Label\Medium Mandatory Level","Label","S-1-16-8192","""#;
        assert_eq!(level(medium), Some(false));
        let high = r#""Verbindliche Beschriftung\Hohe","Bezeichnung","S-1-16-12288","""#;
        assert_eq!(level(high), Some(true));
        assert_eq!(level(&high.replace("12288", "16384")), Some(true));
        assert_eq!(level(""), None);
    }

    /// The hub would show a code instead of a sentence.
    #[test]
    fn every_code_of_the_updater_has_a_sentence() {
        for source in [
            include_str!("update.rs"),
            include_str!("selfbuild.rs"),
            include_str!("terminal_update.rs"),
        ] {
            let code = source.split("mod tests {").next().unwrap_or_default();
            for part in code.split(['(', ' ']) {
                let Some(word) = part
                    .strip_prefix('"')
                    .and_then(|p| p.split('"').next())
                    .filter(|w| w.ends_with("_failed") || w.starts_with("no_"))
                else {
                    continue;
                };
                // Of an app, never of the hub itself.
                if ["no_release", "no_release_file", "no_installer"].contains(&word) {
                    continue;
                }
                assert_ne!(reason(word), word);
            }
        }
    }
}
