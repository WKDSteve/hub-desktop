//! A new build of the hub from its clone (`hub-desktop update --build`): the pull, and the steps of
//! `scripts/build-install.ps1`, run by the hub itself.
//!
//! The programs are `git`, `pnpm` and `cargo`, each started directly with the arguments written here, never through
//! PowerShell or a shell (decided 2026-12-22): on Windows `pnpm` on the `PATH` is a script, so the program behind it is
//! looked for ([`BuildTools::find`]). The clone is only pulled fast-forward, on `main`, without local changes
//! ([`Updater::pull_clone`]); nothing in it is stashed, reset or rebased. Nothing is installed here: a step that fails
//! leaves the installed hub as it is.

use std::ffi::{OsStr, OsString};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::config::Env;
use crate::update::{is_commit, on_path, same_commit, Outcome, Prepared, Step, Updater, SELF_ID};

/// How long one step of the build may take: a release build with LTO on an old machine takes its time.
pub const BUILD_TIMEOUT: Duration = Duration::from_secs(3600);

/// The file cargo looks at to embed the interface anew (`ui.rs` reads `ui/dist`).
const UI_SOURCE: &str = "crates/hub-desktop/src/ui.rs";

/// The programs of a build, besides git ([`crate::update::Tools`]).
#[derive(Debug, Clone, Default)]
pub struct BuildTools {
    /// The program that is pnpm, and the arguments that come before those of pnpm (its script, for node).
    pub pnpm: Option<(PathBuf, Vec<OsString>)>,
    pub cargo: Option<PathBuf>,
}

impl BuildTools {
    /// `pnpm` and `cargo` of the `PATH`.
    #[must_use]
    pub fn find(env: &Env) -> Self {
        Self {
            pnpm: find_pnpm(env),
            cargo: on_path(env, "cargo"),
        }
    }
}

/// The pnpm a terminal would start: the first folder of the `PATH` that has one decides. It is a program there
/// (`pnpm.exe`), a script that names one (`pnpm.cmd` of pnpm's own folder), or the package of npm, which node runs.
fn find_pnpm(env: &Env) -> Option<(PathBuf, Vec<OsString>)> {
    let dirs = env
        .get("PATH")
        .map(|p| std::env::split_paths(p).collect::<Vec<_>>())
        .unwrap_or_default();
    dirs.into_iter()
        .filter_map(crate::paths::usable_root)
        .find_map(|dir| pnpm_in(&dir, env))
}

fn pnpm_in(dir: &Path, env: &Env) -> Option<(PathBuf, Vec<OsString>)> {
    let program = dir.join(format!("pnpm{}", std::env::consts::EXE_SUFFIX));
    // Elsewhere than on Windows `pnpm` is a program or a file the system runs by its first line.
    if program.is_file() {
        return Some((program, Vec::new()));
    }
    if !cfg!(windows) {
        return None;
    }
    let shim = std::fs::read_to_string(dir.join("pnpm.cmd")).ok()?;
    if let Some(program) = program_of_shim(&shim, dir) {
        return Some((program, Vec::new()));
    }
    let script = ["pnpm.mjs", "pnpm.cjs"]
        .iter()
        .map(|name| dir.join("node_modules").join("pnpm").join("bin").join(name))
        .find(|file| file.is_file())?;
    let node = Some(dir.join("node.exe"))
        .filter(|n| n.is_file())
        .or_else(|| on_path(env, "node"))?;
    Some((node, vec![script.into_os_string()]))
}

/// The `pnpm.exe` a `pnpm.cmd` in `dir` starts: a quoted path below its own folder (`"%~dp0\...\pnpm.exe"`).
fn program_of_shim(shim: &str, dir: &Path) -> Option<PathBuf> {
    shim.split('"')
        .filter_map(|part| part.strip_prefix("%~dp0"))
        .map(|rest| Path::new(rest.trim_start_matches(['\\', '/'])))
        .filter(|rest| {
            rest.file_name() == Some(OsStr::new("pnpm.exe"))
                && rest.components().all(|c| matches!(c, Component::Normal(_)))
        })
        .map(|rest| dir.join(rest))
        .find(|file| file.is_file())
}

/// The program a build leaves in `clone`.
#[must_use]
pub fn built_program(clone: &Path) -> PathBuf {
    clone
        .join("target")
        .join("release")
        .join(crate::IDENTITY.program_file())
}

impl Updater {
    /// Pull the clone of the hub and build it: the new program, which runs and names the commit that was pulled. The
    /// caller holds the lock ([`Updater::lock`]).
    ///
    /// # Errors
    ///
    /// What came of it instead: up to date, or the code of what failed. Nothing is installed.
    pub async fn build_self(&self, clone: &Path, tools: &BuildTools) -> Result<Prepared, Outcome> {
        let failed = Outcome::Failed;
        let git = self.config().tools.git.clone().ok_or(failed("no_git"))?;
        let (pnpm, pnpm_first) = tools.pnpm.clone().ok_or(failed("no_pnpm"))?;
        let cargo = tools.cargo.clone().ok_or(failed("no_cargo"))?;
        let id = SELF_ID;
        self.pull_clone(id, &git, clone).await.map_err(failed)?;

        // The program names the commit it was built from, as a rolling build does (`scripts/build-id.ps1`). The clone
        // has no changes, or it would not have been pulled.
        let args = ["rev-parse", "--short=7", "HEAD"].map(OsStr::new);
        let commit = match self
            .step(id, "checking", Step::new(&git, &args, clone))
            .await
        {
            Ok(ran) if ran.ok() => ran.lines.last().map(|l| l.trim().to_owned()),
            _ => None,
        }
        .filter(|c| is_commit(c))
        .ok_or(failed("git_failed"))?;
        if let Some(own) = &self.config().hub.build
            && same_commit(own, &commit)
        {
            self.say(
                id,
                format!("This hub was built from the newest commit of main ({commit})."),
            );
            return Err(Outcome::UpToDate);
        }

        // The interface is part of the program: it is built first.
        for (args, code) in [
            (
                &["--dir", "ui", "install", "--frozen-lockfile"][..],
                "pnpm_install_failed",
            ),
            (&["--dir", "ui", "build"][..], "ui_build_failed"),
        ] {
            let args: Vec<&OsStr> = pnpm_first
                .iter()
                .map(OsString::as_os_str)
                .chain(args.iter().map(OsStr::new))
                .collect();
            // Nobody answers a question here (pnpm asks before it makes `node_modules` anew).
            let step = Step::new(&pnpm, &args, clone).with_env("CI", Some("true"));
            self.build_step(step, code).await?;
        }
        // Without this cargo keeps the interface it embedded last time.
        std::fs::File::options()
            .write(true)
            .open(clone.join(UI_SOURCE))
            .and_then(|file| file.set_modified(SystemTime::now()))
            .map_err(|e| {
                eprintln!("{UI_SOURCE}: {e}");
                failed("cargo_failed")
            })?;
        let target = clone.join("target");
        let args = [
            "build".as_ref(),
            "--release".as_ref(),
            "--locked".as_ref(),
            "-p".as_ref(),
            "hub-desktop".as_ref(),
            // Named, or a CARGO_TARGET_DIR of the terminal would put it elsewhere.
            "--target-dir".as_ref(),
            target.as_os_str(),
        ];
        let step = Step::new(&cargo, &args, clone)
            .with_env("HUB_DESKTOP_BUILD", Some(&commit))
            .with_env("HUB_DESKTOP_RELEASE", None);
        self.build_step(step, "cargo_failed").await?;

        let program = built_program(clone);
        let version = self
            .version_of(id, &program, clone)
            .await
            .ok_or(failed("build_does_not_run"))?;
        // An older program at this place (a cargo that builds elsewhere) is not the one that was asked for.
        if !version.ends_with(&format!(" (build {commit})")) {
            return Err(failed("another_build"));
        }
        Ok(Prepared {
            program,
            dir: clone.to_path_buf(),
            version,
            scrap: None,
        })
    }

    async fn build_step(&self, step: Step, code: &'static str) -> Result<(), Outcome> {
        match self.step_in(SELF_ID, "building", step, BUILD_TIMEOUT).await {
            Ok(ran) if ran.ok() => Ok(()),
            _ => Err(Outcome::Failed(code)),
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use appkit_scratch::Scratch;

    fn touch(file: PathBuf, text: &str) -> PathBuf {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, text).unwrap();
        file
    }

    fn found(dirs: &[&Path]) -> Option<(PathBuf, Vec<OsString>)> {
        let path = std::env::join_paths(dirs).unwrap();
        find_pnpm(&Env::from_pairs([("PATH", path)]))
    }

    /// Never the `.cmd` itself: Windows would run a shell for it.
    #[test]
    fn pnpm_is_the_program_behind_the_script_of_the_first_folder_that_has_one() {
        let dir = Scratch::new("hub-selfbuild-pnpm");
        let own = dir.path().join("own");
        let npm = dir.path().join("npm");
        let node = dir.path().join("node");
        assert_eq!(found(&[&own, &npm, &node]), None);

        // The package of npm, run by the node of the PATH.
        touch(
            npm.join("pnpm.cmd"),
            r#"@"%_prog%"  "%dp0%\node_modules\pnpm\bin\pnpm.mjs" %*"#,
        );
        let script = touch(npm.join(r"node_modules\pnpm\bin\pnpm.mjs"), "");
        assert_eq!(found(&[&own, &npm, &node]), None, "no node");
        let node_exe = touch(node.join("node.exe"), "");
        assert_eq!(
            found(&[&own, &npm, &node]),
            Some((node_exe, vec![script.into_os_string()]))
        );

        // pnpm's own folder: its script names the program below it.
        let line = r#"@"%~dp0\.tools\pnpm\10\pnpm.exe"   %*"#;
        touch(own.join("pnpm.cmd"), line);
        let exe = touch(own.join(r".tools\pnpm\10\pnpm.exe"), "");
        assert_eq!(found(&[&own, &npm, &node]), Some((exe, Vec::new())));

        // A program itself.
        let plain = touch(own.join("pnpm.exe"), "");
        assert_eq!(found(&[&own, &npm, &node]), Some((plain, Vec::new())));
    }

    #[test]
    fn a_script_names_only_a_pnpm_below_its_own_folder() {
        let dir = Scratch::new("hub-selfbuild-shim");
        let bin = dir.path().join("bin");
        touch(dir.path().join("pnpm.exe"), "");
        touch(bin.join("other.exe"), "");
        for shim in [
            r#"@"%~dp0\..\pnpm.exe" %*"#,
            r#"@"%~dp0\other.exe" %*"#,
            r#"@"%~dp0\missing\pnpm.exe" %*"#,
            r"@pnpm.exe %*",
            "",
        ] {
            assert_eq!(program_of_shim(shim, &bin), None, "{shim}");
        }
    }
}
