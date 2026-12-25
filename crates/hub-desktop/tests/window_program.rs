//! The release build is a window program: Windows opens no console window for the link, the login entry or a
//! double click (appkit `docs/PROCESSES.md`, "A hub is a window program"). A debug build stays a console
//! program on purpose, so the attribute is proven only by a release profile (`cargo test --profile release-test`,
//! a step of the CI).
#[cfg(windows)]
use appkit_testkit::window_program::{subsystem, CONSOLE, WINDOW};

#[cfg(windows)]
#[test]
fn the_release_build_is_a_window_program_and_a_debug_build_a_console_program() {
    let exe = std::fs::read(env!("CARGO_BIN_EXE_hub-desktop")).unwrap();
    let want = if cfg!(debug_assertions) {
        CONSOLE
    } else {
        WINDOW
    };
    assert_eq!(subsystem(&exe), Some(want));
}

/// Shown as ignored where there is no such attribute, instead of an empty program that looks like a pass.
#[cfg(not(windows))]
#[test]
#[ignore = "n/a: only Windows tells window and console programs apart"]
fn the_release_build_is_a_window_program_and_a_debug_build_a_console_program() {}
