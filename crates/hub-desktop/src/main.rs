//! The commands of hub-desktop: those every hub app shares (`appkit_hub::cli`: `start`, `stop`/`quit`, `restart`,
//! `status`, `open`, `link`, `logs`, `paths`, `version`, `help`) and its own (`serve`, `tray`, `autostart`, `install`,
//! `update`, `uninstall`). Without an argument (a double click, or the link that `install` makes) it starts the hub in the
//! background (on Windows with its icon in the notification area) and opens the browser.
//!
//! Exit codes: 0 done, 1 failed (`status`: the hub does not run), 2 wrong arguments; `update --check`: 10 there is
//! a newer version.
//!
//! The release build is a window program (appkit `docs/PROCESSES.md`, "A hub is a window program"): Windows
//! opens no console window for the link or a double click, and from a terminal it attaches to the terminal's
//! console. A debug build stays a console program.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use appkit_core::console::Console;
use appkit_hub::background::Background;
use appkit_hub::program::{self, Failed, Program, Step, Words};
use hub_desktop::app::{self, ServeOptions};
use hub_desktop::family_cli;
use hub_desktop::terminal_update::{self, What};
use hub_desktop::{background, IDENTITY};

/// The commands of hub-desktop that are not common to the hub apps, with what they do.
const OWN: [(&str, &str); 10] = [
    (
        "start",
        "  hub-desktop start --all                  also start the hubs of the apps of the kit that are
                                           installed (tasks, rules, testing, telemetry, pult; each in
                                           the background, without a page; one that is not set up
                                           waits for its first start in its page)\n",
    ),
    (
        "stop",
        "  hub-desktop stop --all                   also ask the hubs of the other apps that run to stop\n",
    ),
    (
        "apps",
        "  hub-desktop apps [--json]                every app of the catalog: installed, running, port,
                                           start with the login, its command in the terminal, and
                                           the version of a hub that runs\n",
    ),
    (
        "cli",
        "  hub-desktop cli status [--json]          the commands of the family in the terminal (`tasks-desktop`,
                                           ...): one per app that is installed, whether its starter is
                                           as it should be, and whether the folder is on the PATH; exit
                                           code 1 when something is not
  hub-desktop cli repair [--no-path]       make the commands of all apps that are installed and take away
                                           those of apps that are gone (`install` does the same step);
                                           --no-path leaves the PATH of your user alone\n",
    ),
    (
        "serve",
        "  hub-desktop serve [--port <1024-65535>]  run the hub in this terminal until Ctrl-C\n",
    ),
    (
        "tray",
        "  hub-desktop tray                         run the hub with its icon in the notification area
                                           (Windows): open the page, open and stop the other hubs,
                                           quit; it starts the hubs of start_with_hub in config.json\n",
    ),
    (
        "autostart",
        "  hub-desktop autostart on|off|status      start hub-desktop with your login; on takes over the
                                           login entries of tasks, rules and testing (their hubs
                                           then start with hub-desktop: start_with_hub)\n",
    ),
    (
        "install",
        "  hub-desktop install [--shortcut] [--no-path]
                                           copy this program to a fixed place (a build then does
                                           not fight the running hub for the file) and make the
                                           command `hub-desktop` for every new terminal; the Start
                                           menu gets a link, --shortcut adds one on the desktop;
                                           --no-path leaves the PATH of your user alone\n",
    ),
    (
        "update",
        "  hub-desktop update                       install the newest version of the hub (as `Update the hub` in
                                           the page): download with gh, check, install; the hub that
                                           runs is stopped and started again (Windows, private machine)
  hub-desktop update --check               only say whether there is a newer version; exit code 0 no,
                                           10 yes, 1 it cannot be told
  hub-desktop update --build               pull the clone ($REPOS_DIR/hub-desktop, on main, without local
                                           changes), build it and install that\n",
    ),
    (
        "uninstall",
        "  hub-desktop uninstall [--purge-settings] stop the hub and take away what install made;
                                           --purge-settings also removes the settings; the program
                                           file is left for the script\n",
    ),
];

/// What the program says about itself.
const WORDS: Words = Words {
    identity: &IDENTITY,
    own: &OWN,
    also: &[],
    after: "\nOn Windows the hub in the background has its icon in the notification area (tray); elsewhere it ends
itself 10 minutes after the last page closed, unless it starts with your login or keep_running is set
in config.json. A hub that `start --open` or `open` started is stopped again when the page cannot be
opened. Exit codes: 0 done, 1 failed (status: the hub does not run), 2 wrong arguments.",
};

/// hub-desktop as a program; the common commands are the kit's (`appkit_hub::program`).
struct Hub;

impl Program for Hub {
    fn app(&self) -> &Background<'static> {
        &background::APP
    }

    fn words(&self) -> Words {
        WORDS
    }

    fn version_line(&self) -> String {
        hub_desktop::version_line()
    }

    fn link(&self) -> Step<'_, Result<String, String>> {
        Box::pin(app::open())
    }

    fn own<'a>(&'a self, args: &'a [String]) -> Step<'a, Result<i32, Failed>> {
        Box::pin(run_own(args))
    }

    /// On Windows the hub in the background has its icon.
    fn start(&self) -> Step<'_, Result<String, String>> {
        Box::pin(background::start())
    }

    /// A console of its own (a debug build) is a window the hub can run in; a window program has none.
    fn click(&self, console: Console) -> Step<'_, Result<(), String>> {
        if console == Console::Own {
            Box::pin(app::click())
        } else {
            self.start_and_open()
        }
    }
}

/// `start --all`, `stop --all`, `apps`, `cli status` and `cli repair`: what looks after the apps of the family (see
/// `family_cli`). A function of its own, so that the futures it makes are not in the frame of the commands that run for
/// long: in a debug build every future a function makes has its room in the frame for as long as the function runs, and
/// the main thread of Windows has 1 MB.
async fn run_family(args: &[String]) -> Result<i32, Failed> {
    match args {
        [start, all] if start == "start" && all == "--all" => {
            // hub-desktop itself first (the icon starts the hubs of `start_with_hub`), then the other hubs of the kit.
            print!("{}", Box::pin(background::start()).await?);
            let env = hub_desktop::config::Env::from_process();
            print!("{}", Box::pin(family_cli::start_all(&env)).await?);
        }
        [stop, all] if stop == "stop" && all == "--all" => {
            // The others first: they are asked, and the hub that is left says so when it goes.
            let env = hub_desktop::config::Env::from_process();
            print!("{}", Box::pin(family_cli::stop_all(&env)).await?);
            print!("{}", Box::pin(background::stop()).await?);
        }
        [apps] if apps == "apps" => print_apps(false).await,
        [apps, json] if apps == "apps" && json == "--json" => print_apps(true).await,
        [cli, repair, rest @ ..]
            if cli == "cli" && repair == "repair" && (rest.is_empty() || rest == ["--no-path"]) =>
        {
            let env = hub_desktop::config::Env::from_process();
            let found = Box::pin(family_cli::wanted(&env)).await;
            let said = family_cli::repair(&env, &found, false, rest.is_empty())?;
            if said.is_empty() {
                println!("nothing to make here (a test of the program asks for no change to the machine)");
            } else {
                print!("{said}");
            }
        }
        [cli, status] if cli == "cli" && status == "status" => return cli_status(false).await,
        [cli, status, json] if cli == "cli" && status == "status" && json == "--json" => {
            return cli_status(true).await;
        }
        _ => return Err(WORDS.wrong()),
    }
    Ok(0)
}

/// The table `apps`, as text or as a document.
async fn print_apps(json: bool) {
    let env = hub_desktop::config::Env::from_process();
    let rows = Box::pin(family_cli::apps(&env)).await;
    if json {
        println!("{}", serde_json::json!({ "apps": rows }));
    } else {
        print!("{}", family_cli::apps_text(&rows));
    }
}

/// `cli status`: the report, and exit code 1 when a command is not as it should be.
async fn cli_status(json: bool) -> Result<i32, Failed> {
    let env = hub_desktop::config::Env::from_process();
    let found = Box::pin(family_cli::wanted(&env)).await;
    let report = family_cli::status(&env, &found);
    if json {
        let mut doc = serde_json::to_value(&report).unwrap_or_default();
        doc["ok"] = report.healthy().into();
        println!("{doc}");
    } else {
        print!("{}", report.text());
    }
    Ok(i32::from(!report.healthy()))
}

/// The commands of hub-desktop itself (`tray` runs in `main`, on the main thread); the exit code when one ran.
async fn run_own(args: &[String]) -> Result<i32, Failed> {
    let Some((command, rest)) = args.split_first() else {
        return Err(WORDS.wrong());
    };
    match command.as_str() {
        // What looks after the whole family has a function of its own: its futures would sit in the frame of this one,
        // which `serve` and `install` run in.
        "start" | "stop" | "apps" | "cli" => return Box::pin(run_family(args)).await,
        "serve" => {
            let port = program::port_words(&WORDS, rest)?;
            // The commands that run long are boxed where they are made, as in the other apps of the family: in a
            // debug build the future of a command made inline has its room in the frame of this function, and the
            // main thread of Windows has 1 MB (the family commands overflowed it here once, see `run_family`).
            Box::pin(app::serve(ServeOptions {
                port,
                open: false,
                alone: true,
            }))
            .await?;
        }
        "install" => {
            let mut opts = background::install_options(false);
            for arg in rest {
                if arg == "--shortcut" && !opts.shortcut {
                    opts.shortcut = true;
                } else if !opts.take_word(arg) {
                    return Err(WORDS.wrong());
                }
            }
            print!("{}", Box::pin(background::install(opts)).await?);
        }
        "update" => {
            let what = match rest {
                [] => What::Release,
                [flag] if flag == "--check" => What::Check,
                [flag] if flag == "--build" => What::Build,
                _ => return Err(WORDS.wrong()),
            };
            let env = hub_desktop::config::Env::from_process();
            return Ok(Box::pin(terminal_update::run(&env, what)).await?);
        }
        "uninstall" => {
            let opts = program::uninstall_words(&WORDS, rest)?;
            print!("{}", Box::pin(background::uninstall(opts)).await?);
        }
        "autostart" => {
            let what = program::autostart_word(&WORDS, rest)?;
            let dir = appkit_hub::instance::config_folder(
                &hub_desktop::config::Env::from_process(),
                &hub_desktop::IDENTITY,
            )?;
            print!(
                "{}",
                hub_desktop::login::autostart(&dir, what, &hub_desktop::login::SystemLogin)?
            );
        }
        _ => return Err(WORDS.wrong()),
    }
    Ok(0)
}

fn main() {
    // First, before the runtime and the console: on Linux and macOS this program is also the watcher of the process
    // group of each child it starts (started with `--appkit-child-watcher`, it only waits and never returns here);
    // docs/PROCESSES.md of appkit.
    appkit_core::child::watcher_main();
    // Before the first line is written.
    let name = IDENTITY.binary;
    let (console, args) = program::begin(name);
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            let failed = Failed::from(format!("no runtime: {e}"));
            return program::end(name, Err(failed), false, console);
        }
    };
    // The icon needs the main thread for the messages of the system; the hub runs on the runtime's.
    let result = if args.len() == 1 && args[0] == "tray" {
        tray(rt).map(|()| 0).map_err(Failed::from)
    } else {
        rt.block_on(program::run(&Hub, &args, console))
    };
    program::end(name, result, args.is_empty(), console);
}

#[cfg(windows)]
fn tray(rt: tokio::runtime::Runtime) -> Result<(), String> {
    hub_desktop::tray::run(rt)
}

#[cfg(not(windows))]
fn tray(_rt: tokio::runtime::Runtime) -> Result<(), String> {
    Err(
        "the icon in the notification area is built for Windows only: run `hub-desktop serve`"
            .to_owned(),
    )
}
