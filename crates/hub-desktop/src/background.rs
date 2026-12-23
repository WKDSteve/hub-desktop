//! The hub as a program on the machine (`start`, `stop`, `install`, `uninstall`): the work is the
//! kit's, this module states what is the hub's own. On Windows `start` runs the hub with its icon in
//! the notification area (`tray`), as a window program that shows itself, not as a process without a
//! window; `autostart` is in `login.rs`.

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;

pub use appkit_hub::background::{run_command, start_from, InstallOptions, UninstallOptions};
use appkit_hub::background::{Background, Program};
use appkit_hub::background::{LinkName, LinkStart};

use crate::config::Env;

/// What the background commands know about this app (also `status`, `logs` and `paths` of `appkit_hub::cli`). The
/// hub keeps no file in the config folder besides those every hub has.
pub const APP: Background<'static> = Background {
    login: crate::LOGIN,
    extra_files: &[],
    uninstall_script: "scripts/uninstall",
    version: env!("CARGO_PKG_VERSION"),
};

/// Start a hub in the background unless one runs. Returns what to print.
///
/// # Errors
///
/// A text for the person at the terminal.
pub async fn start() -> Result<String, String> {
    match background_verb() {
        Some((verb, program)) => appkit_hub::background::start_as(&APP, verb, program).await,
        None => appkit_hub::background::start(&APP).await,
    }
}

/// What `start` runs in the background: on Windows the hub with its icon (`tray`), as the window program
/// the release build is (a debug build is a console program and gets a console without a window, as
/// every hub of the kit); elsewhere `serve`, as the kit does (`None`).
#[must_use]
pub fn background_verb() -> Option<(&'static str, Program)> {
    if !cfg!(windows) {
        return None;
    }
    let program = if cfg!(debug_assertions) {
        Program::Console
    } else {
        Program::Window
    };
    Some(("tray", program))
}

/// Stop the hub that runs (the one `hub.json` names and that answers as it).
///
/// # Errors
///
/// A text for the person at the terminal.
pub async fn stop() -> Result<String, String> {
    appkit_hub::background::stop(&APP).await
}

/// Where `install` puts this program.
///
/// # Errors
///
/// The reason there is no install folder.
pub fn installed_program(env: &Env) -> Result<PathBuf, String> {
    appkit_hub::background::installed_program(&APP, env)
}

/// What `install` is asked for: with a link, it is called `hub-desktop.lnk` and starts the program as a double click
/// does, minimized: the hub, and the browser with it, or the browser alone when the hub already runs.
#[must_use]
pub fn install_options(shortcut: bool) -> InstallOptions {
    InstallOptions {
        shortcut,
        link_name: LinkName::App,
        link_start: LinkStart::AsClicked,
        ..InstallOptions::default()
    }
}

/// Copy this program to a fixed place and start the hub from there again when one was running; make the command
/// `hub-desktop` (the kit's step), and then the commands of the other apps of the family that are installed here
/// (`family_cli`): whoever installs hub-desktop has them all. The commands of the others are an addition: when one
/// cannot be made, the install is done and says so.
///
/// # Errors
///
/// A text for the person at the terminal.
pub async fn install(opts: InstallOptions) -> Result<String, String> {
    let write_path = !opts.no_path;
    let mut out = appkit_hub::background::install(&APP, opts).await?;
    out.push_str(&crate::family_cli::after_install(&Env::from_process(), write_path).await);
    Ok(out)
}

/// Take the integration of the program with the system away.
pub fn uninstall(
    opts: UninstallOptions,
) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send>> {
    appkit_hub::background::uninstall(&APP, opts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_link_is_named_by_the_app_and_runs_the_hub_minimized() {
        let opts = super::install_options(true);
        assert!(opts.shortcut);
        assert_eq!(opts.link_name, super::LinkName::App);
        assert_eq!(opts.link_start, super::LinkStart::AsClicked);
        assert!(!super::install_options(false).shortcut);
    }

    #[test]
    fn on_windows_the_hub_in_the_background_is_the_tray_and_the_release_hides_nothing() {
        let want = if cfg!(debug_assertions) {
            Program::Console
        } else {
            Program::Window
        };
        let expected = cfg!(windows).then_some(("tray", want));
        assert_eq!(background_verb(), expected);
    }

    /// `uninstall --purge-settings` removes the files of the kit and nothing else: the hub names
    /// no file of its own, so a file in the config folder that is not the kit's stays.
    #[test]
    fn the_hub_names_no_file_besides_the_kits() {
        assert!(APP.extra_files.is_empty());
        assert_eq!(APP.login.summary, "the start page of the other apps");
        assert_eq!(APP.uninstall_script, "scripts/uninstall");
        assert!(crate::IDENTITY.program_file().starts_with("hub-desktop"));
    }
}
