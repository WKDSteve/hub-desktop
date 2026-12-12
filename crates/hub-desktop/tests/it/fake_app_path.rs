//! Where the tests find the fake program: next to the profile folder the test program runs from, whichever
//! layout the cargo of the machine uses for test programs.

use crate::common;

use std::path::Path;

#[test]
fn the_profile_folder_is_found_in_the_old_and_the_new_layout_of_cargo() {
    // target/debug/deps/<test>.exe: the layout of cargo up to 1.99
    let old = Path::new("C:/w/target/debug/deps/autostart_route-0123.exe");
    assert_eq!(common::profile_dir_of(old), Path::new("C:/w/target/debug"));
    // target/debug/build/<package>/<hash>/<test>.exe: cargo 1.100 (run 46313356108 of the hosted runner)
    let new = Path::new("C:/w/target/debug/build/hub-desktop/dcc7b85eacaa8a24/autostart_route.exe");
    assert_eq!(common::profile_dir_of(new), Path::new("C:/w/target/debug"));
    let release = Path::new("C:/w/target/release/build/hub-desktop/0a1b/window_program.exe");
    assert_eq!(
        common::profile_dir_of(release),
        Path::new("C:/w/target/release")
    );
    // The profile `release-test` of Cargo.toml (the release tests of the CI)
    let release_test = Path::new("C:/w/target/release-test/deps/window_program-0a1b.exe");
    assert_eq!(
        common::profile_dir_of(release_test),
        Path::new("C:/w/target/release-test")
    );
    // Any other profile, and the folder of a target triple (`--target`)
    let custom = Path::new("C:/w/target/x86_64-pc-windows-msvc/bench-fast/deps/it-0a1b.exe");
    assert_eq!(
        common::profile_dir_of(custom),
        Path::new("C:/w/target/x86_64-pc-windows-msvc/bench-fast")
    );
}

#[test]
fn the_fake_program_is_where_the_running_test_finds_it() {
    assert!(common::fake_app_exe().is_file());
}
