hub-desktop as a program for Windows, Linux and macOS: the hub that starts the other apps, with its interface inside it.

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
