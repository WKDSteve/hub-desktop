//! `hub-desktop update` in a terminal: the same steps as the button of the page, what it refuses and says, the build from
//! the clone, and (on Windows) the program itself replacing the file it runs from. Every program is a stand-in, every
//! folder one of the test.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use appkit_scratch::Scratch;
use hub_desktop::channel::Channel;
use hub_desktop::config::Env;
use hub_desktop::machine::Role;
use hub_desktop::selfbuild::BuildTools;
use hub_desktop::terminal_update::{self, Place, What};
use hub_desktop::update::{Ran, Runner, SelfBuild, Step, Tools, UpdateConfig, Updater};

type Answer = Box<dyn Fn(&str, &[String]) -> Ran + Send + Sync>;

/// Stands in for every program: answers by the name of its file and its arguments.
struct Fake {
    answer: Answer,
    /// Every step, as `<program> <args...>`.
    seen: Mutex<Vec<String>>,
    steps: Mutex<Vec<Step>>,
    apart: Mutex<Vec<Step>>,
    apart_fails: bool,
}

impl Runner for Fake {
    fn run(&self, step: &Step, _timeout: Duration) -> Result<Ran, String> {
        let name = step.program.file_stem().unwrap().to_string_lossy();
        let args: Vec<String> = step
            .args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let shown = format!("{name} {}", args.join(" "));
        self.seen.lock().unwrap().push(shown);
        self.steps.lock().unwrap().push(step.clone());
        Ok((self.answer)(&name, &args))
    }

    fn run_lines(
        &self,
        step: &Step,
        timeout: Duration,
        on_line: &(dyn Fn(String) + Send + Sync),
    ) -> Result<Ran, String> {
        let ran = self.run(step, timeout)?;
        ran.lines.iter().for_each(|line| on_line(line.clone()));
        Ok(ran)
    }

    fn start_apart(&self, step: &Step) -> Result<(), String> {
        if self.apart_fails {
            return Err("no".to_owned());
        }
        self.apart.lock().unwrap().push(step.clone());
        Ok(())
    }
}

fn ran(code: i32, lines: &[&str]) -> Ran {
    Ran {
        code: Some(code),
        lines: lines.iter().map(|l| (*l).to_owned()).collect(),
        timed_out: false,
    }
}

fn ok(lines: &[&str]) -> Ran {
    ran(0, lines)
}

/// What the release of the test holds and what GitHub says of it.
#[derive(Clone, Copy)]
struct Release {
    title: &'static str,
    /// What the comparison with the hub says.
    status: &'static str,
    tampered: bool,
    attestation: (i32, &'static str),
    /// What the downloaded, the built and the installed program say to `--version`.
    version: &'static str,
    installed: &'static str,
    /// A program and its first arguments that fail.
    fails: &'static str,
    /// What `git status --porcelain` of the clone lists.
    changed: &'static [&'static str],
}

const NEW: &str = "hub-desktop 0.1.0 (build bbbbbbb)";

const NEWER: Release = Release {
    title: "Rolling build (bbbbbbb)",
    status: "ahead",
    tampered: false,
    attestation: (0, "Verification succeeded!"),
    version: NEW,
    installed: NEW,
    fails: "nothing",
    changed: &[],
};

fn answers(release: Release) -> Answer {
    Box::new(move |name, args| {
        let line = format!("{name} {}", args.join(" "));
        if line.starts_with(release.fails) {
            return ran(1, &["it failed"]);
        }
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        match (name, words.as_slice()) {
            ("gh", ["release", "view", ..]) => ok(&[release.title]),
            ("gh", ["release", "list", ..]) => ok(&["v0.3.0", "v0.1.0"]),
            ("gh", ["api", path, ..]) if path.ends_with("/compare/aaaaaaa...bbbbbbb") => {
                ok(&[release.status])
            }
            ("gh", ["release", "download", ..]) => {
                let to = words.iter().position(|w| *w == "-D").unwrap();
                let to = Path::new(words[to + 1]);
                let file = "hub-desktop-windows-x86_64.exe";
                let sums = format!("{}  {file}\n", hub_desktop::sums::hex_of(b"a hub"));
                let body: &[u8] = if release.tampered {
                    b"another"
                } else {
                    b"a hub"
                };
                std::fs::write(to.join(file), body).unwrap();
                std::fs::write(to.join("SHA256SUMS"), sums).unwrap();
                ok(&[])
            }
            ("gh", ["attestation", ..]) => ran(release.attestation.0, &[release.attestation.1]),
            ("git", ["symbolic-ref", ..]) => ok(&["main"]),
            ("git", ["rev-parse", "--short=7", "HEAD"]) => ok(&["bbbbbbb"]),
            ("git", ["status", ..]) => ok(release.changed),
            ("git", _) => ok(&[]),
            ("node" | "cargo", _) => ok(&[]),
            ("hub-desktop-windows-x86_64", ["--version"]) => ok(&[release.version]),
            // The one that is installed, and the one a build makes.
            ("hub-desktop", ["--version"]) => ok(&[release.installed]),
            ("hub-desktop-windows-x86_64" | "hub-desktop", ["install"]) => ok(&["installed"]),
            _ => ran(9, &["unexpected"]),
        }
    })
}

struct World {
    dir: Scratch,
    runner: Arc<Fake>,
    said: Arc<Mutex<Vec<String>>>,
    updater: Updater,
    place: Place,
}

#[derive(Clone, Copy)]
struct Setup {
    release: Release,
    role: Role,
    channel: Channel,
    build: Option<&'static str>,
    require_attestation: bool,
    apart_fails: bool,
}

const SETUP: Setup = Setup {
    release: NEWER,
    role: Role::Private,
    channel: Channel::Rolling,
    build: Some("aaaaaaa"),
    require_attestation: false,
    apart_fails: false,
};

fn touch(file: PathBuf) -> PathBuf {
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"old").unwrap();
    file
}

/// A machine with the hub installed, run from the installed file, and a clone of it on `main`.
fn world(name: &str, setup: Setup) -> World {
    let dir = Scratch::new(&format!("hub-terminal-{name}"));
    let at = |below: &str| dir.path().join(below);
    let runner = Arc::new(Fake {
        answer: answers(setup.release),
        seen: Mutex::default(),
        steps: Mutex::default(),
        apart: Mutex::default(),
        apart_fails: setup.apart_fails,
    });
    let said: Arc<Mutex<Vec<String>>> = Arc::default();
    let heard = Arc::clone(&said);
    let tools = Tools {
        git: Some(touch(at("tools/git.exe"))),
        gh: Some(touch(at("tools/gh.exe"))),
    };
    let cfg = UpdateConfig::new(setup.role, tools, Some(at("cfg/updates")))
        .requiring_attestation(setup.require_attestation)
        .for_hub(SelfBuild {
            channel: setup.channel,
            version: "0.1.0".to_owned(),
            build: setup.build.map(str::to_owned),
        });
    let no_env: [(&str, &str); 0] = [];
    let updater = terminal_update::updater(
        &Env::from_pairs(no_env),
        cfg,
        Arc::clone(&runner) as Arc<dyn Runner>,
        Box::new(move |line| heard.lock().unwrap().push(line.to_owned())),
    );
    let clone = at("repos/hub-desktop");
    std::fs::create_dir_all(clone.join(".git")).unwrap();
    touch(clone.join("crates/hub-desktop/src/ui.rs"));
    let program = format!("hub-desktop{}", std::env::consts::EXE_SUFFIX);
    touch(clone.join("target/release").join(&program));
    let installed = touch(at("bin").join(&program));
    let place = Place {
        running: Some(installed.clone()),
        installed: Some(installed),
        claude: false,
        elevated: Some(false),
        whoami: None,
        clone: Some(clone),
        build: BuildTools {
            pnpm: Some((at("tools/node.exe"), vec![OsString::from("pnpm.mjs")])),
            cargo: Some(at("tools/cargo.exe")),
        },
    };
    World {
        dir,
        runner,
        said,
        updater,
        place,
    }
}

impl World {
    async fn update(&self, what: What) -> Result<i32, String> {
        terminal_update::update(&self.updater, &self.place, what).await
    }

    fn seen(&self) -> Vec<String> {
        self.runner.seen.lock().unwrap().clone()
    }

    fn said(&self) -> String {
        self.said.lock().unwrap().join("\n")
    }

    /// No install was run or handed over.
    fn installed_nothing(&self) -> bool {
        self.runner.apart.lock().unwrap().is_empty()
            && self.seen().iter().all(|s| !s.ends_with(" install"))
    }
}

/// `--check` asks and does nothing else: no file, no folder, no lock, and it runs on every machine.
#[tokio::test]
async fn check_says_whether_there_is_a_newer_one_and_writes_nothing() {
    let release = |title, status, fails| Release {
        title,
        status,
        fails,
        ..NEWER
    };
    let rolling = "Rolling build (bbbbbbb)";
    let cases = [
        (
            Channel::Rolling,
            Some("aaaaaaa"),
            release(rolling, "ahead", "nothing"),
            Ok(10),
            "rolling build bbbbbbb",
        ),
        (
            Channel::Rolling,
            Some("bbbbbbb"),
            release(rolling, "", "nothing"),
            Ok(0),
            "is the newest rolling build",
        ),
        (
            Channel::Rolling,
            Some("aaaaaaa"),
            release(rolling, "behind", "nothing"),
            Ok(0),
            "is newer than the rolling build",
        ),
        (
            Channel::Rolling,
            Some("aaaaaaa"),
            release(rolling, "diverged", "nothing"),
            Ok(1),
            "cannot compare",
        ),
        (
            Channel::Rolling,
            Some("aaaaaaa"),
            release("latest", "", "nothing"),
            Ok(1),
            "names no commit",
        ),
        (
            Channel::Local,
            Some("aaaaaaadirty"),
            release(rolling, "", "nothing"),
            Ok(1),
            "changed clone",
        ),
        (
            Channel::Local,
            None,
            release(rolling, "", "nothing"),
            Ok(1),
            "names no commit",
        ),
        (
            Channel::Tag,
            None,
            release("", "", "nothing"),
            Ok(10),
            "the release v0.3.0",
        ),
        (
            Channel::Tag,
            None,
            release("", "", "gh release list"),
            Err(()),
            "did not answer",
        ),
        (
            Channel::Rolling,
            Some("aaaaaaa"),
            release("", "", "gh release view"),
            Err(()),
            "did not answer",
        ),
    ];
    for (i, (channel, build, release, code, says)) in cases.into_iter().enumerate() {
        let mut world = world(
            &format!("check-{i}"),
            Setup {
                release,
                channel,
                build,
                role: Role::Workstation,
                ..SETUP
            },
        );
        world.place.claude = true;
        world.place.elevated = Some(true);
        let done = world.update(What::Check).await;
        assert_eq!(done.clone().map_err(|_| ()), code, "{i}: {done:?}");
        let said = format!("{}\n{}", world.said(), done.err().unwrap_or_default());
        assert!(said.contains(says), "{i}: {said}");
        assert!(!world.dir.path().join("cfg").exists(), "{i}");
        assert!(world.seen().iter().all(|s| s.starts_with("gh release view")
            || s.starts_with("gh release list")
            || s.starts_with("gh api ")));
    }
}

/// Where nothing may be installed, nothing is even asked for, and the reason is said.
#[tokio::test]
async fn where_nothing_may_be_installed_nothing_is_started_and_the_reason_is_said() {
    let mut cases = vec![
        (Role::Workstation, false, Some(false), "workstation"),
        (Role::Unclear, false, Some(false), "unclear"),
    ];
    if cfg!(windows) {
        cases.push((Role::Private, true, Some(false), "Claude session"));
        cases.push((Role::Private, false, Some(true), "elevated"));
        cases.push((
            Role::Private,
            false,
            None,
            "whether this terminal is elevated",
        ));
    } else {
        cases.push((Role::Private, false, Some(false), "on Windows only"));
    }
    for (i, (role, claude, elevated, says)) in cases.into_iter().enumerate() {
        for what in [What::Release, What::Build] {
            let mut world = world(&format!("refused-{i}"), Setup { role, ..SETUP });
            world.place.claude = claude;
            world.place.elevated = elevated;
            let said = world.update(what).await.unwrap_err();
            assert!(said.starts_with("not updated: "), "{said}");
            assert!(said.contains(says), "{i}: {said}");
            assert!(world.seen().is_empty(), "{i}: {:?}", world.seen());
            assert!(world.installed_nothing());
            assert!(!world.dir.path().join("cfg").exists(), "{i}");
        }
    }
}

mod on_windows {
    use super::*;
    use hub_desktop::update_lock;

    /// The command replaces the file it runs from: it hands the install over and ends, and says where the end is seen.
    #[tokio::test]
    #[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
    async fn from_the_installed_file_the_install_is_handed_over_after_the_checks_of_the_page() {
        let world = world("over", SETUP);
        assert_eq!(world.update(What::Release).await, Ok(0));
        let seen = world.seen();
        let starts = [
            "gh release view latest -R WKDSteve/hub-desktop ",
            "gh api repos/WKDSteve/hub-desktop/compare/aaaaaaa...bbbbbbb ",
            "gh release download latest -R WKDSteve/hub-desktop -p SHA256SUMS -p hub-desktop-windows-x86_64.exe -D ",
            "gh attestation verify ",
            "hub-desktop-windows-x86_64 --version",
        ];
        assert_eq!(seen.len(), starts.len(), "{seen:?}");
        for (step, start) in seen.iter().zip(starts) {
            assert!(step.starts_with(start), "{step}");
        }
        assert!(seen[3]
            .ends_with("--signer-workflow WKDSteve/hub-desktop/.github/workflows/rolling.yml"));
        let apart = world.runner.apart.lock().unwrap().clone();
        assert_eq!(apart.len(), 1);
        assert_eq!(apart[0].args, ["install"]);
        // The install runs from the download, which stays for it.
        assert_eq!(std::fs::read(&apart[0].program).unwrap(), b"a hub");
        let said = world.said();
        for part in [
            "This is hub-desktop 0.1.0 (build aaaaaaa).",
            "New: hub-desktop 0.1.0 (build bbbbbbb).",
            "ends before it is done",
            "`hub-desktop --version`",
        ] {
            assert!(said.contains(part), "{part}: {said}");
        }
        assert!(!said.contains("Installed:"), "{said}");
        // Until a hub starts, nobody else updates.
        let again = world.update(What::Release).await.unwrap_err();
        assert!(again.contains("another update runs"), "{again}");
        assert_eq!(world.runner.apart.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    #[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
    async fn an_install_that_cannot_be_started_apart_leaves_no_lock_and_no_download() {
        let world = world(
            "over-fails",
            Setup {
                apart_fails: true,
                ..SETUP
            },
        );
        let said = world.update(What::Release).await.unwrap_err();
        assert!(said.contains("the install failed"), "{said}");
        let work = world.dir.path().join("cfg/updates");
        assert_eq!(folders(&work), 0);
        update_lock::take(&work).unwrap();
    }

    fn folders(work: &Path) -> usize {
        std::fs::read_dir(work)
            .unwrap()
            .flatten()
            .filter(|e| e.path().is_dir())
            .count()
    }

    /// From another file it waits for the install, and believes only the installed program.
    #[tokio::test]
    #[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
    async fn from_another_file_it_waits_and_asks_the_installed_program() {
        for (name, installed, fails, says) in [
            ("wait", NEW, "nothing", Ok(0)),
            (
                "wait-other",
                "hub-desktop 0.1.0 (build aaaaaaa)",
                "nothing",
                Err("not the new one"),
            ),
            (
                "wait-fails",
                NEW,
                "hub-desktop-windows-x86_64 install",
                Err("the install failed"),
            ),
        ] {
            let release = Release {
                installed,
                fails,
                ..NEWER
            };
            let mut world = world(name, Setup { release, ..SETUP });
            world.place.running = Some(touch(world.dir.path().join("other/hub-desktop.exe")));
            let done = world.update(What::Release).await;
            match says {
                Ok(code) => {
                    assert_eq!(done, Ok(code));
                    assert!(world.said().contains(&format!("Installed: {NEW}.")));
                    let steps = world.runner.steps.lock().unwrap();
                    let asked = steps.last().unwrap();
                    assert_eq!(Some(&asked.program), world.place.installed.as_ref());
                }
                Err(why) => assert!(done.clone().unwrap_err().contains(why), "{done:?}"),
            }
            assert!(world.runner.apart.lock().unwrap().is_empty());
            let work = world.dir.path().join("cfg/updates");
            assert_eq!(folders(&work), 0, "{name}");
            update_lock::take(&work).unwrap();
        }
    }

    /// A file that is not what the release says is never started, not even for its version.
    #[tokio::test]
    #[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
    async fn a_file_that_does_not_check_is_never_started() {
        let bad = Release {
            tampered: true,
            ..NEWER
        };
        let forged = Release {
            attestation: (
                1,
                "Error: verification failed: the signer workflow does not match",
            ),
            ..NEWER
        };
        let unknown = Release {
            attestation: (1, "connection refused"),
            ..NEWER
        };
        for (name, release, require, says) in [
            ("sums", bad, false, "does not match SHA256SUMS"),
            (
                "forged",
                forged,
                false,
                "attestation of the file does not verify",
            ),
            ("required", unknown, true, "update.require_attestation"),
        ] {
            let world = world(
                name,
                Setup {
                    release,
                    require_attestation: require,
                    ..SETUP
                },
            );
            let said = world.update(What::Release).await.unwrap_err();
            assert!(said.contains(says), "{name}: {said}");
            assert!(said.ends_with("the installed hub is as it was"), "{said}");
            assert!(world.seen().iter().all(|s| s.starts_with("gh ")));
            assert!(world.installed_nothing());
        }
    }

    #[tokio::test]
    #[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
    async fn nothing_newer_changes_nothing() {
        for (name, build, status) in [("same", "bbbbbbb", ""), ("ahead", "aaaaaaa", "behind")] {
            let release = Release { status, ..NEWER };
            let world = world(
                name,
                Setup {
                    release,
                    build: Some(build),
                    ..SETUP
                },
            );
            assert_eq!(world.update(What::Release).await, Ok(0));
            assert!(world.said().contains("nothing was changed"), "{name}");
            assert!(world.seen().iter().all(|s| !s.contains(" download ")));
            assert!(world.installed_nothing());
        }
    }

    #[tokio::test]
    #[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
    async fn a_local_build_names_the_build_from_the_clone_instead() {
        let world = world(
            "local",
            Setup {
                channel: Channel::Local,
                build: None,
                ..SETUP
            },
        );
        let said = world.update(What::Release).await.unwrap_err();
        assert!(said.contains("hub-desktop update --build"), "{said}");
        assert!(world.seen().is_empty());
    }

    #[tokio::test]
    #[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
    async fn while_another_update_runs_nothing_is_started() {
        let world = world("busy", SETUP);
        let held = update_lock::take(&world.dir.path().join("cfg/updates")).unwrap();
        for what in [What::Release, What::Build] {
            let said = world.update(what).await.unwrap_err();
            assert!(said.contains("another update runs"), "{said}");
        }
        assert!(world.seen().is_empty());
        drop(held);
        assert_eq!(world.update(What::Release).await, Ok(0));
    }

    /// A Windows that is asked (`whoami`) and says high integrity: nothing is installed.
    #[tokio::test]
    #[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
    async fn the_integrity_level_decides_when_nothing_else_says_it() {
        for (name, level, installs) in [("medium", "8192", true), ("high", "12288", false)] {
            let mut world = world(name, SETUP);
            world.place.elevated = None;
            world.place.whoami = Some(PathBuf::from(r"C:\Windows\System32\whoami.exe"));
            let rest = answers(NEWER);
            let line = format!("\"x\",\"Label\",\"S-1-16-{level}\",\"\"");
            let runner = Arc::new(Fake {
                answer: Box::new(move |name, args| {
                    if name == "whoami" {
                        return ok(&[&line]);
                    }
                    rest(name, args)
                }),
                seen: Mutex::default(),
                steps: Mutex::default(),
                apart: Mutex::default(),
                apart_fails: false,
            });
            let no_env: [(&str, &str); 0] = [];
            let updater = terminal_update::updater(
                &Env::from_pairs(no_env),
                world.updater.config().clone(),
                Arc::clone(&runner) as Arc<dyn Runner>,
                Box::new(|_| {}),
            );
            let done = terminal_update::update(&updater, &world.place, What::Release).await;
            assert_eq!(done.is_ok(), installs, "{name}: {done:?}");
            assert_eq!(runner.seen.lock().unwrap()[0], "whoami /groups /fo csv /nh");
            assert_eq!(runner.apart.lock().unwrap().len(), usize::from(installs));
        }
    }

    /// The steps of `scripts/build-install.ps1`, by argv: the pull, the interface, the program that names the commit.
    #[tokio::test]
    #[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
    async fn build_pulls_the_clone_and_builds_what_it_installs() {
        let mut world = world("build", SETUP);
        let clone = world.place.clone.clone().unwrap();
        let ui = clone.join("crates/hub-desktop/src/ui.rs");
        let old = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        std::fs::File::options()
            .write(true)
            .open(&ui)
            .and_then(|f| f.set_modified(old))
            .unwrap();
        assert_eq!(world.update(What::Build).await, Ok(0));
        let target = clone.join("target");
        assert_eq!(
            world.seen(),
            [
                "git symbolic-ref --quiet --short HEAD".to_owned(),
                "git status --porcelain --untracked-files=no".to_owned(),
                "git rev-parse HEAD".to_owned(),
                "git pull --ff-only".to_owned(),
                "git rev-parse HEAD".to_owned(),
                "git rev-parse --short=7 HEAD".to_owned(),
                "node pnpm.mjs --dir ui install --frozen-lockfile".to_owned(),
                "node pnpm.mjs --dir ui build".to_owned(),
                format!(
                    "cargo build --release --locked -p hub-desktop --target-dir {}",
                    target.display()
                ),
                "hub-desktop --version".to_owned(),
            ]
        );
        assert!(std::fs::metadata(&ui).unwrap().modified().unwrap() > old);
        {
            let steps = world.runner.steps.lock().unwrap();
            assert!(steps.iter().all(|s| s.cwd == clone));
            let cargo = &steps[8];
            assert_eq!(
                cargo.env,
                [
                    ("HUB_DESKTOP_BUILD".into(), Some("bbbbbbb".into())),
                    ("HUB_DESKTOP_RELEASE".into(), None),
                ]
            );
            let apart = world.runner.apart.lock().unwrap();
            assert_eq!(apart.len(), 1);
            assert_eq!(apart[0].program, target.join("release/hub-desktop.exe"));
            assert_eq!(apart[0].args, ["install"]);
        }

        // A build of a clone runs from its target: it would build over itself.
        world.place.running = Some(target.join("release/hub-desktop.exe"));
        drop(update_lock::after_hand_over(&world.dir.path().join("cfg/updates")).unwrap());
        let said = world.update(What::Build).await.unwrap_err();
        assert!(said.contains("the file the build writes"), "{said}");
    }

    #[tokio::test]
    #[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
    async fn a_step_of_the_build_that_fails_installs_nothing_and_ends_the_steps() {
        for (i, (fails, says, steps)) in [
            ("git symbolic-ref", "not on main", 1),
            ("git status", "git failed", 2),
            ("git pull", "the pull failed", 4),
            ("git rev-parse --short", "git failed", 6),
            ("node pnpm.mjs --dir ui install", "pnpm install failed", 7),
            ("node pnpm.mjs --dir ui build", "interface failed", 8),
            ("cargo", "cargo build failed", 9),
            ("hub-desktop --version", "does not run", 10),
        ]
        .into_iter()
        .enumerate()
        {
            let release = Release { fails, ..NEWER };
            let world = world(&format!("build-fails-{i}"), Setup { release, ..SETUP });
            let said = world.update(What::Build).await.unwrap_err();
            assert!(said.contains(says), "{fails}: {said}");
            assert!(said.ends_with("the installed hub is as it was"), "{said}");
            assert_eq!(world.seen().len(), steps, "{fails}: {:?}", world.seen());
            assert!(world.installed_nothing());
        }
    }

    #[tokio::test]
    #[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
    async fn build_leaves_a_clone_with_local_changes_and_the_installed_hub_alone() {
        let release = Release {
            changed: &[" M crates/hub-desktop/src/lib.rs"],
            ..NEWER
        };
        let world = world("build-dirty", Setup { release, ..SETUP });
        let said = world.update(What::Build).await.unwrap_err();
        assert!(said.contains("the clone has local changes"), "{said}");
        assert!(said.ends_with("the installed hub is as it was"), "{said}");
        assert_eq!(
            world.seen(),
            [
                "git symbolic-ref --quiet --short HEAD",
                "git status --porcelain --untracked-files=no",
            ]
        );
        assert!(world.installed_nothing());
    }

    #[tokio::test]
    #[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
    async fn a_build_that_is_not_the_commit_or_not_newer_is_not_installed() {
        let release = Release {
            installed: "hub-desktop 0.1.0 (build ccccccc)",
            ..NEWER
        };
        let other = world("build-other", Setup { release, ..SETUP });
        let said = other.update(What::Build).await.unwrap_err();
        assert!(said.contains("not the one that was built"), "{said}");
        assert!(other.installed_nothing());

        let build = Some("bbbbbbb");
        let same = world("build-same", Setup { build, ..SETUP });
        assert_eq!(same.update(What::Build).await, Ok(0));
        assert!(same.said().contains("newest commit of main"));
        assert!(same.seen().iter().all(|s| s.starts_with("git ")));
        assert!(same.installed_nothing());

        let mut gone = world("build-no-clone", SETUP);
        gone.place.clone = Some(gone.dir.path().join("missing"));
        let said = gone.update(What::Build).await.unwrap_err();
        assert!(said.contains("REPOS_DIR"), "{said}");
    }

    /// The program itself, in folders of the test: `gh` is the stand-in, the release is this program with one more byte.
    /// No hub runs, so none is started.
    mod the_program {
        use super::super::touch;
        use crate::common::{fake_app_exe, free_port, starts_of};
        use appkit_scratch::Scratch;
        use std::path::{Path, PathBuf};
        use std::process::{Command, Output, Stdio};
        use std::time::{Duration, Instant};

        const FILE: &str = "hub-desktop-windows-x86_64.exe";

        struct Machine {
            dir: Scratch,
            installed: PathBuf,
            new: Vec<u8>,
        }

        fn machine(name: &str) -> Machine {
            let dir = Scratch::new(name);
            let gh = touch(dir.path().join("tools/gh.exe"));
            std::fs::copy(fake_app_exe(), &gh).unwrap();
            let program = Path::new(env!("CARGO_BIN_EXE_hub-desktop"));
            let installed = touch(dir.path().join("bin/hub-desktop.exe"));
            std::fs::copy(program, &installed).unwrap();
            let mut new = std::fs::read(program).unwrap();
            new.push(0);
            let file = touch(dir.path().join("tools/release").join(FILE));
            std::fs::write(&file, &new).unwrap();
            let sums = format!("{}  {FILE}\n", hub_desktop::sums::hex_of(&new));
            std::fs::write(file.with_file_name("SHA256SUMS"), sums).unwrap();
            std::fs::create_dir_all(dir.path().join("config")).unwrap();
            Machine {
                dir,
                installed,
                new,
            }
        }

        impl Machine {
            fn at(&self, below: &str) -> PathBuf {
                self.dir.path().join(below)
            }

            fn run(&self, program: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
                let mut cmd = Command::new(program);
                cmd.args(args)
                    .env("HUB_DESKTOP_CONFIG_DIR", self.at("config"))
                    .env("HUB_DESKTOP_PORT", free_port().to_string())
                    .env("HUB_DESKTOP_WEB_PORT", free_port().to_string())
                    .env("HUB_DESKTOP_NO_LAUNCH", "1")
                    .env("HUB_DESKTOP_NO_LOGIN_SYNC", "1")
                    .env("HUB_DESKTOP_INSTALL_DIR", self.at("bin"))
                    .env("APPKIT_FAMILY_DIR", self.at("family"))
                    .env("HUB_DESKTOP_CHANNEL", "rolling")
                    .env("HUB_DESKTOP_ELEVATED", "0")
                    .env("NVIM_MACHINE_ROLE", "default")
                    .env("REPOS_DIR", self.at("repos"))
                    .env("LOCALAPPDATA", self.at("no-local"))
                    .env("PROGRAMFILES", self.at("no-program-files"))
                    .env("APPDATA", self.at("no-roaming"))
                    .env("USERPROFILE", self.at("no-home"))
                    .env("PATH", self.at("tools"))
                    .env_remove("CLAUDECODE")
                    .stdin(Stdio::null());
                for (name, value) in env {
                    cmd.env(name, value);
                }
                cmd.output().unwrap()
            }

            fn is_new(&self) -> bool {
                std::fs::read(&self.installed).is_ok_and(|b| b == self.new)
            }
        }

        fn both(out: &Output) -> String {
            format!(
                "{:?}\n{}\n{}",
                out.status,
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            )
        }

        #[test]
        #[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
        fn replaces_the_file_it_runs_from() {
            let machine = machine("hub-terminal-e2e-self");
            let out = machine.run(&machine.installed, &["update"], &[]);
            assert!(out.status.success(), "{}", both(&out));
            assert!(both(&out).contains("ends before it is done"));
            let end = Instant::now() + Duration::from_secs(30);
            while !machine.is_new() {
                assert!(Instant::now() < end, "not replaced: {}", both(&out));
                std::thread::sleep(Duration::from_millis(50));
            }
            // The install makes the command as its last step: only then the folder of the test may go.
            let starter = machine.at("family/bin/hub-desktop.cmd");
            while !starter.is_file() {
                assert!(Instant::now() < end, "no command");
                std::thread::sleep(Duration::from_millis(50));
            }
        }

        #[test]
        #[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
        fn run_from_another_file_it_waits_until_it_is_installed() {
            let machine = machine("hub-terminal-e2e-other");
            let other = Path::new(env!("CARGO_BIN_EXE_hub-desktop"));
            let out = machine.run(other, &["update"], &[]);
            assert!(out.status.success(), "{}", both(&out));
            let said = both(&out);
            let version = hub_desktop::version_line();
            assert!(said.contains(&format!("This is {version}.")), "{said}");
            assert!(said.contains(&format!("Installed: {version}.")), "{said}");
            assert!(machine.is_new(), "{said}");
        }

        #[test]
        #[cfg_attr(not(windows), ignore = "n/a: the hub installs a build only on Windows")]
        fn refuses_with_a_word_and_an_exit_code() {
            let machine = machine("hub-terminal-e2e-refuses");
            for (name, value, says) in [
                ("NVIM_MACHINE_ROLE", "workstation", "on the workstation"),
                ("NVIM_MACHINE_ROLE", "wrkstation", "is unclear"),
                ("CLAUDECODE", "1", "a Claude session"),
                ("HUB_DESKTOP_ELEVATED", "1", "is elevated"),
                ("HUB_DESKTOP_CHANNEL", "local", "update --build"),
            ] {
                let out = machine.run(&machine.installed, &["update"], &[(name, value)]);
                assert_eq!(out.status.code(), Some(1), "{}", both(&out));
                let said = String::from_utf8_lossy(&out.stderr);
                assert!(said.contains(says), "{name}: {}", both(&out));
            }
            assert!(!machine.is_new());
            assert!(starts_of(&machine.at("tools/gh.exe")).is_empty());
        }
    }
}
