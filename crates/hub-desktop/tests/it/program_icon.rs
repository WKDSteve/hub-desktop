//! The program carries the icon of the app (rule APP-11): the resource the icon generator writes
//! is linked in and holds what the `.ico` holds, so a `.res` that was left behind goes red here.
//! After its own icon (group 1: Explorer, the window, the tray) it carries one per count of spokes,
//! `hub-desktop-1` to `hub-desktop-10` (groups 2 to 11): its links name the one of the number of
//! installed apps (`linkicon.rs`).
#![cfg(all(windows, target_env = "msvc"))]

/// The icons in the order of their groups; the images are numbered on across all of them.
const ICOS: [&[u8]; 11] = [
    include_bytes!("../../../../assets/icons/hub-desktop/hub-desktop.ico"),
    include_bytes!("../../../../assets/icons/hub-desktop-1/hub-desktop-1.ico"),
    include_bytes!("../../../../assets/icons/hub-desktop-2/hub-desktop-2.ico"),
    include_bytes!("../../../../assets/icons/hub-desktop-3/hub-desktop-3.ico"),
    include_bytes!("../../../../assets/icons/hub-desktop-4/hub-desktop-4.ico"),
    include_bytes!("../../../../assets/icons/hub-desktop-5/hub-desktop-5.ico"),
    include_bytes!("../../../../assets/icons/hub-desktop-6/hub-desktop-6.ico"),
    include_bytes!("../../../../assets/icons/hub-desktop-7/hub-desktop-7.ico"),
    include_bytes!("../../../../assets/icons/hub-desktop-8/hub-desktop-8.ico"),
    include_bytes!("../../../../assets/icons/hub-desktop-9/hub-desktop-9.ico"),
    include_bytes!("../../../../assets/icons/hub-desktop-10/hub-desktop-10.ico"),
];

fn u32_at(bytes: &[u8], at: usize) -> usize {
    let word: [u8; 4] = bytes[at..at + 4].try_into().unwrap();
    usize::try_from(u32::from_le_bytes(word)).unwrap()
}

fn holds(whole: &[u8], part: &[u8]) -> bool {
    whole.windows(part.len()).any(|w| w == part)
}

/// The group of `ico` as a resource: the head of the `.ico`, then each entry with the id of its
/// image, counted on from `first_id`.
fn group(ico: &[u8], first_id: usize) -> Vec<u8> {
    let count = usize::from(u16::from_le_bytes([ico[4], ico[5]]));
    let mut group = ico[..6].to_vec();
    for i in 0..count {
        group.extend_from_slice(&ico[6 + 16 * i..6 + 16 * i + 12]);
        group.extend_from_slice(&u16::try_from(first_id + i).unwrap().to_le_bytes());
    }
    group
}

#[test]
fn the_program_carries_the_images_and_the_group_of_every_icon() {
    let exe = std::fs::read(env!("CARGO_BIN_EXE_hub-desktop")).unwrap();
    let mut next_id = 1;
    for (k, ico) in ICOS.iter().enumerate() {
        let count = usize::from(u16::from_le_bytes([ico[4], ico[5]]));
        assert!(count > 0);
        for i in 0..count {
            let entry = &ico[6 + 16 * i..6 + 16 * (i + 1)];
            let (size, at) = (u32_at(entry, 8), u32_at(entry, 12));
            assert!(
                holds(&exe, &ico[at..at + size]),
                "image {i} of icon {k} is not in the program"
            );
        }
        assert!(
            holds(&exe, &group(ico, next_id)),
            "the group of icon {k} is not in the program"
        );
        next_id += count;
    }
}

/// Windows itself counts the icons of the program (the shell, through PowerShell: the crate has no
/// `unsafe`): the eleven groups are there, so the index a link names (`hub-desktop.exe,<n>`) is the
/// icon with `n` spokes.
#[test]
fn windows_counts_eleven_icons_in_the_program() {
    let script = r#"
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class Icons {
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
  public static extern uint ExtractIconExW(string file, int index, IntPtr large, IntPtr small, uint count);
}
'@
[Console]::Out.Write([Icons]::ExtractIconExW($env:HUB_EXE, -1, [IntPtr]::Zero, [IntPtr]::Zero, 0))
"#;
    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        // With the value of PowerShell 7 this one loads the modules of that one.
        .env_remove("PSModulePath")
        .env("HUB_EXE", env!("CARGO_BIN_EXE_hub-desktop"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), "11");
}
