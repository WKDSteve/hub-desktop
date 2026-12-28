# Changelog

The notable changes of hub-desktop, newest first. The notes of a release are in `.github/release-notes.md`.

## Unreleased

- Help > Versions (also in About) shows version, commit, release and the kit of the hub, to copy as text.

## 0.2.0 - 2026-12-27

### Before you upgrade

- 0.1.0 and a rolling build are not offered this release: install it by hand as below, over what you have. Your
  settings stay. A rolling build keeps following the rolling release; only a tagged install follows the tags.
- The Updates tab is gone: updates now show on the tiles and under Apps.
- `install` also makes the commands of the other apps it finds and puts their folder on your user `PATH`
  (`--no-path` leaves `PATH` alone).
- The CI watcher is on by default where its tools are present (switch it off in Options).

### Updating

- The hub updates itself (button, or `hub-desktop update`), checked against the attestation; a tagged install goes
  from tag to tag and never back.
- Updates without a click for the other apps, per app or all; off until you turn them on.

### The hub page

- One header row with Apps, Testing, Options, Help and About; English and German; a sign-out button; larger buttons
  on touch screens.
- Start a test run in testing-desktop from a repository or a red case.

### Command line and tray

- `cli status` and `cli repair`, `start --all` / `stop --all`, tab completion for PowerShell and bash.
- The tray shows self-hosted CI runners and starts a waiting one; the program icon follows the installed apps.

### Fixed

- A tagged install refuses a file that is not the build of its tag.
- `uninstall.ps1` names the file it cannot remove.
- The hub does not install a build of itself that has no attestation.
- An update of the hub keeps `--no-path`, downloads nothing when GitHub does not answer the comparison, and a
  failed install no longer blocks the updates of the apps until a restart.

## 0.1.0 - 2026-11-16

First tagged release.
