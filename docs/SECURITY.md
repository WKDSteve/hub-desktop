# Security of the local server

`hub-desktop` is a web server on your own machine that can start and update programs. Anything on the machine, and any
web page you open in a browser, can try to talk to it. The guard, the pairing, the sessions and the limits are those of
[appkit](https://github.com/WKDSteve/appkit): **its `SECURITY.md` is the description of what holds for every app, and
its security matrix (`appkit-testkit`, `security_matrix!`) is the shared test of it.** This hub runs that matrix
(`crates/hub-desktop/tests/it/security.rs`). This page says what is the hub's own. The tests named below are in
`crates/hub-desktop/tests/it/` unless they carry a path.

## Sessions

The page of the hub opens with a link that holds a pairing code; the code is exchanged once for a session. The token of
the session is in the memory of the hub and in the `sessionStorage` of the tab, nowhere else.

A session ends

- with the **Sign out** button, which is in the header of every view: it posts to `/api/session/logout`, after which the
  token is dead at the hub, and the page shows the pairing state, also when the hub does not answer;
- when 16 sessions are open and another one opens: the oldest one ends;
- when the hub ends or starts again, an update of the hub included.

**There is no idle limit and no maximum age.** That is decided, not forgotten: the server listens on loopback only, has
one user, and keeps the tokens in memory only. On a machine that others use too, sign out or lock the screen.

Tested in `ui/e2e/hub.spec.ts` (the button, and the dead token) and by the matrix.

## What is the hub's own

| Thing | What holds | Where it is tested |
| --- | --- | --- |
| Every route needs a session | Only `hello` is open. The routes that read (`DATA_ROUTES`) and those that change something (`MUTATION_ROUTES`) refuse a request without a session; the latter are `POST` with a JSON body. | `hub.rs` (`every_route_of_the_hub_needs_a_session`); `launch_route.rs` (`the_guard_stands_in_front_of_every_route_that_changes_something`, `a_get_does_not_start_anything`); the matrix |
| A request never names a program | A start takes the id of an app of the catalog and one of a few words for the mode. The program is the one the detection found below its root, the arguments are written in the code, and no shell is used. | `launch.rs` (`a_program_only_ever_gets_one_of_the_argument_lists_of_the_code`); `launch_route.rs` |
| One start at a time | A second click, or a second tab, while an app is starting starts no second program. | `launch.rs` (`many_clicks_at_once_start_one_program_and_the_rest_are_told_it_is_starting`) |
| A run of tests is only asked for | **Run…** in the section Testing takes a repository and a file only when the export, read at that moment, has them. It opens testing-desktop, whose page asks before anything runs. | `monitor_run.rs` |
| An update is decided by the catalog and the machine | A request names an app, or all of them, and nothing else. | `update_route.rs` |
| No downloaded file runs unchecked | A build of a release must match its `SHA256SUMS`, and one whose attestation does not verify is never run. A build of the hub for which GitHub has no attestation at all is not run either. One whose attestation could not be checked (no network, not signed in; for the other apps also none there) is installed with a note, or refused with `update.require_attestation` in `config.json`. | `update_route.rs` (`a_build_that_does_not_match_its_sums_is_never_installed`, `a_build_whose_attestation_does_not_verify_is_never_installed`, `a_build_without_an_attestation_is_installed_with_a_note_unless_one_is_required`) |
| A clone is never overwritten | Only a clone on `main` without local changes is updated, and only fast-forward. | `update_route.rs` (`a_dirty_clone_or_one_on_another_branch_is_not_touched`) |
| Children end | What an update or the CI watcher starts is bound to the hub and ends with it, or when its time is up. What outlives the hub on purpose is in [PROCESSES.md](PROCESSES.md). | `update_route.rs` (`the_system_runner_ends_what_a_step_started_when_its_time_is_up`) |
| The page talks to the hub and to GitHub | The policy of the page allows its own origin and GitHub's API, for the update badge: public release data, asked without a token. | `hub.rs` (`the_page_may_reach_github_and_nobody_else`); `ui/e2e/hub.spec.ts` |
| Web variants have an origin of their own | Their pages come from a second port on loopback that has no API, no cookie and no pairing, and serves only the exact path of a page of the catalog. A flaw in such a page does not reach the session of the hub. | `webserve.rs` |
| No secret of another app, with one exception | To open ai-desktop signed in, the hub reads the control secret of that server and sends it only to it, after the server named the instance the hub expects. | `launch.rs` (`ai_of_another_instance_gets_no_secret_and_the_page_opens_without_a_ticket`) |
| Foreign files are read as foreign | The export of testing.nvim is refused when its schema, kind or size is not the expected one, and the page gets a fixed sentence for a problem, never a path. | `ui/e2e/hub.spec.ts` (`an export that cannot be read is said in a sentence, without its path`) |

What the page keeps in `localStorage` is the language, the theme and the last answers of the update check.

## What it does not do

- It is not a defence against someone who already runs code as you: they can start and replace your programs without the
  hub.
- `SHA256SUMS` is no signature. It says that a file is the one the release lists, not who made the release; that is what
  the attestation is for.

## Reporting

A hole in the guard belongs to appkit (see its `SECURITY.md`); one in what this page lists belongs here. Open an issue
without the details, or write to the maintainer.
