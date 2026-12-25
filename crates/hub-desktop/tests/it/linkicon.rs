//! The links of the hub follow the installed apps (`linkicon.rs`): against links and a config
//! folder of the test, never the desktop, the Start menu or the config folder of the person.

use std::path::{Path, PathBuf};

use appkit_hub::shell_link::{self, Icon, Link};
use appkit_scratch::Scratch;
use hub_desktop::hubicon::{self, Colors};
use hub_desktop::linkicon::{Done, LinkIcons, FOLDER};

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
    config: PathBuf,
    desktop: PathBuf,
    start_menu: PathBuf,
}

impl Machine {
    fn icons(&self) -> LinkIcons {
        LinkIcons::new(
            vec![self.desktop.clone(), self.start_menu.clone()],
            self.program.clone(),
            &self.config,
        )
    }

    /// The icon file of the apps `apps` (in the order of their nodes).
    fn file(&self, apps: &str) -> PathBuf {
        self.config.join(FOLDER).join(format!("hub-{apps}.ico"))
    }

    fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.config.join(FOLDER))
            .map(|d| {
                d.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }
}

/// A program, its two links as `install` puts them, and the config folder of the hub.
fn machine(name: &str) -> Machine {
    let dir = Scratch::new(name);
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let program = bin.join("hub-desktop.exe");
    std::fs::write(&program, b"").unwrap();
    let config = dir.join("config");
    std::fs::create_dir_all(&config).unwrap();
    let desktop = dir.join("Desktop").join("Hub.lnk");
    let start_menu = dir.join("Programs").join("hub-desktop.lnk");
    for link in [&desktop, &start_menu] {
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        shell_link::write(link, &link_to(&program)).unwrap();
    }
    Machine {
        _dir: dir,
        program,
        config,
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

fn file_icon(file: &Path) -> Icon {
    Icon {
        file: file.to_string_lossy().into_owned(),
        index: 0,
    }
}

#[test]
fn the_links_show_the_colours_of_the_installed_apps_and_change_only_with_them() {
    let m = machine("linkicon-follow");
    let icons = m.icons();

    let done = icons.follow(&["testing", "tasks", "pult"]);
    let file = m.file("tasks-testing-pult");
    assert_eq!(
        done,
        [
            Done::Named(m.desktop.clone(), file_icon(&file)),
            Done::Named(m.start_menu.clone(), file_icon(&file))
        ]
    );
    assert_eq!(icon_of(&m.desktop), Some(file_icon(&file)));
    assert_eq!(icon_of(&m.start_menu), Some(file_icon(&file)));
    // The file is the mark of these apps, in their colours.
    let table = Colors::built_in().unwrap();
    assert_eq!(
        std::fs::read(&file).unwrap(),
        hubicon::ico(table, &table.nodes(&["tasks", "testing", "pult"]))
    );

    // The same apps, in another order: the links are not touched, not even read (one taken away
    // stays away), and no file is written.
    std::fs::remove_file(&m.start_menu).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert_eq!(icons.follow(&["pult", "testing", "tasks"]), []);
    assert!(!m.start_menu.exists());
    assert!(!file.exists());

    // Other apps: the link there follows, the one taken away is not made again, and the file of
    // the earlier apps goes.
    std::fs::write(&file, b"old").unwrap();
    let next = m.file("tasks-testing");
    assert_eq!(
        icons.follow(&["tasks", "testing"]),
        [Done::Named(m.desktop.clone(), file_icon(&next))]
    );
    assert_eq!(icon_of(&m.desktop), Some(file_icon(&next)));
    assert!(!m.start_menu.exists());
    assert_eq!(m.files(), ["hub-tasks-testing.ico"]);
}

/// The first look after a start finds the file of the last run: one with this drawing is not
/// written again (the shell may be reading it), one with another drawing is.
#[test]
fn a_file_with_the_same_drawing_is_not_written_again_after_a_start() {
    let m = machine("linkicon-again");
    m.icons().follow(&["rules", "ai"]);
    let file = m.file("rules-ai");
    let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(946_684_800);
    let stamp = |f: &Path| {
        std::fs::File::options()
            .write(true)
            .open(f)
            .unwrap()
            .set_modified(old)
            .unwrap();
    };
    stamp(&file);

    // A new hub, the same apps: nothing to do for the links, nothing written.
    assert_eq!(m.icons().follow(&["ai", "rules"]), []);
    assert_eq!(std::fs::metadata(&file).unwrap().modified().unwrap(), old);

    // A file of another drawing is drawn anew.
    std::fs::write(&file, b"another drawing").unwrap();
    assert_eq!(m.icons().follow(&["ai", "rules"]), []);
    let table = Colors::built_in().unwrap();
    assert_eq!(
        std::fs::read(&file).unwrap(),
        hubicon::ico(table, &table.nodes(&["rules", "ai"]))
    );
}

#[test]
fn no_app_shows_the_icon_of_the_program_and_its_files_go() {
    let m = machine("linkicon-none");
    let icons = m.icons();
    icons.follow(&["ai"]);
    assert_eq!(m.files(), ["hub-ai.ico"]);
    icons.follow::<&str>(&[]);
    assert_eq!(icon_of(&m.desktop), Some(spokes_icon(&m.program, 5)));
    assert_eq!(icon_of(&m.start_menu), Some(spokes_icon(&m.program, 5)));
    assert!(m.files().is_empty());
}

#[test]
fn a_file_that_cannot_be_written_leaves_the_spokes_of_the_program() {
    let m = machine("linkicon-nofile");
    // Where the folder of the files would be lies a file.
    std::fs::write(m.config.join(FOLDER), b"in the way").unwrap();
    let icons = m.icons();
    let done = icons.follow(&["tasks", "rules", "docmap"]);
    assert!(
        matches!(
            &done[..],
            [Done::NoFile(_), Done::Named(..), Done::Named(..)]
        ),
        "{done:?}"
    );
    assert_eq!(icon_of(&m.desktop), Some(spokes_icon(&m.program, 3)));
    assert_eq!(icon_of(&m.start_menu), Some(spokes_icon(&m.program, 3)));
    assert_eq!(std::fs::read(m.config.join(FOLDER)).unwrap(), b"in the way");
    // Not tried again every minute: only when the apps change.
    assert_eq!(icons.follow(&["tasks", "rules", "docmap"]), []);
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

    assert_eq!(m.icons().follow(&["tasks", "rules"]), []);
    assert_eq!(std::fs::read(&m.desktop).unwrap(), before[0]);
    assert_eq!(std::fs::read(&m.start_menu).unwrap(), before[1]);
}

#[test]
fn a_link_that_is_not_there_is_not_made_and_a_file_that_is_no_link_stays() {
    let m = machine("linkicon-missing");
    std::fs::remove_file(&m.desktop).unwrap();
    std::fs::write(&m.start_menu, b"just text").unwrap();
    assert_eq!(m.icons().follow(&["takt"]), []);
    assert!(!m.desktop.exists());
    assert_eq!(std::fs::read(&m.start_menu).unwrap(), b"just text");
}

/// A link that cannot be written is a failure of that link, not of the hub: the other one is
/// written, the apps are not tried again until they change, and the file the link still names
/// stays.
#[test]
#[cfg_attr(
    not(windows),
    ignore = "n/a: the links the hub writes are files of Windows"
)]
fn a_link_that_cannot_be_written_is_a_note_and_the_others_follow() {
    let m = machine("linkicon-readonly");
    let icons = m.icons();
    icons.follow(&["tasks"]);
    let mut permissions = std::fs::metadata(&m.desktop).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&m.desktop, permissions.clone()).unwrap();

    let done = icons.follow(&["tasks", "streamtap"]);
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    std::fs::set_permissions(&m.desktop, permissions).unwrap();

    let file = m.file("tasks-streamtap");
    assert!(
        matches!(&done[..], [Done::Failed(link, _), Done::Named(other, icon)] if *link == m.desktop && *other == m.start_menu && *icon == file_icon(&file)),
        "{done:?}"
    );
    assert_eq!(icon_of(&m.desktop), Some(file_icon(&m.file("tasks"))));
    assert_eq!(m.files(), ["hub-tasks-streamtap.ico", "hub-tasks.ico"]);
    assert_eq!(icons.follow(&["tasks", "streamtap"]), []);
}
