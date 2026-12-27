hub-desktop as a program for Windows, Linux and macOS: the hub that starts the other apps, with its interface inside it.

## New in 0.2.0

**Before you upgrade**

- 0.1.0 and a rolling build are not offered this release: install it by hand as below, over what you have. Your
  settings stay. A rolling build keeps following the rolling release; only a tagged install follows the tags.
- The Updates tab is gone: updates now show on the tiles and under Apps.
- `install` also makes the commands of the other apps it finds and puts their folder on your user `PATH`
  (`--no-path` leaves `PATH` alone).
- The CI watcher is on by default where its tools are present (switch it off in Options).

**Updating**

- The hub updates itself (button, or `hub-desktop update`), checked against the attestation; a tagged install goes
  from tag to tag and never back.
- Updates without a click for the other apps, per app or all; off until you turn them on.

**The hub page**

- One header row with Apps, Testing, Options, Help and About; English and German; a sign-out button; larger buttons
  on touch screens.
- Start a test run in testing-desktop from a repository or a red case.

**Command line and tray**

- `cli status` and `cli repair`, `start --all` / `stop --all`, tab completion for PowerShell and bash.
- The tray shows self-hosted CI runners and starts a waiting one; the program icon follows the installed apps.

## Install (Windows)

Without administrator rights, for one user, in your own PowerShell (not elevated). Download, check, install; nothing
runs a script from the internet:

1. Download `hub-desktop-<version>-x86_64-pc-windows-msvc.zip` (the version is the tag without its `v`) and
   `SHA256SUMS` from this page in the browser. The browser marks both as coming from the internet, so Windows
   checks them as any download.
2. Check the zip in a PowerShell session in the download folder (`$f` is the file you downloaded, with the version in
   place of `<version>`; a wrong or missing checksum says WRONG):

   ```powershell
   $f = 'hub-desktop-<version>-x86_64-pc-windows-msvc.zip'; if ((Get-Content .\SHA256SUMS) -match "^$((Get-FileHash .\$f).Hash)\s+\*?$f$") { 'checksum ok' } else { 'checksum WRONG: delete the file' }
   ```

3. Unpack the zip in the Explorer (that keeps the mark on the files), then install from the unpacked folder:
   `& .\hub-desktop.exe install --shortcut`. `--shortcut` adds a link on the desktop; the Start menu gets one anyway.

The files of a release are attested by the workflow that built them. With the GitHub CLI, check that too:
`gh attestation verify <file> -R WKDSteve/hub-desktop --signer-workflow WKDSteve/hub-desktop/.github/workflows/release.yml`.

To update, install a newer release the same way; `hub-desktop uninstall` or `uninstall.ps1` removes the program
(your settings stay unless you add `-PurgeSettings` to the script; your vault is never touched). The uninstall script
comes from `scripts/` at this tag; it is listed in `SHA256SUMS`. The program is not signed yet: Windows may show
SmartScreen for the download ("More info", then "Run anyway").

## Install on Linux and macOS

For the current user, without root; the script takes the archive of your system, checks it against
`SHA256SUMS` and hands over to `hub-desktop install`:

```
curl -fsSL https://github.com/WKDSteve/hub-desktop/releases/download/{tag}/install.sh | sh
```

`uninstall.sh` of this release removes it again. The macOS build (Apple silicon) is built,
installed and uninstalled by the CI, not started on a real Mac.

## Files

| System | Archive |
| ------ | ------- |
| Windows (x86-64) | `hub-desktop-<version>-x86_64-pc-windows-msvc.zip` |
| Linux (x86-64) | `hub-desktop-<version>-x86_64-unknown-linux-gnu.tar.gz` |
| macOS (Apple silicon) | `hub-desktop-<version>-aarch64-apple-darwin.tar.gz` |

`SHA256SUMS` lists the checksum of every file (archive and scripts):

```
sha256sum -c SHA256SUMS --ignore-missing
```
