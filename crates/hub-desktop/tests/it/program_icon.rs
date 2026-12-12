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

/// The first bytes of a part: where in the program it can start.
const KEY: usize = 8;

/// Which of `parts` the program holds, in one pass over it. A search per part through the debug
/// build (11 MB) took the test close to a minute; this one looks at each offset once, looks up the
/// first bytes only where a part can begin with that byte, and compares a part only where they match.
fn holds_each(whole: &[u8], parts: &[Vec<u8>]) -> Vec<bool> {
    let mut by_key: std::collections::HashMap<&[u8], Vec<usize>> = std::collections::HashMap::new();
    for (n, part) in parts.iter().enumerate() {
        assert!(part.len() >= KEY, "part {n} is shorter than the key");
        by_key.entry(&part[..KEY]).or_default().push(n);
    }
    let mut first = [false; 256];
    for part in parts {
        first[usize::from(part[0])] = true;
    }
    let mut found = vec![false; parts.len()];
    for at in 0..whole.len().saturating_sub(KEY - 1) {
        if !first[usize::from(whole[at])] {
            continue;
        }
        if let Some(candidates) = by_key.get(&whole[at..at + KEY]) {
            for &n in candidates {
                found[n] = found[n] || whole[at..].starts_with(&parts[n]);
            }
        }
    }
    found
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
    // What must be in the program, each with the message for when it is not.
    let mut parts = Vec::new();
    let mut next_id = 1;
    for (k, ico) in ICOS.iter().enumerate() {
        let count = usize::from(u16::from_le_bytes([ico[4], ico[5]]));
        assert!(count > 0);
        for i in 0..count {
            let entry = &ico[6 + 16 * i..6 + 16 * (i + 1)];
            let (size, at) = (u32_at(entry, 8), u32_at(entry, 12));
            parts.push((
                ico[at..at + size].to_vec(),
                format!("image {i} of icon {k} is not in the program"),
            ));
        }
        parts.push((
            group(ico, next_id),
            format!("the group of icon {k} is not in the program"),
        ));
        next_id += count;
    }
    let bytes: Vec<Vec<u8>> = parts.iter().map(|(bytes, _)| bytes.clone()).collect();
    for (held, (_, missing)) in holds_each(&exe, &bytes).into_iter().zip(&parts) {
        assert!(held, "{missing}");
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
