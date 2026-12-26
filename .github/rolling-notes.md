**This is not a release.** It is the newest state of `main`, rebuilt after every green CI run and replaced each time. Nothing here is signed or tested by hand; use a release for anything that matters.

**Windows** (x86-64), **Linux** (x86-64) and **macOS** (Apple silicon: built and installed by the CI, never started on a real Mac). The files of this page are public: no GitHub login is needed.

**Linux and macOS:** install for the current user (no root; the script picks the archive of your system, checks it against `SHA256SUMS` and runs `hub-desktop install`):

```
curl -fsSL https://github.com/WKDSteve/hub-desktop/releases/download/latest/install.sh | sh
```

Run it again to update. `uninstall.sh` removes it again. The archives are `hub-desktop-x86_64-unknown-linux-gnu.tar.gz` and `hub-desktop-aarch64-apple-darwin.tar.gz` (the program, its LICENSE and the third-party notices of the page); on macOS an archive downloaded by a browser is quarantined, the script's own download is not.

**Windows:** download, check, install; nothing runs a script from the internet. For the current user, no administrator rights, in your own PowerShell (not elevated):

1. Download `hub-desktop-windows-x86_64.exe` and `SHA256SUMS` from this page in the browser. The browser marks both as coming from the internet, so Windows checks them as any download.
2. Check the file in a PowerShell session in the download folder (a wrong or missing checksum says WRONG):

   ```powershell
   $f = 'hub-desktop-windows-x86_64.exe'; if ((Get-Content .\SHA256SUMS) -match "^$((Get-FileHash .\$f).Hash)\s+\*?$f$") { 'checksum ok' } else { 'checksum WRONG: delete the file' }
   ```

3. Install it from there: `& .\hub-desktop-windows-x86_64.exe install --shortcut` (`--shortcut` adds a link on the desktop; the Start menu gets one anyway).

Every file of this build is attested by the workflow that built it. With the GitHub CLI, check that too: `gh attestation verify .\hub-desktop-windows-x86_64.exe -R WKDSteve/hub-desktop --signer-workflow WKDSteve/hub-desktop/.github/workflows/rolling.yml`.

To update, install the newer build the same way. A double click on the file starts the hub in the background, with its icon in the notification area, and opens the browser (a second click finds the running hub). Windows SmartScreen warns about an unsigned program: "More info", then "Run anyway". `hub-desktop uninstall` or `uninstall.ps1` removes it again; `SHA256SUMS` holds the checksums of all files.

The hub lists the other apps (such as `tasks-desktop`, `rules-desktop`, `testing-desktop`, `docmap-desktop`, `ai-desktop`) and starts the ones that are installed; it needs none of them to run. `hub-desktop --version` names the commit this file was built from; `hub-desktop stop` ends the hub.
