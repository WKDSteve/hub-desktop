//! The links of the hub follow the number of installed apps (`linkicon.rs`): against links in a
//! folder of the test, never the desktop or the Start menu of the person.

use std::path::{Path, PathBuf};

use appkit_hub::shell_link::{self, Icon, Link};
use appkit_scratch::Scratch;
use hub_desktop::linkicon::{Done, LinkIcons};

fn link_to(target: &Path) -> Link {
    Link {
        target: target.to_string_lossy().into_owned(),
        arguments: "start --open".to_owned(),
        working_dir: target
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default(),
        description: "hub-desktop: start the hub and open the page".to_owned(),
        show_command: 7,
    }
}

fn icon_of(link: &Path) -> Option<Icon> {
    shell_link::icon(&std::fs::read(link).unwrap())
}

struct Machine {
    _dir: Scratch,
    program: PathBuf,
    desktop: PathBuf,
    start_menu: PathBuf,
}

/// A program and its two links, as `install` puts them.
fn machine(name: &str) -> Machine {
    let dir = Scratch::new(name);
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let program = bin.join("hub-desktop.exe");
    std::fs::write(&program, b"").unwrap();
    let desktop = dir.join("Desktop").join("Hub.lnk");
    let start_menu = dir.join("Programs").join("hub-desktop.lnk");
    for link in [&desktop, &start_menu] {
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        shell_link::write(link, &link_to(&program)).unwrap();
    }
    Machine {
        _dir: dir,
        program,
        desktop,
        start_menu,
    }
}

fn spokes_icon(program: &Path, spokes: i32) -> Icon {
    Icon {
        file: program.to_string_lossy().into_owned(),
        index: spokes,
    }
}

#[test]
fn the_links_show_the_spokes_of_the_installed_apps_and_change_only_with_them() {
    let m = machine("linkicon-follow");
    let icons = LinkIcons::new(
        vec![m.desktop.clone(), m.start_menu.clone()],
        m.program.clone(),
    );

    let done = icons.follow(3);
    assert_eq!(
        done,
        [
            Done::Named(m.desktop.clone(), 3),
            Done::Named(m.start_menu.clone(), 3)
        ]
    );
    assert_eq!(icon_of(&m.desktop), Some(spokes_icon(&m.program, 3)));
    assert_eq!(icon_of(&m.start_menu), Some(spokes_icon(&m.program, 3)));

    // The same number: the links are not touched, not even read (one taken away stays away).
    std::fs::remove_file(&m.start_menu).unwrap();
    assert_eq!(icons.follow(3), []);
    assert!(!m.start_menu.exists());

    // Another number: the link there follows, the one taken away is not made again.
    assert_eq!(icons.follow(4), [Done::Named(m.desktop.clone(), 4)]);
    assert_eq!(icon_of(&m.desktop), Some(spokes_icon(&m.program, 4)));
    assert!(!m.start_menu.exists());
}

#[test]
fn no_app_shows_five_spokes_and_more_than_ten_show_ten() {
    let m = machine("linkicon-bounds");
    let icons = LinkIcons::new(vec![m.desktop.clone()], m.program.clone());
    icons.follow(0);
    assert_eq!(icon_of(&m.desktop), Some(spokes_icon(&m.program, 5)));
    icons.follow(12);
    assert_eq!(icon_of(&m.desktop), Some(spokes_icon(&m.program, 10)));
    // Eleven are ten spokes as well: nothing to write.
    assert_eq!(icons.follow(11), []);
    icons.follow(1);
    assert_eq!(icon_of(&m.desktop), Some(spokes_icon(&m.program, 1)));
}

#[test]
fn a_link_of_another_program_or_of_another_copy_is_left_alone() {
    let m = machine("linkicon-theirs");
    // A link of the person's own under the name of the hub.
    let editor = m.program.with_file_name("editor.exe");
    shell_link::write(&m.desktop, &link_to(&editor)).unwrap();
    // A link to a program of the same name in another folder (an installed hub, while this one
    // runs from a build folder).
    let other = m
        .program
        .parent()
        .unwrap()
        .join("other")
        .join("hub-desktop.exe");
    shell_link::write(&m.start_menu, &link_to(&other)).unwrap();
    let before = [
        std::fs::read(&m.desktop).unwrap(),
        std::fs::read(&m.start_menu).unwrap(),
    ];

    let icons = LinkIcons::new(
        vec![m.desktop.clone(), m.start_menu.clone()],
        m.program.clone(),
    );
    assert_eq!(icons.follow(2), []);
    assert_eq!(std::fs::read(&m.desktop).unwrap(), before[0]);
    assert_eq!(std::fs::read(&m.start_menu).unwrap(), before[1]);
}

#[test]
fn a_link_that_is_not_there_is_not_made_and_a_file_that_is_no_link_stays() {
    let m = machine("linkicon-missing");
    std::fs::remove_file(&m.desktop).unwrap();
    std::fs::write(&m.start_menu, b"just text").unwrap();
    let icons = LinkIcons::new(
        vec![m.desktop.clone(), m.start_menu.clone()],
        m.program.clone(),
    );
    assert_eq!(icons.follow(6), []);
    assert!(!m.desktop.exists());
    assert_eq!(std::fs::read(&m.start_menu).unwrap(), b"just text");
}

/// A link that cannot be written is a failure of that link, not of the hub: the other one is
/// written, and the number is not tried again until it changes.
#[cfg(windows)]
#[test]
fn a_link_that_cannot_be_written_is_a_note_and_the_others_follow() {
    let m = machine("linkicon-readonly");
    let mut permissions = std::fs::metadata(&m.desktop).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&m.desktop, permissions.clone()).unwrap();

    let icons = LinkIcons::new(
        vec![m.desktop.clone(), m.start_menu.clone()],
        m.program.clone(),
    );
    let done = icons.follow(7);
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    std::fs::set_permissions(&m.desktop, permissions).unwrap();

    assert!(
        matches!(&done[..], [Done::Failed(link, _), Done::Named(other, 7)] if *link == m.desktop && *other == m.start_menu),
        "{done:?}"
    );
    assert_eq!(icon_of(&m.desktop), None);
    assert_eq!(icons.follow(7), []);
}
