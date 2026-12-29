![hub-desktop](assets/icons/hub-desktop/png/hub-desktop-128.png)

# hub-desktop

[![wkd](https://img.shields.io/badge/wkd-family-c6ff3d)](https://wkdsteve.github.io/wkd/apps/hub-desktop/)

One place to start every `*-desktop` and `*-web` app: a local hub that shows each app as a tile and
opens it as a native app or as a web app with a single click.

> **Status: alpha, first milestone.** The hub lists the installed apps as tiles and starts them with one click, natively or
> as a web app. The first versioned release is `v0.1.0`; the newest state of `main` is on the
> [`latest` pre-release](https://github.com/WKDSteve/hub-desktop/releases/tag/latest).

## Install (Windows)

For one user, without administrator rights, in your own PowerShell (not elevated). Download, check, install; nothing
runs a script from the internet:

1. Download the program and `SHA256SUMS` in the browser: on the
   [rolling build](https://github.com/WKDSteve/hub-desktop/releases/tag/latest) `hub-desktop-windows-x86_64.exe`, in a
   [release](https://github.com/WKDSteve/hub-desktop/releases) `hub-desktop-<version>-x86_64-pc-windows-msvc.zip`
   (the browser marks both as coming from the internet, so Windows checks them as any download).
2. Check it in the download folder (`$f` is the file you downloaded; a wrong or missing checksum says WRONG):

   ```powershell
   $f = 'hub-desktop-windows-x86_64.exe'; if ((Get-Content .\SHA256SUMS) -match "^$((Get-FileHash .\$f).Hash)\s+\*?$f$") { 'checksum ok' } else { 'checksum WRONG: delete the file' }
   ```

3. Install it from there: `& .\hub-desktop-windows-x86_64.exe install --shortcut` (a release: unpack the zip in the
   Explorer, then `& .\hub-desktop.exe install --shortcut`).

Every file of a release and of the rolling build is attested by the workflow that built it. With the GitHub CLI, check
that too: `gh attestation verify <file> -R WKDSteve/hub-desktop --signer-workflow WKDSteve/hub-desktop/.github/workflows/rolling.yml`
(`release.yml` for a release).

This puts a link **hub-desktop** in the Start menu (one click starts the hub and opens its page) and, with
`--shortcut`, on the desktop too; the desktop link can be added later with `hub-desktop install --shortcut`. `install --no-path` leaves the `PATH` of your user alone (also for the commands of the other apps it makes). `hub-desktop install` ends with how to start the hub: the command `hub-desktop`, or the whole call (`"...\bin\hub-desktop.exe" start --open`). `hub-desktop uninstall` and `uninstall.ps1` take the links away again. The hub
needs none of the other apps to run.

## Install (Linux, macOS)

For the current user, without root:

```
curl -fsSL https://github.com/WKDSteve/hub-desktop/releases/download/latest/install.sh | sh
```

The script takes the archive of your system from the `latest` pre-release (`hub-desktop-x86_64-unknown-linux-gnu.tar.gz`
or `hub-desktop-aarch64-apple-darwin.tar.gz`), checks it against `SHA256SUMS` and runs `hub-desktop install`; run it
again to update, `uninstall.sh` of the same page removes it. Linux is built on x86-64 (ubuntu 22.04); the macOS
build (Apple silicon) is a required leg of the rolling build: the CI builds, installs and uninstalls it, but it has
not been started on a real Mac. There is no icon in the notification area there: `start` runs the hub in the background.

A versioned release carries the Linux and macOS archives too, from the next tag on (`v0.1.0` has the Windows file
only); its `install.sh` installs exactly that release.

## What it does

- **Installed apps** appear as tiles: `tasks-desktop`, `rules-desktop`, `testing-desktop`, `docmap-desktop`,
  `ai-desktop` and the apps that follow. One click starts the app (its own hub first, if it is not running) and
  opens it, natively or as its web variant. Nothing else needs to be clicked. The dashboard of ai-desktop opens
  signed in: the hub reads ai-desktop's `hub.json` and `control.secret` (its config folder), checks on `/health`
  that the server on the port is that instance, and only then asks it for a one-time ticket (`/#ticket=...`).
  Without one (an older ai-desktop, a stale `hub.json`) the page opens as before and says it is not signed in.
- **Apps that are not installed** appear darkened in a separate area, *Install or download*, with a
  link to the release page and its checksums. An app that does not exist yet (`Takt Player`) says it is planned.
- **One header row**: the logo, then the areas Apps and Testing (only when there is something to show), Options, the
  Help menu, and Sign out at the right end. Under Apps a row of tools follows: the filter, Look again, Check for updates,
  Update all. The output of the updates stands under the tiles, only when there is something to show.
- **Updates** with one click per tile, or all at once with **Update all**: the program from its release, the web
  variant from its clone (see below).
- **Options**: one window over the page, as wide as what it shows; the page behind it stays usable. Its tabs are General
  (language, appearance), Updates (the automatic updates), CI watcher and About. `Esc` closes it, and what was typed
  and not saved is still there when it is opened again.
- **About** (a tab of the options, also in the Help menu): the version and build, the repository and license, the newest
  version release and the update of the hub itself. **Versions** there and in the Help menu shows what the hub is made
  of (version, commit, release, the kit it is built with) and copies it as text for a report.
- **Help**: the menu **Help** in the bar (also `Alt`+`H`, or `?` for the documentation window) explains the tabs, the
  actions of a tile, updating and the keys, in English and German, with no network.
- Later: handing work from one app to another, and report viewers.

## How it is built

`hub-desktop` follows its sibling apps:

- a small web server on your own machine (`127.0.0.1` only), built on
  [appkit](https://github.com/WKDSteve/appkit), with its guard and pairing;
- the page in Svelte 5 on appkit's `ui-kit`;
- a catalog of the known apps compiled into the program: it only names fixed ways to detect and
  start an app, never a command line;
- a web variant `hub-web` (one HTML file, no server) for machines where no native program may run;
- a mark with one spoke per installed app (up to ten), each ending in a circle in the colour of that app, in
  the bar and the tab of the page and, on Windows, on the hub's own links on the desktop and in the Start menu
  (the hub draws that icon into its config folder and changes the links within a minute of an install or an
  uninstall; no app shows five spokes); the program itself in Explorer keeps the one with five.

## Build and run from source

```
cd ui && pnpm install --frozen-lockfile && pnpm build && cd ..
cargo build --release --locked
target/release/hub-desktop            # starts the hub with its icon in the notification area and opens the browser
```

The release build is a window program: the link and a double click open no console window, an error shows as a
message box. From a terminal it writes into the terminal's console, but the prompt comes back at once (the shell
does not wait for a window program, and `$LASTEXITCODE` is not the hub's); a script waits for it (PowerShell does
inside a script, and when the output is captured). `hub-desktop serve` from a terminal ends when the terminal is
closed; `start` puts the hub in the background with its log in the config folder (`hub.log`). A debug build
(`cargo run`) stays a console program and runs the hub in its own window.

Debug and test builds carry line tables only (`[profile.dev] debug = "line-tables-only"`): backtraces keep file and line, but a debugger shows no local variables. For that, build once with `CARGO_PROFILE_DEV_DEBUG=full`.

## The icon in the notification area and the login

On Windows the hub in the background (`start`, the link, a double click) is `hub-desktop tray`: the hub with an
icon in the notification area, not a process without a window. A click on the icon opens the page; its menu has
**Open hub**, one entry per installed app of the kit (Tasks, Rules, Testing, Telemetry, pult) with its state in words and
**Open** / **Stop**, and **Quit hub** (the other hubs keep running). There is one icon for all of them: the other hubs
show none.

`hub-desktop autostart on` starts hub-desktop with your login, and with it the hubs you had set to start with the
login: the login entries of tasks, rules and testing are taken over (each is named as it is moved) into
`start_with_hub` of `config.json`, and their own entries are removed. hub-desktop then starts those hubs in the
background (`<program> start`, no page) whenever it starts with its icon, and those hubs stay without a page as if
their own entry had started them. `autostart off` removes the entry of hub-desktop and gives each app of the list its
own entry back, so that each still starts with your login; `autostart status` shows both.

Whether an app starts with your login is one state, shown and switched in two places that always agree: the menu of
its tile here ("Start at login", tasks, rules, testing, telemetry and pult) and the app itself (its `autostart on|off` and the
switch of its page). Switched on while hub-desktop starts with your login, `tasks`, `rules` and `testing` go into
`start_with_hub`; every other app, and each of the three otherwise, gets its
own entry. Switched off, it leaves both.

## In the terminal

`install` (every way: the downloaded program, `scripts\build-install.ps1`, a double click) makes `hub-desktop` a command
in every new terminal (PowerShell, cmd, Git Bash): a starter in `%LOCALAPPDATA%\appkit-family\bin`, which goes on the
PATH of your user once; `uninstall` takes it away. It makes the commands of the **other apps that are installed
here** too (`tasks-desktop`, `rules-desktop`, `testing-desktop`, `telemetry-desktop`, `pult`, `docmap-desktop`, `ai-desktop`; the last never on the
workstation), so whoever installs hub-desktop has them all, also an app that was installed before it had a command.
The apps make their own command when they are installed; a starter that is there with the same text is left as it
is.

```
hub-desktop                 start the hub when it does not run, and open the page
hub-desktop open            the same: open the page, starting the hub first when needed
hub-desktop start [--open]  run the hub in the background (on Windows with its icon)
hub-desktop stop | quit     end it
hub-desktop restart [--open] stop, then start
hub-desktop status [--json] does it run (process, port, version)? exit code 0 yes, 1 no
hub-desktop link            print a one-time pairing link (for a phone or a script)
hub-desktop logs [-f] [-n N] the end of the log of the hub in the background
hub-desktop paths           where the program, the settings and the log are
hub-desktop help [<cmd>]    all commands, or one
hub-desktop completions <shell>  tab completion script for powershell or bash
```

Tab completion: put `hub-desktop completions powershell | Out-String | Invoke-Expression` in your PowerShell profile (`$PROFILE`),
or `source <(hub-desktop completions bash)` in `~/.bashrc`.

These commands are those of every hub app of the family (`tasks-desktop`, `rules-desktop`, `testing-desktop`);
`serve [--port <1024-65535>]`, `tray`, `autostart`, `install`, `update` and `uninstall [--purge-settings]` are hub-desktop's own, and so is what looks after the whole
family:

```
hub-desktop apps [--json]        every app of the catalog: installed (native, web), running, port, start with the
                                 login, its command in the terminal (ok, missing, stale, foreign), and the version
                                 of a hub that runs
hub-desktop start --all          also start the hubs of the kit that are installed, each in the background without
                                 a page (one that is not set up waits for its first start in its page)
hub-desktop stop --all           also ask the hubs of the kit that run to stop
hub-desktop cli status [--json]  the commands of the family: one per app that is installed, whether its starter is
                                 as `install` makes it, and whether the folder is on the PATH of this terminal;
                                 exit code 1 when something is not
hub-desktop cli repair [--no-path]  make the commands of all apps that are installed and take away those of apps that
                                 are gone (`install` does the same step); --no-path leaves the PATH of your user alone
```

A file in the folder of the starters that is not a starter (it lacks the words `appkit starter`) is never overwritten
or removed: `cli status` says `foreign`, `cli repair` leaves it and says so. The version of an app that does not run is
not asked (nothing is started for a table). Exit codes: 0 done, 1 failed, 2 wrong arguments. `open --launch` of
earlier versions still works and does what `open` does.

Checks before a
change: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`,
`cargo test --workspace --locked` and, in `ui/`, `pnpm check && pnpm test`. The binary embeds the built page
(`ui/dist`): in a fresh checkout run `cd ui && pnpm install --frozen-lockfile && pnpm build` before `cargo test`,
otherwise the build warns and a test of the page says the interface is not built.

From a checkout, `.\scripts\build-install.ps1` builds and installs for the current user (`-BuildOnly` only builds). It pulls
nothing and warns when the checkout is behind `origin/main`;
`.\scripts\uninstall.ps1` takes the installation away again (`-PurgeSettings` also removes the settings). Both refuse to
install or remove in a Claude session and in an elevated one (`-AllowElevated` for a build machine); `-BuildOnly` works
in either.

Which hub runs: "About" in the options shows its version and, for a rolling build or one of `build-install.ps1`, the commit
it was built from (`Hub 0.1.0 (build abc1234)`; "with uncommitted changes" when the checkout had some). A release shows
the version alone; `hub-desktop --version` says the same. **Check for updates** asks about such a hub too: when the
rolling release names a newer commit, "About" says so and links to it; on the private machine it also offers **Update
the hub** (see [Update the hub itself](#update-the-hub-itself)).

### A hub in the background ends itself (without an icon)

Where `start` has no icon to show (Linux, macOS: it runs `serve` in the background), nobody would see or stop a hub
that is left over. It ends itself once no page has been connected for ten minutes (`HUB_DESKTOP_ALONE_SECS`, 1 to
86400, sets another time), unless you gave it an order to stay: it starts with your login (`autostart on`), or
`config.json` says `"keep_running": true`. A hub in a terminal (`serve`) and the tray on Windows, whose icon shows it,
never end by themselves. When `start --open` or a double click started the hub and the page then cannot be opened, the
hub is stopped again at once and the message says so; a hub that ran already is left as it is.

## The address of an area

The area in front is in the address of the page, after the `#`: `#view=testing`; Apps, where the hub
starts, has none. A reload opens the same area, Back and Forward of the browser walk the areas that were
open, and a link from `hub-desktop link` may carry one (`...#pair=<code>&view=testing`). An address that names no area
of the hub opens Apps; the options and About are no areas (an old `#view=options` opens Apps). Testing without anything to show opens Apps too, and comes to the front once there is. The part
after the `#` never leaves the browser. The web hub (`hub.html`) does the same.

## License

[MIT](LICENSE)

## Web hub (for machines that may not run programs)

`hub.html` is the same page as one file that is opened from disk: no program, no server. It lists the web variants
(`tasks-web`, ...) as links to the page next to it, so clone the `*-web` repositories side by side in one folder. Its
policy forbids every request and demands Trusted Types (no string reaches a sink that takes markup or a script). A
program is shown as "native only". The page cannot look at your machine: an app that is not there is one you mark
yourself ("Mark as not present" in the menu of the tile), or all at once: **Choose the folder of the clones** (Chrome
and Edge) opens the folder dialog, and every web variant whose page is not in the folder you pick is marked, the rest
unmarked. The page reads only the names in that folder and keeps nothing of it but the marks. Build it with `cd ui && pnpm web:build`
(`ui/dist-web/hub.html`). A tag `v*` (or a run by hand) of the workflow `web.yml` publishes it, with its sum, its
README (`ui/web/hub-web/`) and the third-party notices (`ui/web/notices.mjs`), to
[hub-web](https://github.com/WKDSteve/hub-web): clone that next to the other `*-web` repositories.

## Hide, order and stop

Put a file `catalog-overlay.json` into the config folder of the hub to hide or order tiles:

```json
{ "schema": "hub-catalog/1", "hidden": ["streamtap"], "order": ["tasks", "rules"], "web_root": "C:/repos" }
```

It can only hide, order and name the folder of the web variants (`config.json` wins when it names one too). A
newer schema (`hub-catalog/2`) is refused, keys it does not know are ignored, and a program or a way to start one
cannot be put in it. A file that cannot be used is reported in the console of the hub and ignored. A hidden app is
not listed, not started and its page is not served.

An app built on the kit (Tasks, Rules, Testing, Telemetry, pult) that runs has a **Stop** entry in the menu of its tile: the hub runs
`<program> stop` of that app, nothing else.

## Update the apps

**Update** in the menu of a tile (and on the tile, once **Check for updates** found a newer build) updates that app;
**Update all** updates every app that has something to update here, one after the other, and goes on with the next
when one fails. The section **Updates** shows where each one is, what came of it and the last lines of its output.

- **The web variant** (a clone of `tasks-web`, ...): `git pull --ff-only` in the clone, then the page is checked
  against the `SHA256SUMS` of the clone, as `start-tasks.cmd /update` does. A clone with local changes or on another
  branch than `main` is not touched (no stash, no reset, no rebase): the tile says why. An open page needs a reload.
- **The program** (an app with a release): `gh` downloads `SHA256SUMS` and the file of the rolling build `latest`,
  the hub checks the file against `SHA256SUMS` and its attestation (below), and only then runs it itself; no
  PowerShell and no script of the release is involved. Tasks, Rules, Testing and Telemetry are asked `--version` and then
  `install`, which stops, replaces and restarts them (a failure leaves the old program and your autostart entry).
  Docmap and AI Desktop are setups: they run with their own window, so you see what is installed. AI Desktop must be
  closed first. Needs the [GitHub CLI](https://cli.github.com) signed in (`gh auth login`; it also reaches the private
  repositories).
- **The attestation** of the program: after the sums, the hub asks `gh attestation verify` whether the file was built
  by the rolling workflow of its repository, and the update says what came of it. A file whose attestation does not
  verify is never run. One that could not be checked (a build from before attestations, no network, not signed in) is
  installed on its sums, with a note; `"update": { "require_attestation": true }` in `config.json` makes that a
  refusal. The hub is the one checker that was installed before the release it checks, which is why this check sits
  here and not only in the install script that comes with the release.
- **On the workstation** (`NVIM_MACHINE_ROLE=workstation`) the hub installs no program, and neither does it when the
  role is unclear (another value, or an unset one on a managed machine): the clones are still pulled. The role is
  read when the hub starts.
- **The web hub** (`hub.html`) runs nothing: its section **Update the pages** lists the lines to type in the folder
  of the clones.

The page only names the app; what runs is decided by the catalog of the hub and what it found on the machine, never
by the request.

### Update the hub itself

The hub is not one of its tiles and not part of **Update all**. When **Check for updates** found a newer rolling build
of the hub, or **Check the hub for updates** in "About" of the options did, "About" offers **Update the hub** (Windows,
private machine, as for the programs above). **Check the hub for updates** asks the hub, which runs `gh release list`;
the page itself fetches nothing from GitHub for it. It names the newest version release (`vX.Y.Z`), with a link, or
says there is none.

The update takes the same way as a program of the kit: `gh` downloads `SHA256SUMS` and `hub-desktop-windows-x86_64.exe` of the
rolling build `latest`, the hub checks the file against the sums and its attestation, asks it `--version`, and then
starts its `install`. That install stops the hub that asked for it, so it is started apart from the hub (its own
process group, not ended with the hub) and goes on alone: it copies the new program beside the old one, stops the hub,
moves it over and starts the hub again from it. The page says before the click that it must be paired again
afterwards; a new pairing comes from the link or the icon of the new hub. From the hand-over on, the old hub starts
no update of an app (it would end with the hub in the middle of its install): one that waited is skipped and says so.

Anything that fails before the install starts (download, sums, attestation, `--version`) leaves the hub running as it
was, and "About" says why. When the install itself fails, the kit brings the old hub back. The folder the install ran
from stays below `<config>/updates` until the next hub removes it.

The same from a terminal, whether the hub runs or not:

```
hub-desktop update             # download, check and install the newest version, by the same rules and the same code
hub-desktop update --check     # only say whether there is a newer one; nothing is written
hub-desktop update --build     # pull the clone, build it and install that
```

- **`update`** prints every step, the version it runs and the new one. When nothing is newer, it says so and changes
  nothing. The installed `hub-desktop` replaces its own file, which Windows allows only once the command is gone: it
  then starts the install apart, says so and ends, and `hub-desktop --version` tells a few seconds later whether the new
  version is there. Run from another file (a downloaded one) it waits for the install and says what came of it.
- **`update --check`** runs on every machine. Exit code: 0 nothing newer, 10 there is a newer version, 1 it cannot be
  told (GitHub does not answer, or the hub names no commit to compare). `update` ends with 0 when it installed, handed
  over or had nothing to do, and with 1 otherwise.
- **`update --build`** takes the clone `$REPOS_DIR/hub-desktop`: only on `main`, only without local changes, only
  `git pull --ff-only`. Then it does what `scripts\build-install.ps1` does, with `git`, `pnpm` and `cargo` started
  directly: the interface, the program, `install`. If a step fails, the installed hub stays as it was.
- `update` and `update --build` run on Windows on the private machine alone, not in an elevated terminal and not in a
  Claude session; elsewhere they change nothing and say why.
- One update at a time: while one runs in a terminal, the page starts none (of an app neither), and the other way round.

A rolling build is updated only to a newer one. A hub that was built from the clone may be ahead of the rolling build;
GitHub is asked how the two commits stand to each other, and such a hub is up to date.

Which build is offered an update, and from where, depends on the release the hub was installed from:

| The hub is | Offered | Downloaded and attested by |
| --- | --- | --- |
| a rolling build (`--version` names its commit: `hub-desktop 0.1.0 (build abc1234)`) | a newer rolling build | `latest`, `rolling.yml` |
| a build of a tag release (`v0.2.0` and later) | the newest published tag release with a higher version, never a lower one, never a pre-release, never the rolling build | that tag, `release.yml` |
| a local build (made from a clone with `cargo build --release`) | nothing (`hub-desktop update --build` builds the newest one) | — |

The hub knows which it is from how it was built (the release workflow marks its builds), never from the page, and
chooses the release itself. A hub from a tag release stays on tag releases: you chose a fixed state, so it is never
moved to the rolling build. **v0.1.0 is not offered an update**: it was released before the mark existed and looks
like a local build. Install a later release once (its `install.ps1`); from then on the hub offers the next one.

### The programs the hub starts

Every program the hub starts (the apps, `git`, `gh`, the checked file of a release, the browser), with why, how
long it lives and how it is started, is listed in [docs/PROCESSES.md](docs/PROCESSES.md). When an update call runs
out of time, it ends together with everything it started; nothing of an update is left running.

What protects the hub, how a session ends and what is not covered is in [docs/SECURITY.md](docs/SECURITY.md).

## Testing monitor

What a report file must be, and which plugin writes what where: the
[report contract](https://github.com/WKDSteve/lib.nvim/blob/main/docs/report-contract.md) of lib.nvim.

Name the export folder of [testing.nvim](https://github.com/WKDSteve/testing.nvim) in `config.json`
(`{ "testing_export": "C:/results/export" }`, an absolute folder) and the page shows a **Testing** section with a
light for each repository: red, check (partly run, outdated, CI running or unknown), green, or no result. Next to
it stands what each source says, where it ran and how long ago:

- **local**: the last local result;
- **pipeline**: the last run of `testing ci` (working tree);
- **commit check**: the last kept result of `testing ci commit` (a snapshot of the commit, or WSL2). A quick one is
  marked "no proof". "Unknown" means the export does not say (testing.nvim before the capability `ci_commit`), "no
  commit check" that none is kept;
- **tree proven**: the last complete, green run of a tree;
- **CI**: the hosted run.

When the pipeline, the commit check, the proof and the CI disagree, the youngest wins, with one limit: only a complete
green result (a green pipeline, a clean full check, a proof, a successful CI run) clears an older red. A quick check, a
partial run or one that found only known failures never does, and a quick check never takes a later proof away. A
later red always shows. A red CI run is cleared only by a newer CI run, never by something local: it may be red on a
system your machine did not run. A result without a time and a CI run under way always count. The light is then the
worse of that and the local result. A quick clean check with nothing else beside it is "check", never green.

A row whose last local run was red has a **Red cases** button: it shows the red cases of that run by file and line,
with the message, expected and actual as plain text (as testing.nvim wrote them into the export, already without paths
of your machine). The hub reads the folder (`testing export --out`); the history stays with testing.nvim. A folder that
cannot be read is said in one sentence, without its path.

With [testing-desktop](https://github.com/WKDSteve/testing-desktop) installed, each row has a **Run…** button, and
each red case a **Run this file…** button. The hub starts testing-desktop with `open --run <key>` (and
`--file <file of the case>`); testing-desktop opens its own page, which asks whether to start the run. Only a click
there starts it: the hub never starts a run itself and never reads a secret of testing-desktop. It takes a repository
and a file only when the export, read at that moment, has them (a page that names another one starts nothing).

## CI watcher

When a task of [tasks.nvim](https://github.com/WKDSteve/tasks.nvim) is finished with `ci: pending`, the hub looks at
the hosted CI of its commits (`testing ci remote` of [testing.nvim](https://github.com/WKDSteve/testing.nvim)) and
writes the verdict into the task through the tasks command (`ci=green` or `ci=red`); it never edits a file itself.
Green: every system of the commit's run, or of a later run that contains it, is green. Red: the commit's own run
failed; when the head of `origin/main` is a later, red push, the hub asks for the commit's own run
(`testing ci remote --sha=<commit>`) and calls the task green if that run was green on every system. A run the
runner guard turned away (`JOB REFUSED … not reviewed`, no test step ran) is never red: it is a hint that the run waits
for your release (`testing ci trust`). A run that has waited more than 30 minutes for a runner is a hint, never red. It needs nvim and git on the
`PATH`, checkouts of tasks.nvim and testing.nvim in `REPOS_DIR`, and `TASKS_VAULT`.

The section **Testing** of the page says what the watcher is at and lists its hints (no runner, a checkout that was
not fetched, a repository without hosted CI, ...); the icon in the notification area shows **CI: n hints** when
there are some. Under **Options**, **CI watcher** you switch it on or off and set the minutes between two of its rounds (1 to 60,
default 5); **Save** writes them into `config.json`:

```json
{ "ci_watch": false, "ci_watch_interval_min": 10 }
```

Both count from the next round, without a new start of the hub. An interval outside 1 to 60 written by hand is taken
as 5, with a note in the log. A hub started by a test (its own config folder, `HUB_DESKTOP_NO_LAUNCH`,
`HUB_DESKTOP_NO_LOGIN_SYNC`) never runs the watcher.

## Self-hosted runners

On the private machine (never on the workstation) the menu of the icon has a submenu **Runners**: each self-hosted
GitHub runner of this machine (`%USERPROFILE%\actions-runners\<repo>`), whether it runs, and whether a push of its
repository waits for it. A click on one that does not run starts it. The hub asks the same script you use,
`runners.ps1` of the nvim config (`pwsh -File $NVIM_CONFIG_DIR/scripts/runners.ps1 status all`, `ensure <repo>`),
in the rhythm of the CI watcher. To have a runner started without the click as soon as a push waits for it:

```json
{ "runners": { "start_when_waiting": true } }
```

It needs `pwsh` on the `PATH` and `NVIM_CONFIG_DIR`; to see a waiting push, also what the CI watcher needs.

<!-- connections:begin (written by the app-icons tool of the workshop; change integrations.json there, not this block) -->
## Connections

![hub-desktop: what it uses and what uses it](assets/graphs/hub-desktop.png)

**Uses**

- [ai-desktop](https://github.com/WKDSteve/ai-desktop): hub-desktop shows ai-desktop as a tile and starts it. ([picture](assets/graphs/pair/hub-desktop--ai-desktop.png))
- [appkit](https://github.com/WKDSteve/appkit): hub-desktop is built on appkit: guard, pairing and install (`appkit-core`, `appkit-hub`) and the page kit (`appkit-ui`, `appkit-web`). ([picture](assets/graphs/pair/hub-desktop--appkit.png))
- [docmap-desktop](https://github.com/WKDSteve/docmap-desktop): hub-desktop shows docmap-desktop as a tile and starts it. ([picture](assets/graphs/pair/hub-desktop--docmap-desktop.png))
- [pult](https://github.com/WKDSteve/pult): hub-desktop shows pult as a tile and starts its hub. ([picture](assets/graphs/pair/hub-desktop--pult.png))
- [rules-desktop](https://github.com/WKDSteve/rules-desktop): hub-desktop shows rules-desktop as a tile and starts it, native or as a web app. ([picture](assets/graphs/pair/hub-desktop--rules-desktop.png))
- [streamtap](https://github.com/WKDSteve/streamtap): hub-desktop shows streamtap as a tile; it is a program with a window of its own. ([picture](assets/graphs/pair/hub-desktop--streamtap.png))
- [takt](https://github.com/WKDSteve/takt): hub-desktop lists takt as a tile. ([picture](assets/graphs/pair/hub-desktop--takt.png))
- [tasks-desktop](https://github.com/WKDSteve/tasks-desktop): hub-desktop shows tasks-desktop as a tile and starts it, native or as a web app. ([picture](assets/graphs/pair/hub-desktop--tasks-desktop.png))
- [tasks-web](https://github.com/WKDSteve/tasks-web): The hub opens the web form of tasks from a local clone of tasks-web, served on 127.0.0.1, and pulls the clone to keep it current. ([picture](assets/graphs/pair/hub-desktop--tasks-web.png))
- [testing-desktop](https://github.com/WKDSteve/testing-desktop): hub-desktop shows testing-desktop as a tile and starts it, native or as a web app. ([picture](assets/graphs/pair/hub-desktop--testing-desktop.png))
- [testing-web](https://github.com/WKDSteve/testing-web): The hub opens the web form of testing from a local clone of testing-web, served on 127.0.0.1, and pulls the clone to keep it current. ([picture](assets/graphs/pair/hub-desktop--testing-web.png))
- [testing.nvim](https://github.com/WKDSteve/testing.nvim): The monitor of hub-desktop shows a light per repository, read from an export folder of testing.nvim (`testing-export/1`). ([picture](assets/graphs/pair/hub-desktop--testing.nvim.png))
<!-- connections:end -->

## Release channels

The rolling build has one channel, `latest`: the newest commit of `main` whose CI is green, rebuilt after every
green CI run and only ever moving forward. Releases are separate (`vX.Y.Z`). The channels an app has switched on
are the `channels:` line of the prepare step in `.github/workflows/rolling.yml`; `nightly` (the tip of `main`) and
`stable` (a `latest` that has stayed up for 14 days) are not switched on.

Every build holds the files for Windows, Linux and macOS, with one exception: when GitHub has no Mac to build on,
`latest` goes up without the macOS file, and its page says so. A later build brings the file back.
