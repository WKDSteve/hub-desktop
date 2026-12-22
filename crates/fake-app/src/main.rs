//! A program that stands in for an app the hub starts. It appends one line of JSON (its file name, its argument
//! list, its working folder, its process id) to `fake-app.log` in the folder of its own file, and ends. The log is next
//! to the program, so that every test, which has a program of its own in a folder of its own, reads only its
//! own starts. It also names the variables of its environment that end in `_STAY` (what hub-desktop sets for a hub it
//! starts with itself).
//!
//! For the runner of the updates it also takes a few options, anywhere in its arguments: `--say <text>` prints a
//! line to stdout, `--err <text>` one to stderr, `--sleep <ms>` waits, `--exit <code>` ends with that code,
//! `--env <name>` prints `<name>=<value>` (or `<unset>`), `--mark <file>` writes that file, `--spawn <file>` starts
//! itself in the background (without waiting) to write `<file>` after 1.5 s: a process the step left behind.
//! `--wait <file>` waits until that file is there (a gate the test opens): a program that is still running for sure,
//! without a time a test has to guess. It gives up after 60 s (exit 3), only so that a broken test does not leave it
//! behind for good; no test waits for that. `--wait` without a file is an error (exit 2). Every other argument is only
//! logged.
//!
//! As `gh` it downloads a release: `release download ... -D <folder>` copies every file of the folder `release` beside
//! itself into `<folder>` (a test puts there what the release has).
//!
//! On Windows it is a GUI-subsystem program: started with a console of its own (`Window::NewConsole`, what the hub
//! does for a server like an ai-desktop without its tray program) it still gets none, so the tests open no console window. On a self-hosted
//! runner such a window took the focus on every run. Its stdout and stderr still reach a pipe the caller hands it.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::io::Write;

fn main() {
    let exe = std::env::current_exe().expect("own path");
    let log = exe.with_file_name("fake-app.log");
    let args: Vec<String> = std::env::args().skip(1).collect();
    let line = serde_json::json!({
        // Its own file name: two copies in one folder (ai-desktop and its tray program) share the log.
        "exe": exe.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        "argv": args,
        "cwd": std::env::current_dir().map(|d| d.display().to_string()).unwrap_or_default(),
        "pid": std::process::id(),
        // The variables a starter set to tell a hub to stay (`<APP>_STAY`), by name.
        "stay": stay_vars(),
    });
    let mut out = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .expect("log file");
    writeln!(out, "{line}").expect("write");

    if args.starts_with(&["release".to_owned(), "download".to_owned()]) {
        download(&exe.with_file_name("release"), &args);
    }
    let mut code = 0;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let value = || rest.clone().next().cloned().unwrap_or_default();
        match arg.as_str() {
            "--say" => println!("{}", value()),
            "--err" => eprintln!("{}", value()),
            "--sleep" => std::thread::sleep(std::time::Duration::from_millis(
                value().parse().unwrap_or(0),
            )),
            "--exit" => code = value().parse().unwrap_or(1),
            "--mark" => std::fs::write(value(), b"alive").expect("mark"),
            "--wait" => wait_for(&value()),
            "--spawn" => {
                // The null device for its streams: it holds no pipe of the step, it only outlives it. Never waited
                // for: a process left behind is what the tests of the update runner look for.
                #[allow(clippy::zombie_processes)]
                std::process::Command::new(&exe)
                    .args(["--sleep", "1500", "--mark", &value()])
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                    .expect("spawn");
            }
            "--env" => println!(
                "{}={}",
                value(),
                std::env::var(value()).unwrap_or_else(|_| "<unset>".to_owned())
            ),
            _ => continue,
        }
        rest.next();
    }
    std::process::exit(code);
}

/// Copy the files of `from` into the folder that follows `-D`.
fn download(from: &std::path::Path, args: &[String]) {
    let to = args.iter().skip_while(|a| *a != "-D").nth(1);
    let to = std::path::Path::new(to.expect("-D <folder>"));
    for file in std::fs::read_dir(from).expect("the files of the release") {
        let file = file.expect("a file of the release").path();
        std::fs::copy(&file, to.join(file.file_name().expect("a name"))).expect("copy");
    }
}

/// Wait until `gate` exists; give up after 60 s (exit 3). No file, or an option in its place, is a usage error (exit 2).
fn wait_for(gate: &str) {
    if gate.is_empty() || gate.starts_with("--") {
        eprintln!("fake-app: --wait needs the file to wait for");
        std::process::exit(2);
    }
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !std::path::Path::new(gate).exists() {
        if std::time::Instant::now() >= until {
            eprintln!("fake-app: --wait {gate}: the file did not come within 60 s");
            std::process::exit(3);
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// The names of the variables that end in `_STAY`, sorted.
fn stay_vars() -> Vec<String> {
    let mut names: Vec<String> = std::env::vars_os()
        .filter_map(|(name, _)| name.into_string().ok())
        .filter(|name| name.ends_with("_STAY"))
        .collect();
    names.sort();
    names
}
