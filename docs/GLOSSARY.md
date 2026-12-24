# Glossary

The words this repository uses, explained as far as they matter here. It is not
a manual: each entry says what the term means in hub-desktop and where to read
more. How to install and use the hub is in the [README](../README.md).

- [Terms of this app](#terms-of-this-app)
- [Concepts and architecture](#concepts-and-architecture)
- [Security](#security)
- [Tools and libraries](#tools-and-libraries)
- [Formats and standards](#formats-and-standards)

## Terms of this app

| Term | Meaning here | More |
| --- | --- | --- |
| **Hub** | The local server of this repository: it lists the apps as tiles and starts them. It keeps none of their data. Some apps have a hub of their own (tasks, rules, testing, pult). | [README](../README.md) |
| **Tile** | One app of the catalog on the page, with its actions in a menu. | [README](../README.md#what-it-does) |
| **Catalog** | The constant table of known apps compiled into the program (`catalog.rs`): how to detect, start and install each one. Never a command line. | [`catalog.rs`](../crates/hub-desktop/src/catalog.rs) |
| **Detection** | The look at the machine for which apps of the catalog are installed. The program that is started comes from here, never from a request. | [`detect.rs`](../crates/hub-desktop/src/detect.rs) |
| **Overlay** | `catalog-overlay.json` in the config folder: hides and orders tiles, names the web folder. It cannot add a program. | [README](../README.md#hide-order-and-stop) |
| **Native app / web variant** | The same app as a program on the machine, or as one HTML file in a checkout of its own that runs without a program. | [README](../README.md#web-hub-for-machines-that-may-not-run-programs) |
| **Web hub** (`hub.html`) | This page as one file opened from disk, for machines that may not run programs. | [README](../README.md#web-hub-for-machines-that-may-not-run-programs) |
| **Tray** | On Windows the background hub with an icon in the notification area (`hub-desktop tray`). | [README](../README.md#the-icon-in-the-notification-area-and-the-login) |
| **Rolling build** | The pre-release `latest`: rebuilt from the newest commit of `main` whose CI is green. A *tag release* (`vX.Y.Z`) is a fixed version. | [README](../README.md#release-channels) |
| **Single flight** | While an app is being started, a second click starts no second program. | [SECURITY.md](SECURITY.md) |
| **Testing monitor** | The page section with one light per repository, read from an export folder of testing.nvim. | [README](../README.md#testing-monitor) |
| **CI watcher** | The part of the hub that writes the verdict of the hosted CI into finished tasks of tasks.nvim. | [README](../README.md#ci-watcher) |
| **Runner** | A self-hosted GitHub Actions runner; the tray menu shows whether it runs. | [GitHub docs](https://docs.github.com/en/actions/concepts/runners/self-hosted-runners) |

## Concepts and architecture

| Term | Meaning here | More |
| --- | --- | --- |
| **appkit** | The shared base of the hubs of this family: guard, pairing, installation, child processes, page kit. Pinned by tag. | [appkit](https://github.com/WKDSteve/appkit) |
| **Crate, workspace** | A Rust package, and several of them built together: `hub-desktop` and the test double `fake-app`. | [Cargo book](https://doc.rust-lang.org/cargo/reference/workspaces.html) |
| **Embedded interface** | The built page is compiled into the binary, so one file is the whole app. | [`ui.rs`](../crates/hub-desktop/src/ui.rs) |
| **Child process / launch** | Two ways to start a program. A child ends with the hub; a launched app outlives it on purpose. | [PROCESSES.md](PROCESSES.md) |
| **argv** | The list of arguments of a program, passed as a list, so no shell reads it. | [`std::process::Command`](https://doc.rust-lang.org/std/process/struct.Command.html) |
| **Fake** (test double) | A stand-in for a real program or service in tests, such as `fake-app`, which records how it was called. | [Wikipedia](https://en.wikipedia.org/wiki/Test_double) |

## Security

| Term | Meaning here | More |
| --- | --- | --- |
| **Loopback** | The address `127.0.0.1`: the server is reachable from this machine only. | [RFC 6890](https://www.rfc-editor.org/rfc/rfc6890) |
| **Guard** | The checks of appkit in front of the routes: every route under `/api/` needs a session unless it was opened on purpose. | [SECURITY.md](SECURITY.md) |
| **Pairing** | The link of the hub holds a code that is exchanged once for a session. | [SECURITY.md](SECURITY.md#sessions) |
| **Session token** | Proof of that session, kept in the memory of the hub and in the `sessionStorage` of the tab. | [MDN sessionStorage](https://developer.mozilla.org/en-US/docs/Web/API/Window/sessionStorage) |
| **CSP** (Content Security Policy) | Rules of the page for what it may load and where it may connect. | [MDN](https://developer.mozilla.org/en-US/docs/Web/HTTP/Guides/CSP) |
| **Trusted Types** | Browser mechanism that keeps plain strings out of DOM sinks that take markup or script; the web hub demands it. | [MDN](https://developer.mozilla.org/en-US/docs/Web/API/Trusted_Types_API) |
| **SHA256SUMS** | A list of SHA-256 sums of release files, checked before a downloaded file runs. It is no signature. | [sha256sum](https://www.gnu.org/software/coreutils/manual/html_node/sha2-utilities.html) |
| **Attestation** | A signed statement of which workflow built a file, checked with `gh attestation verify`. | [GitHub docs](https://docs.github.com/en/actions/concepts/security/artifact-attestations) |

## Tools and libraries

| Term | Meaning here | More |
| --- | --- | --- |
| **axum, Tokio** | The Rust web framework of the local server and the async runtime below it. | [axum](https://docs.rs/axum), [Tokio](https://tokio.rs) |
| **Svelte 5** | UI framework of the page. `$effect` runs code when the state it reads changes. | [svelte.dev](https://svelte.dev/docs/svelte/$effect) |
| **Vite** | Build tool of the page. | [vite.dev](https://vite.dev) |
| **pnpm** | Package manager of `ui/`. | [pnpm.io](https://pnpm.io) |
| **Vitest, Playwright, axe** | Unit tests, browser tests and accessibility checks. | [Vitest](https://vitest.dev), [Playwright](https://playwright.dev), [axe-core](https://github.com/dequelabs/axe-core) |
| **Biome** | Linter; its `useBaseline` rule checks the CSS against the browser target. | [biomejs.dev](https://biomejs.dev/linter/rules/use-baseline/) |
| **tray-icon, winit** | Rust crates for the icon in the notification area and the message loop it needs. | [tray-icon](https://docs.rs/tray-icon), [winit](https://docs.rs/winit) |
| **git, gh** | Used by the updates: `git pull --ff-only` for web variants, the GitHub CLI for release files. | [git](https://git-scm.com/docs), [gh](https://cli.github.com/manual/) |
| **NSIS, Inno Setup** | Two kinds of Windows installer the update can run. | [NSIS](https://nsis.sourceforge.io/), [Inno Setup](https://jrsoftware.org/isinfo.php) |

## Formats and standards

| Term | Meaning here | More |
| --- | --- | --- |
| **`hub-catalog/1`** | Schema name of the overlay file; a higher major version is refused. | [README](../README.md#hide-order-and-stop) |
| **`testing-export/1`** | The export format of testing.nvim that the monitor reads. | [testing.nvim](https://github.com/WKDSteve/testing.nvim) |
| **Baseline** (web platform) | The browser target of the page: features that are widely available. | [web.dev](https://web.dev/baseline) |
| **Semantic versioning** | The `X.Y.Z` numbering behind the tag releases `vX.Y.Z`. | [semver.org](https://semver.org) |
