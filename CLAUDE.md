# hub-desktop (Rust-Hub + Svelte-Oberfläche: der Einstieg in alle eigenen Apps)

Der Hub listet die anderen `*-desktop`/`*-web`-Apps als Kacheln und startet sie mit einem Klick. Er hält keine
Daten und keine Engine: Dummy-Runtime auf `appkit-hub`, Routen unter `/api/hub/`, Seite eingebettet. Konzept:
`$REPOS_DIR/tasks-vault/ALL/Hub-Desktop-Konzept-2026-10-31.md`, Plan und Tasks: `tasks plan
--plan=hub-desktop/hub-desktop-vom-launcher-zum-hub`. Natives Bauen und Testen nur auf dem privaten Rechner
(`not-on-workstation`).

Die CI (`ci.yml`) läuft ganz auf gehosteten Runnern (Repo öffentlich), Jobs nebeneinander nach dem `plan`-Job aus
appkit `ci-kit`; die Pfade jedes Jobs stehen einmal in `.github/ci-plan.txt`, `ci-kit/check` (Job `hygiene`) hält die
Form. Ein Branch `ci/<name>` läuft dieselbe CI, bevor er auf `main` landet. Nur Rolling-Build und Release bauen ihr
Windows-Bein auf dem selbst gehosteten Runner (nie ein Pull Request dort, kein `pull_request_target`; siehe Kopf von
`.github/workflows/ci.yml`).

## Bauen und prüfen (vor "fertig")

```
cd ui && pnpm install --frozen-lockfile && pnpm check && pnpm test && pnpm build
touch crates/hub-desktop/src/ui.rs        # sonst bettet das Binary die alte Oberfläche ein
cargo build --locked
cargo fmt --all --check && cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --locked && (cd ui && pnpm e2e)   # echtes Binary + fake-app, Chrome, axe hell/dunkel
cd ui && pnpm web:test && pnpm web:build && pnpm web:e2e   # hub.html (Web-Hub), von der Platte in Chrome
python tools/check-control-chars.py
python tools/check-color-literals.py --tokens ui/src/palette.css      # keine Farbe außerhalb der Tokens von appkit-ui und der Palette
python tools/check-appkit-pin.py
python tools/sync-app-icons.py            # die Icons der anderen Apps sind, was gepinnt ist (offline)
python tools/check-lock-age.py --min-days 7
python -m unittest discover -s tools -p "test_*.py"   # die Python-Werkzeuge selbst
```

- Prüftakt mit `testing ci commit` (`.testing.lua`): das Standardprofil `full` enthält **weder e2e noch Blätter**
  (Lint, Unit, Builds, clippy, Rust-Tests); die gehostete CI fährt beides. Vor einem Push, der `ui/`, den Hub oder
  Blätter (`TESTS/sheets`) ändert, darum zusätzlich `testing ci commit HEAD --base=@{upstream} --profile=browser`
  (in einem Worktree ohne Upstream `--base=origin/main`): e2e, Web-e2e und die Testblätter der Engine `browser` mit
  `--strict` (Schritt `sheets`); ein eigener Blattlauf ist dann nicht nötig. Ein CLEAN von `full` allein reicht nicht.
- `pnpm e2e` und `pnpm web:e2e` heben sich unter Windows selbst auf Normal (`ui/e2e/priority.ts`, geprüft von
  `e2e/priority.spec.ts`), auch wenn sie über `testing ci commit` mit niedriger Priorität laufen: ein BelowNormal-Prozess
  bekommt keine CPU, solange Prozesse normaler Priorität jeden Kern füllen, und dagegen hilft keine längere Wartezeit.
- `pnpm build | tail -0` bricht den Build ab (SIGPIPE): `tail -1` nehmen.
- Temp-Ordner in der CI: jeder Job mit Tests bekommt einen eigenen, anfangs leeren (`JOB_TEMP`); nach `cargo test` prüft
  `tools/check-temp-leftovers.py --strict`, nach den Install-Skripten `--prefix hub-desktop-test-install` (ps1: `-<guid>`,
  sh: `.<zufall>`). Ein Test holt seinen Ordner immer über `appkit_scratch::Scratch`.
- Ein Fix ohne Test, der ohne den Fix rot wird, gilt nicht als fertig. Nach der Sabotage neu bauen (`touch` +
  `cargo build`), sonst bleibt der Test grün.
- `Cargo.lock`: `check-lock-age.py` verlangt Crates, die älter als 7 Tage sind. Meldet es eine zu junge Version:
  `cargo update -p <crate> --precise <ältere Version>`.
- Integrationstests sind **ein** Programm: eine neue Testdatei kommt nach `crates/hub-desktop/tests/it/` und als
  `mod <name>;` in `tests/it/main.rs` (geteilte Helfer: `use crate::common;`), nie als eigene Datei direkt in `tests/`
  (jede wäre ein eigenes Binary, das die ganze Lib neu linkt: `docs/BUILD-ZEITEN.md`). Einzeln: `cargo test --test it
  <modul>::`. Eigene Programme bleiben nur `window_program.rs` und `releases_origin.rs` (laufen auch im Profil
  `release-test`).
- Release-Tests mit `--profile release-test` (`release` ohne LTO, `Cargo.toml`), nie mit `--release`: fat LTO kostet
  nach einer Änderung das Vierfache und beweist für die Tests nichts (sie hängen an `debug_assertions`).

## Nie aus einer Claude-Sitzung

- **`hub-desktop install`, `start`, ein Autostart** und dasselbe der Geschwister (`tasks-hub install|start|autostart`)
  nicht ausführen: Die Claude-App leitet AppData und HKCU um, ein Lauf würde die falschen Orte verändern. Das Binary
  nur gegen einen Fake-Ordner starten (`HUB_DESKTOP_CONFIG_DIR`, `HUB_DESKTOP_PORT`, `HUB_DESKTOP_NO_LAUNCH=1`, siehe
  `crates/hub-desktop/tests/it/cli.rs`); Tests mit Ordnern über `appkit_scratch::Scratch`, nie gegen den echten Rechner.
- `scripts/test-install-live.ps1` (echte Links, Startup-Ordner, Run-Key) läuft nur im CI-Job `rust` auf dem gehosteten
  Runner und lehnt jeden anderen Rechner ab; nie lokal „zum Probieren“ mit gesetzten CI-Variablen starten. Ein
  Tag-Release prüft `python tools/check-tag-release.py vX.Y.Z [--files]`.
- **Runner-Guard** (Rolling-Build und Release): Ein Lauf auf dem self-hosted Runner wird abgelehnt, bis der Nutzer den Commit freigibt. Nie
  selbst freigeben; dem Nutzer die Befehle nennen:
  `nvim -n -i NONE --headless -u NONE -l E:/repos/testing.nvim/scripts/testing.lua ci trust WKDSteve/hub-desktop <sha>`,
  dann `gh run rerun <id> -R WKDSteve/hub-desktop`. Vorher `pwsh $env:NVIM_CONFIG_DIR\scripts\runners.ps1 ensure
  hub-desktop`.
  Eigene, lokal erzeugte Commits gibt der pre-push-Hook frei, den der Nutzer mit `testing ci hook install --auto-trust`
  installiert (testing.nvim `docs/RUNNER-GUARD.md`); Claude installiert ihn nicht und führt `trust` nie selbst aus.

## appkit (der geteilte Unterbau)

- Wächter, Pairing, Installation, Kindprozess-Start (`launch::spawn`), Browser-Öffner (`browser::open`) und die
  Sicherheitsmatrix liegen in [appkit](https://github.com/WKDSteve/appkit) (`E:/repos/appkit`), eingebunden per Tag in
  `[workspace.dependencies]` von `Cargo.toml` und in `ui/package.json` (`appkit-ui`, `appkit-web`). Eine Änderung dort:
  erst in appkit (CI grün, neues Tag nach dessen `docs/RELEASING.md`), dann hier das Tag heben (`Cargo.toml`,
  `ui/package.json`, später die `uses: WKDSteve/appkit/release-kit/...@<sha>`), `cargo update -p appkit-hub`,
  `cd ui && pnpm install`, `python tools/check-appkit-pin.py`. `python tools/bump-apps.py <tag> --worktree` in appkit macht
  das für den Hub und die anderen Apps (mit `--apps hub-desktop` nur für ihn; senkt nie einen Pin). Danach hier die
  Schritte von "Bauen und prüfen" laufen lassen: das Skript prüft nur Pins und das Alter der Crates.
- Nach jedem `pnpm add`/`pnpm update` in `ui/`: `python <appkit>/ci-kit/check_pnpm_resolution.py --lock
  ui/pnpm-lock.yaml` lesen (in der CI der Schritt `ci-kit/pnpm-resolution`). pnpm 10 kann die `resolution:` von
  `appkit-ui`/`appkit-web` in `pnpm-lock.yaml` ohne `path:` umschreiben (lokal läuft es weiter, ein frischer
  `--frozen-lockfile`-Install entpackt das ganze appkit-Repo); die Prüfung wird dann rot. Zeilen aus dem Basis-Lock
  zurückholen. `gitHosted: true` und `integrity` verlangt sie nicht: pnpm 10.29.2 schreibt `{path, tarball}`.
- Gleichzeitig an appkit und hier arbeiten: `[patch."https://github.com/WKDSteve/appkit"]` in einer **nicht
  eingecheckten** `.cargo/config.toml`; nie einen Pfad in `Cargo.toml` committen. Ein `[patch]` schreibt `Cargo.lock`
  um: danach `git checkout -- Cargo.lock`.

## Aufbau

- `crates/hub-desktop/src/`: `lib.rs` (`IDENTITY`: App `hub-desktop`, Binary `hub-desktop`, Port 17610, `route_ns` `hub`),
  `server.rs` (Dummy-Runtime, Routen, `DATA_ROUTES` für die Matrix), `app.rs` (`serve`, `open`, Doppelklick),
  `background.rs` (`stop`/`install`/`uninstall` aus dem Kit), `ui.rs` + `build.rs` (die gebaute Oberfläche im Binary).
- Der Release-Build ist ein Fenster-Programm (`windows_subsystem = "windows"`, `appkit_core::console::attach_parent`
  als Erstes in `main`, Fehler über `console::report`; Test `tests/window_program.rs`, nur mit `cargo test --profile
  release-test` aussagekräftig, so in der CI). Ohne Argument (Link, Doppelklick) startet er den Hub im Hintergrund (`hub.log`) und
  öffnet den Browser gepairt, wie `start --open`; ein Debug-Build (eigene Konsole) läuft im Vordergrund. Ein laufender
  Hub wird nicht ein zweites Mal gestartet. PowerShell wartet in Skripten auf das Fenster-Programm, am Prompt nicht.
- `config.json` schreibt der Hub nur über `config::update_file` (Laden, Ändern, Schreiben unter der Sperre
  `config.json.lock` des Kits), nie `load_file` und danach `save_file`: Apps ändern `start_with_hub` in derselben
  Datei (`appkit_hub::loginstate`). Test: `config::an_app_adds_to_the_list_while`.
- Neue Route: in `server::routes` **und** in `DATA_ROUTES`, sonst probiert die Matrix sie nie. Jede Route unter `/api/`
  braucht eine Sitzung, bis sie bewusst geöffnet wird (nur `hello` ist offen).
- Der Start anderer Apps nur per argv über `appkit_hub::launch::spawn`, Programmpfade nur aus der Erkennung, nie aus
  einem Request oder aus `config.json`; Single-Flight je App (Konzept §6, §8).
- Ports: 17610 Hub, 17611 Web-Listener, 17618 testing-hub; die Liste steht in `appkit-testkit/src/ports.rs`.
- Katalog, Erkennung, Start: `catalog.rs` (feste Tabelle), `paths.rs` (Platzhalter + Wurzelprüfung; neben den festen
  Wurzeln nur `{$<APP>_INSTALL_DIR}`, z. B. `STREAMTAP_INSTALL_DIR`, vor dem Standardort), `probe.rs`
  (Loopback, 300 ms), `detect.rs`, `launch.rs` (argv je Startart, Single-Flight), `webserve.rs` (Listener 17611: nur der
  exakte Pfad `/<repo>/<datei>` eines Katalog-Eintrags, Host-Prüfung, CSP als Header). Start und Erkennung lesen die
  Variablen aus derselben Quelle: `userenv::UserEnv` (Registry wie Explorer, nach einem `setx` neu), vor jedem Start
  und vor jedem Blick (`Detector::with_user_env`, `Detector::env`); ist sie nicht lesbar, das `Env` vom Start. Neue Startart = neue Variante in
  `catalog::Native` plus ein Zweig in `launch.rs` mit Test, dass nur die dort geschriebenen argv-Listen vorkommen.
- Tests starten Programme nur über `crates/fake-app` (schreibt argv und cwd in `fake-app.log` neben sich); der Browser ist
  im Test eine Datei (`Browser::Log`, im Binary `HUB_DESKTOP_BROWSER_LOG`). `HUB_DESKTOP_WEB_PORT` setzt den Port des
  Web-Listeners (Tests nie auf 17611). `0` heißt bei beiden Port-Variablen „ein freier Port“ (der Link nennt ihn);
  die Sheets nutzen das, weil der Hub des vorigen Sheets feste Ports noch halten kann.

## Icons (Regel APP-11)

- Eigene Icons: `assets/icons/hub-*/`; `hub-<variante>-<n>` hat n Speichen (1 bis 10), die Kreise in den Farben ihrer
  Plätze. Das Programm zeigt fest fünf (`hub-desktop`). Leiste, Tab und die eigenen Links zeigen je installierter App
  einen Kreis in deren Farbe: die eine Tabelle `assets/icons/hub-colors.json` (Reihenfolge = `CATALOG`, Tönung der
  Familie aus `FAMILIES` von `icons.mjs`, streamtap/pult/takt aus ihrem Icon; Tests in `hubicon.rs` und
  `hubmark.test.ts` halten Reihenfolge und Farben). Die Seite zeichnet das SVG selbst (`ui/src/lib/hubmark.ts`,
  `logoFor`; ein Test hält es byte-gleich mit den Dateien des Tools): Hub `blob:` (CSP von appkit `img-src 'self'
  blob:`), `hub.html` `data:`. Neue App im Katalog: Farbe in `hub-colors.json` dazu. Die Icons der Kacheln gehören den Repos der
  Apps: `assets/icons/_borrowed/` hält gepinnte Kopien, `SOURCES.json` nennt Repo, Pfad, Commit und SHA-256. Nie von Hand ändern; `python tools/sync-app-icons.py
  --update` holt alle vom `main` der Besitzer (braucht `gh`, streamtap ist privat), ohne Argument prüft es offline.
- Neue App im Katalog: Eintrag in `SOURCES.json` (`repo`, `path`), `--update`. Ohne Icon zeigt die Kachel den Anfangsbuchstaben.
- Das Programm trägt sein Icon selbst: `assets/hub-desktop.res` (schreibt der Generator, nie von Hand) gibt `build.rs` dem
  Linker; Explorer zeigt die erste Gruppe (fünf Speichen), danach folgen `hub-desktop-1` bis `-10` (Index n = n Speichen,
  `hub-desktop.exe,<n>`); `tests/it/program_icon.rs` prüft alle elf und lässt Windows sie zählen. Neu erzeugen:
  `node icons.mjs res <hub-desktop.ico> <hub-desktop-1.ico> … <hub-desktop-10.ico> assets/hub-desktop.res` im
  tasks-vault (`TOOLS/scripts/app-icons`; `install` tut es mit).
- Links (`linkicon.rs`, nur Windows, nie in einem Test: `ciwatch::allowed`): 10 s nach dem Start und dann jede Minute
  liest der Hub die installierten Apps wie die Seite (`Detector::installed_ids`, ohne Login-Einträge, ohne Cache).
  Bei geänderter Menge zeichnet er das Icon selbst (`hubicon.rs`: Supersampling, `.ico` mit unkomprimierten
  32-bit-Bitmaps 16 bis 256 px, ohne Crate; das Wort `desktop` der großen Fassung fehlt, der Hub zeichnet keinen
  Text) nach `<config>/link-icons/hub-<apps>.ico` (der Name folgt der Menge, weil die Shell Icons nach Dateinamen
  hält; eine Datei mit derselben Zeichnung bleibt unberührt, alte gehen, sobald alle Links folgen) und gibt es den Links über appkit `shell_link::set_icon` (nur
  Links, deren Ziel genau das laufende Programm ist; nichts angelegt, nichts Fremdes geändert, Fehler nur ins Log).
  Keine App oder Datei nicht schreibbar: das Programm-Icon mit so vielen Speichen (`hub-desktop.exe,<n>`). Wo die
  Links liegen, sagt appkit `background::link_paths`. Tests nur gegen Links und Config-Ordner im Testordner
  (`tests/it/linkicon.rs`); der Handlauf (Desktop, Startmenü, Taskleiste) ist eine Abnahme-Task.
- `ui/src/lib/icons.ts` wählt die Variante nach dem, was die Kachel öffnet. Vite macht daraus eine Datei (Hub, CSP
  `img-src 'self'`) oder eine `data:`-URL (`hub.html`, CSP `img-src data:`).

## Tray und Autostart (M7)

- `tray.rs` (nur Windows): `hub-desktop tray` = `app::serve_until` auf der tokio-Runtime + Icon (`tray-icon`, ohne
  WebView) und die Nachrichtenschleife (`winit`) auf dem Hauptthread; `main` baut die Runtime darum selbst. Menü und
  Ids in `traymenu.rs` (plattformneutral, getestet): "Open hub", je installiertem Kit-Hub Zustand + Open/Stop über den
  `Launcher`, "Quit hub". Der Zustand kommt aus `Detector::kit_hubs` (alle 5 s, ohne `reg.exe`, Cache unberührt),
  nie aus `apps()`. Das Icon ist die Gruppe 1 aus `assets/hub-desktop.res`; fehlt der Infobereich, 15 Versuche im
  Abstand von 2 s, dann endet der Hub.
- `start` (und der Doppelklick des Release-Builds) startet `tray` über appkit `start_as(.., "tray", Program::Window)`:
  kein `CREATE_NO_WINDOW`, eigene Prozessgruppe, `hub.log`. Debug-Build: `Program::Console`. Andere Systeme: `serve`.
- `serve_until` endet auch auf `<program> stop` (Control-Route, `presence().asked_to_end()`); Test in `tests/it/cli.rs`.
  `ServeOptions::alone` (`serve`, Doppelklick des Debug-Builds): ein Hub mit `HUB_DESKTOP_DETACHED` (also `start` ohne
  Tray) endet über appkit `left_alone`/`has_order` (`keep_running`, Login-Stand, gekoppelte Geräte); der Tray übergibt
  `false`. `start --open`/Doppelklick: `app::open_or_stop` stoppt einen eben gestarteten Hub, wenn die Seite nicht aufgeht.
- `login.rs`: `autostart on|off|status` gegen `LoginEntries` (Programm `SystemLogin` über appkit, Tests ein Fake, nie die
  echte Registry). `on`: eigener Login-Eintrag (seit appkit v0.60.0 `<app>.lnk` im Startup-Ordner, alte Run-Werte zählen und gehen), dann `start_with_hub` in `config.json`, dann die Einträge von
  `TAKES_OVER` (= appkit `loginstate::TAKEN_OVER`: tasks, rules, testing; nicht pult) entfernen. `off` gibt den Apps
  der Liste ihren eigenen Login-Eintrag zurück (installierte Kopie), die Liste bleibt für das nächste `on`.
- `start_with_hub`: nur Kit-Hubs, je einmal; der Tray startet sie mit `Request::Background` (argv `["start"]`, keine
  Seite, nicht bei `setup`) über `launch::spawn_with` mit `<APP>_STAY=1`: der Hub bleibt ohne Seite (`has_order`).
- Ein Stand (Entscheidung 15): ob eine App mit der Anmeldung startet, lesen und schalten Kachel und App gleich, über
  appkit `loginstate` (`is_on`, `set`): eigener Login-Eintrag, oder `start_with_hub` solange hub-desktop selbst startet.
  Kachel: Menüpunkt "Start at login" (`kind: 'check'`, nur bei `autostart` true/false), Route
  `POST /api/hub/apps/{id}/autostart` `{ "on": bool }` (in `MUTATION_ROUTES`, nur Kit-Apps) über `Prefs::set_autostart`.
  Leser und Schreiber hängt nur `app.rs` an (`with_autostart`, `Prefs::with_login`); die Tests geben eigene mit
  Fake-Login und `HUB_DESKTOP_CONFIG_DIR` (`tests/it/autostart_route.rs`), nie die echte Registry. Was nur live geht:
  Testblatt `TESTS/sheets/autostart-one-state.sheet.lua` (manuell).
- Ein Kit-Hub, der noch ein Konsolenprogramm ist, bekommt aus dem Tray (Fenster-Programm ohne Konsole) ein eigenes
  Konsolenfenster: erst die Fenster-Programm-Builds der Apps (`hub-ist-fenster-programm-…`) machen das unsichtbar.

## Overlay und Stop (M2, Teil 1)

- `overlay.rs`: `catalog-overlay.json` im Config-Ordner, Schema `hub-catalog/1`. Nur ausblenden, ordnen, `web_root`;
  höhere Major-Version wird abgelehnt, Unbekanntes ignoriert, nie ein Programm oder eine Startart. Eine unbrauchbare
  Datei stoppt den Hub nie (Hinweis in der Konsole). Ein ausgeblendeter Eintrag wird nicht gelistet, gestartet,
  gestoppt und nicht ausgeliefert (`Detector::hides`).
- Stop: `POST /api/hub/apps/{id}/stop` (steht in `MUTATION_ROUTES`), nur für `Native::AppKitHub`, nur wenn der Hub der
  App läuft; das Programm der Erkennung wird mit dem einen Argument `stop` gestartet. Der Hub liest nie das Secret
  einer App und beendet nie selbst einen Prozess.
- Autostart-Anzeige: appkit `loginstate::is_on` (der eine Stand, siehe "Tray und Autostart") wird nur in `app.rs` an
  den `Detector` gehängt (`with_autostart`); ohne ihn, also in den meisten Tests, weiß der Detector nichts (`None`) und
  liest nie die Registry. Die Kachel sagt „Starts at login“ / „No autostart“, bei `None` nichts.
- Build: `GET /api/hub/apps` nennt je laufender Kit-App `build` (aus `hello.build`, appkit ab v0.29.0; nur 1 bis 40 Buchstaben/Ziffern, sonst `null`).
- Update-Badge: Die Seite fragt `api.github.com` (`ui/src/lib/updates.ts`), der Hub nie (für den Badge; ein Update
  auf Knopfdruck holt die Release-Dateien über `gh`, siehe "Updates"). Nur auf Knopfdruck ("Check for updates"), höchstens
  einmal am Tag je App (`localStorage`, mit try/catch), nur öffentliche Repos, ohne Token und Cookies, nur Apps, deren `build` eine
  Commit-ID ist (7 bis 40 Hex-Zeichen; `dev` o. ä. wäre nie vergleichbar). 404 heißt "kein Rolling-Release" (kein Badge, die anderen Apps werden
  weiter gefragt), 403/Netz/Timeout (`ASK_TIMEOUT_MS`, 15 s) heißt "GitHub antwortet nicht" und beendet die Runde.
  Gelesen wird aus `releases/tags/latest` allein der Titel `Rolling build (<sha>)`; jede andere Form heißt "nicht bekannt", nie ein Badge.
  Erlaubt ist das durch `GuardRules::with_connect_src(RELEASES_ORIGIN)` in `server.rs` (appkit ab v0.30.0, die CSP bleibt sonst
  `connect-src 'self'`); `hub.html` hat `connect-src 'none'` und keinen Knopf.
- Demo-Schalter (nur Debug-Build): `HUB_DESKTOP_RELEASES_ORIGIN=http://127.0.0.1:<port>` (genau so, sonst GitHub mit
  Hinweis in der Konsole) biegt den Badge auf einen lokalen Fake um: `releases::Releases::of` (ein Release-Build
  ignoriert die Variable, `cfg!(debug_assertions)`), CSP über appkit `with_loopback_connect_src` statt
  `with_connect_src`, und `GET /api/hub/updates` nennt den Origin als `releases`. Die Seite lernt ihn nur dort
  (`UpdateChecker.useOrigin`, `releasesOrigin`: GitHub oder `http://127.0.0.1:<port>`, alles andere GitHub), nie aus
  dem Link oder `localStorage`; was ein Fake nennt, liegt unter einem eigenen Schlüssel. Belegt von
  `tests/releases_origin.rs` (in der CI auch mit `--release`) und `e2e/update.spec.ts` (Demo-Maschine).
- Maschinen der Testblätter: `ui/e2e/machine.ts` ist die eine Maschine der e2e-Tests und der Blätter, ohne Playwright
  (`startHub`, `SHEET_MACHINES`). `node ui/e2e/demo.ts <ordner> [--machine=demo|empty|installed|overlay|export]` legt eine
  davon in einem Ordner an, startet den Hub, druckt den Pairing-Link und endet mit stdin. `demo` (Standard, `DEMO`):
  laufender Fake-tasks-hub mit `build`, Fake der Releases mit neuerem Build (App `hub-demo`, Blatt `button-looks`,
  Knopf „Update“); `empty` (nichts installiert, kein Vault) ist die App `hub` (Blätter `ci-options`, `not-installed`, `sign-out`);
  `installed`, `overlay`, `export` sind die Apps `hub-machine`, `hub-overlay`, `hub-export` von
  `.testing.lua` (Blätter `tiles`, `overlay`, `testing-monitor`). Eine neue Maschine für ein Blatt kommt in
  `SHEET_MACHINES`, nie in ein zweites Skript.
- Der Hub selbst geht mit in dieselbe Runde (`updates::selfApp`, Schlüssel `SELF_ID` = `hub-desktop`, Repo
  `WKDSteve/hub-desktop`), mit dem Build aus seinem `hello` (über appkit ab v0.89.0); ein Release und ein lokaler Build
  `…dirty` sind keine Commit-ID und werden nie gefragt. Einen neueren Build nennt der Reiter „About“
  (`App.hubUpdate`, `[data-hub-update]`) mit Link auf den Rolling-Release; keine Kachel; das Update auf Knopfdruck steht unter „Updates (M2, Teil 2)“ (Der Hub selbst).

## Updates (M2, Teil 2)

- `update.rs`: `GET /api/hub/updates` (in `DATA_ROUTES`), `POST /api/hub/apps/{id}/update` und `POST /api/hub/update-all`
  (beide in `MUTATION_ROUTES`, Body `{}` wird nicht gelesen). Eine Warteschlange, ein Job nach dem anderen; "Update all"
  reiht jede App mit etwas Aktualisierbarem ein und macht nach einem Fehler weiter. Fortschritt holt die Seite per
  Polling (1 s), solange ein Job `queued`/`running` ist.
- Programme: `git`/`gh` aus einem absoluten `PATH`-Ordner, beim Start gefunden (`update::Tools::find`), und die
  geprüfte Release-Datei selbst; nie PowerShell oder ein Skript des Release. Ausgeführt über `update::Runner`
  (Programm `SystemRunner` = `appkit_core::child::run_lines`: argv, stdin leer, Pipes, kein Fenster, an den Hub
  gebunden, im Log benannt, Ende samt Enkeln nach `step_timeout` 10 min, je Strom höchstens `MAX_OUTPUT`; Umgebung
  geerbt mit `GIT_TERMINAL_PROMPT=0`, `GH_PROMPT_DISABLED=1`, ohne `PSModulePath`). `Step::leftovers`: `End` für
  git/gh, `Keep` für Install/Setup (der neu gestartete Hub der App bleibt). Tests: Fake-Runner
  (`tests/it/update_route.rs`), `SystemRunner` nur gegen `fake-app` (`--say`, `--err`, `--sleep`, `--exit`, `--env`,
  `--mark`, `--spawn`). Lint: `tools/check-process-starts.py` (aus appkit) mit `tools/process-starts.allow`.
- Web-Teil: nur `<clone>/.git`, Branch `main`, `status --porcelain --untracked-files=no` leer, dann `pull --ff-only`,
  danach `<entry>` gegen `SHA256SUMS` des Klons (`sums.rs`, SHA-256 ohne Crate). Ohne `SHA256SUMS` oder ohne Zeile:
  Hinweis, kein Fehler (wie `start-tasks.cmd /update`). Die Klone brauchen `*.html -text` und `SHA256SUMS -text` in
  `.gitattributes` (sonst macht `core.autocrlf` CRLF daraus und die Summe passt nie).
- Nativer Teil: nur `machine::Role::Private` (`NVIM_MACHINE_ROLE` leer/`default` ohne AzureAD-/`TRI-`-Hinweis; jeder
  andere Wert ist `role_unclear` und installiert nichts), nur Windows, nur `install.hint: release` mit `install.file`.
  `gh release download latest -p SHA256SUMS -p <file>` in `<config>/updates/<id>-<pid>-<nanos>` (danach weg), die Datei
  gegen `SHA256SUMS`, Attestierung, dann je `catalog::Setup`: `Program` (nur `Native::AppKitHub`) `<file> --version`,
  `<file> install`; `Nsis` die Datei ohne Argument, `Inno` mit `/CURRENTUSER /NORESTART` (Setups sichtbar, nie still,
  Entscheidung 2026-11-14). Ein Setup wartet auf die Person: der Schritt heißt `setup` (die Seite sagt, das Fenster
  warte, evtl. hinter dem Browser: vermutlich die Vordergrundsperre von Windows, nicht belegt), und ein Setup, das nach
  `step_timeout` beendet wurde (`Ran::timed_out`), ist `setup_timeout`, nicht `install_failed`. Ohne passendes `Setup` `no_installer`. Kit-Apps stoppen/ersetzen/starten sich im eigenen
  `install`; ein laufender `LoopbackServer` (ai-desktop) ist `close_first`. Während des Installs hält der Updater den Flight des `Launcher`
  (`reserve`): ein Klick bekommt `starting`.
- Attestierung (nativer Teil, zwischen Summen und Install): `gh attestation verify <file> -R <repo> --signer-workflow
  <repo>/.github/workflows/rolling.yml`, Zeitlimit `attest_timeout` 60 s, Urteil in `update::verdict` (wie die
  Install-Skripte des Release-Kits: nur was `gh` selbst "verification failed"/"mismatch"/"does not match" nennt, ist
  falsch und stoppt; alles andere, auch ein Zeitlimit, ist "nicht geprüft" und nur mit `update.require_attestation`
  in `config.json` ein Abbruch). Der Job trägt `attestation`: `attested`, `not_checked`, `failed`. Keine eigene
  Sigstore-Prüfung. Tests mit dem `gh`-Stub: jeder `gh`-Aufruf der Fake-Runner unterscheidet `release` und
  `attestation` am ersten Argument.
- Codes an die Seite sind feste Wörter (`ui/src/lib/updating.ts` übersetzt sie); Ausgabezeilen gehen als Text an die
  gepairte Seite (`clean_line`: ohne Escape-/Steuerzeichen, 300 Zeichen, die letzten 40), Startfehler mit Pfad nur in
  die Konsole.
- Browser-Tests: das Fixture setzt immer `NVIM_MACHINE_ROLE=workstation` (sonst würde ein e2e-Lauf mit dem echten `gh`
  echte Releases installieren); `tasksWebClone: 'behind' | 'dirty'` baut einen echten Klon mit Origin im Testordner.
- Offen: Art 2 der Task (Klon einer nativen App pullen und bauen) hat keinen Katalog-Eintrag; Folge-Task im Vault.
- Der Hub selbst (`update::SELF_ID`, nicht im Katalog, nicht in "Update all"): `POST /api/hub/update-self` (in
  `MUTATION_ROUTES`), Stand unter `hub` in `GET /api/hub/updates` (`Updater::self_view`). Dieselben Schritte wie
  `Setup::Program` (`fetch`: Download, Summen, Attestierung; dann `--version`), aus `SELF_REPO`/`SELF_FILE`; nur das
  `install` startet `Runner::start_apart` (appkit `launch::spawn`, nicht an den Hub gebunden), denn es stoppt den Hub.
  Der Job endet mit `handed_over`; danach nimmt der Hub keine zweite Anfrage an (`already`) und startet kein
  App-Update mehr (es wäre ein Kind des gehenden Hubs): neue Anfragen `hub_updating`, Wartendes `skipped`
  (`Updater::leave_the_queue`). Der Download-Ordner der
  Übergabe bleibt, `Updater::sweep_self` räumt ihn beim nächsten Start bzw. Selbst-Update. Seite: Knopf "Update the
  hub" im Reiter "About" nur bei bekanntem neuerem Build (`[data-hub-update-button]`, Hinweis auf das neue
  Pairing per `aria-describedby`). Tests: `tests/it/update_route.rs` (Fake-Runner mit `start_apart`), e2e mit
  abgefangenen Routen (`hub.spec.ts`, der Fixture-Hub bleibt Workstation).
- Terminal (`terminal_update.rs`): `hub-desktop update [--check|--build]` nimmt denselben Weg wie der Knopf
  (`Updater::prepare_self`), nur das Ende unterscheidet sich: läuft der Befehl aus der installierten Datei, übergibt er
  (`hand_over`, `start_apart`) und endet, sonst wartet er und fragt das installierte Programm. Nie ein zweiter
  Lade- oder Prüfweg. Rollender Kanal: liegt der eigene Commit vor `latest` (Build aus dem Klon), ist der Hub aktuell
  (`stand_to_rolling`, `gh release view` und `gh api …/compare`). `--build` (`selfbuild.rs`): `pull_clone`, dann die
  Schritte von `build-install.ps1` per argv, nie eine Shell (`pnpm.cmd` wird aufgelöst); wer dort einen Schritt ändert,
  ändert ihn in beiden. Gesperrt: Workstation, unklare Rolle, Claude-Sitzung, erhöht (`whoami /groups`; Debug-Build:
  `HUB_DESKTOP_ELEVATED`).
- Eine Sperre für alle Updates (`update_lock.rs`, `<config>/updates/update.lock`): Seite und Terminal sind zwei Prozesse;
  wer ein Update ausführt, hält sie, der andere bekommt `update_elsewhere`. Eine Übergabe gilt 120 s weiter oder bis ein
  Hub startet (`sweep_self`). Tests: `tests/it/terminal_update.rs` (Fake-Runner; dazu das echte Debug-Programm in Ordnern
  des Tests mit `fake-app` als `gh`).
- Kopfzeile (`App.svelte`): eine Zeile aus Logo, den Bereichen Apps, Testing (nur wenn es etwas zu zeigen gibt), dem
  Knopf Options (`#open-options`), dem Menü Help, rechts Sign out. Die Bereiche sind Knöpfe in einer `nav`
  (`aria-current="page"`, Pfeiltasten gehen nur über die Bereiche); es gibt keinen Reiter "Updates" mehr: die
  Ausgabe je App und die Zeilen für die Web-Varianten stehen unter den Kacheln (`Updates.svelte`, nur wenn es etwas zu
  zeigen gibt, ein laufendes Update markiert Apps in der Zeile). Filter und die Knöpfe Neu suchen, Nach Updates
  suchen, Alles aktualisieren stehen in einer eigenen Zeile darunter, nur unter Apps. Ids der Knöpfe: `#tab-<bereich>`.
- Optionen (`Options.svelte`): ein Float (`OptionsFloat` aus appkit-ui, nicht modal, neben `main`) mit den Reitern
  General (`GeneralOptions.svelte`), Updates (`AutoUpdates.svelte`, nur mit `app.auto`), CI watcher
  (`CiOptions.svelte`, nur mit Einstellungen des Hubs) und About. `App.openOptions(<reiter>)` öffnet ihn. Das Kit
  zeichnet einen Reiter bei jedem Öffnen neu: Ungespeichertes und das `warnBeforeUnload` liegen darum in
  `Options.svelte`, nie im Reiter. Text bleibt unter `70ch` (`.measure`). Meldungen liegen in `.messages` über dem Float
  (auf schmalen Fenstern steht er als Blatt dort, wo die Meldung steht). Optionen sind kein Bereich und stehen nicht in
  der Adresse.
- Reiter "About" der Optionen (`About.svelte`, `lib/about.ts`): Version, Links (`AboutLinks`), Stand des Hubs, Release-Knopf, Grund,
  warum hier nichts installiert wird. "Check the hub for updates" ist `POST /api/hub/check-self` (in `MUTATION_ROUTES`,
  `Updater::hub_releases`): nur auf Knopfdruck `gh release list` auf `SELF_REPO`, lädt nichts. Ein Test-Hub fragt nie
  (`app.rs`: `asking_releases(ciwatch::allowed)`, sonst `not_available`). Die Seite fragt GitHub dafür nie selbst.
- Testing und die Optionen liegen in einem eigenen Chunk (`ui/src/areas.ts`), den die Seite beim ersten Öffnen eines
  davon lädt; das Start-Skript trägt nur Apps (Budget in `ci.yml`). Ein neuer Bereich kommt dort hinein.
- Hilfe: Menü "Help" (`MenuBar`, `DocsDialog` aus appkit-ui, erst beim Öffnen geladen), Taste `?`; Texte je Sprache in
  `ui/src/help/{en,de}/*.md` (`help.test.ts` hält beide Sprachen gleich). Wer Reiter, Kachel-Aktionen, Update oder
  Tasten ändert, zieht diese Seiten nach.
- Kanal des Hubs (`channel.rs`, Entscheidung Stefans 2026-12-08 „Tag → nächster Tag“): `rolling` (`HUB_DESKTOP_BUILD`
  aus `rolling.yml`), `tag` (`HUB_DESKTOP_RELEASE=1` aus beiden Build-Jobs von `release.yml`), sonst `local` (auch
  `cargo build --release`). `tools/check-rolling-workflow.py` hält die Marken an ihrem Ort. `hub` in
  `GET /api/hub/updates` nennt `channel` und `version`; `local` ist `local_build` (kein Angebot, kein Update). `tag`:
  `update-self` fragt `gh release list … --exclude-drafts --exclude-pre-releases`, nimmt das höchste `vX.Y.Z` über der
  eigenen Version (`channel::newest_tag_above`, keins: `up_to_date`), lädt es und prüft mit `release.yml`; das
  Tag-Release trägt dafür neben dem Zip die nackte `hub-desktop-windows-x86_64.exe` (`expect: 4`). Nie ein Tag aus der
  Anfrage. Die Seite fragt bei `tag` `releases?per_page=30` (`newestTag`, `stateOfApp`, Vergleich nach Zahlen).
  `HUB_DESKTOP_CHANNEL` (nur Debug-Build) setzt den Kanal für Demo-Maschine und e2e (`TAG_HUB` in `machine.ts`).
  v0.1.0 hat die Marke nicht und bekommt nie ein Angebot.

## Updates ohne Klick (`auto_update.rs`, `auto_host.rs`)

- Vorgabe ist **aus** (Stefans Entscheidung): nichts wird ohne Klick installiert, bis eine Person ein Kästchen setzt.
  Die Wahl (`auto-update.json`) und das Gedächtnis der Runden (`auto-update-state.json`) liegen im State-Ordner der
  Familie (`$XDG_STATE_HOME/appkit-family`, sonst `<home>/.local/state/appkit-family`), nie unter `%LOCALAPPDATA%`;
  ein Hub eines Tests (`ciwatch::allowed`) nimmt `<config>/appkit-family` und liest nie die Wahl der Person. Eine
  kaputte Datei heißt „alles aus“ plus Satz und wird nie überschrieben.
- `auto_update.rs` hält nur die Regeln (`decide`, `round`, `presence_settled`, hinter dem Trait `Host`, Tests mit
  einem Fake). `auto_host.rs` ist die Programmseite: `SystemHost` (Erkennung + Updater), `Desk` (was die Seite liest
  und schreibt), `watch` (erste Runde nach 2 min, dann alle 6 h; nach 10 min erneut, wenn etwas wartete oder eine Wahl
  sich änderte; fällig nach der Uhr der Maschine, alle 60 s geprüft). **Nie in einem Hub eines Tests** (`app.rs`).
- Ersetzt wird eine App nur, wenn sie nachweislich nicht läuft, der Build nachweislich neuer ist (installiertes
  Programm `--version` → `(build <sha>)`, Titel des Rolling-Release, `gh api …/compare` sagt `ahead`; alles andere ist
  „nicht bekannt“) und die Seite des Hubs 5 min keine ändernde Anfrage sah (`person_at_the_page` in `server.rs`
  zählt jedes `POST`, kein `GET`). Setups mit eigenem Fenster und der Hub selbst nie ohne Klick.
- Ein Job ohne Klick (`Updater::request_part`, `Only::Native` oder `Only::Web`, nie beides) verlangt die Attestierung
  immer, unabhängig von `update.require_attestation`, und fragt direkt vor dem Austausch zurück (`Asked::question`,
  nach `--version` des neuen Builds, vor dessen `install`). Der Job wartet dabei in keinem Schritt, also läuft kein
  Zeitlimit; die Antwort kommt vom Thread der Runde (Blocking-Pool), der dafür die App neu ansieht (bis 35 s). „Nein“
  ist `skipped`/`stopped`, nichts wird ersetzt.
- Routen: `GET /api/hub/auto-update` (in `DATA_ROUTES`), `POST /api/hub/auto-update/settings` (in `MUTATION_ROUTES`;
  genau eines von `{"all": bool}`, `{"id": "<app>", "on": bool}`, `{"hint_shown": true}`, `{"seen": true}`; eine App
  nur aus dem Katalog). Tests: `tests/it/update_route.rs` (Fake-Runner, `Hub::round`), nie ein echtes `gh`.

## Monitor (M3, Teil 1)

- `monitor.rs`: liest den Export-Ordner von testing.nvim (`testing-export/1`, `testing export --out`), den
  `config.json` mit `testing_export` benennt (absoluter Ordner, nicht über die API änderbar). Route `GET /api/hub/monitor`
  (in `DATA_ROUTES`), Abschnitt "Testing" in der Oberfläche mit einer Ampel je Repo (Wort + Zeichen, Farbe nie
  allein). Der Hub hält keine Historie und startet keinen Lauf.
- Leserregeln aus testing.nvim `docs/OUTPUT-FORMATS.md`: zuerst das Manifest, nur `fleet.json` mit der Größe des Manifests,
  höheres Schema, falsche `kind`/`form`, über 8 MiB und eine Flotte ohne `classes.checked` werden abgelehnt;
  Unbekanntes wird ignoriert, `null` ist unbekannt. Jedes Wort der fremden Datei wird auf ein Wort des Hubs abgebildet,
  der Grund einer Ablehnung ist ein fester Satz ohne Pfad. Die Prüfsumme `sha256` des Manifests wird bewusst nicht geprüft
  (entschieden 2026-11-01: die Größe fängt den halb geschriebenen Export, der Hub führt nichts aus dem Export aus;
  Wiedervorlage, falls er je etwas daraus öffnet oder ausführt).
- Ampel: das Schlechtere aus `local` und den Pipelines, nichts bekannt = "No result", nie grün. Pipelines
  (`pipelines_light`: `ci_local`, `ci_commit`, `ci_proof`, `ci_remote`; entschieden 2026-12-22): das jüngste `time`
  gewinnt, aber nur ein vollständiges Grün (Pipeline grün, volles `clean`, Beweis, CI `success`) löst Älteres ab; vom
  Rest zählt das Schlechteste. `quick`, `green-partial`, `flaky`, `known-red`, `unclassified`, `infra` lösen nie ein Rot ab.
  Ohne Zeit oder noch laufend: nie überholt. Eine rote gehostete CI löst nur ein neuer gehosteter Lauf ab, nie etwas
  Lokales (sie kann auf einem anderen System rot sein). Ein sauberes quick-Urteil allein ist "Check", neben anderem
  zählt es nicht.
- `ci_commit`/`ci_proof` nur mit der Capability `ci_commit` und `local_read`; sonst `Kept::Unknown` ("commit check
  unknown"), `null` ist `Kept::None`. Test gegen `tests/fixtures/testing-export-1/fleet.json` (Kopie des Golden aus
  testing.nvim `TESTS/golden/testing-export-1`, dazu das Original, wenn testing.nvim daneben liegt).
- Fall-Details: `GET /api/hub/monitor/cases?key=<key>` (in `DATA_ROUTES`, Query über `RawQuery`, kein Query-Feature von
  axum) liest `repos/<key>.json` nur, wenn der Key schlicht ist (`plain_key`, nie ein Pfad daraus) und das Manifest genau
  diese Datei mit dieser Größe listet; `kind repo`, `form export`, `repo.key` gleich dem Key. Nur rote Status (fail, error,
  timeout, crash, xpass), höchstens 200, nach Datei und Zeile; Texte ohne Steuerzeichen (Zeilenumbruch und Tab bleiben),
  4 KiB; ohne `local_read` keine Fälle und unbekannte Zahlen. Die Seite zeigt sie nur als Text (`<pre>`), Knopf
  "Red cases" nur an Zeilen mit rotem lokalem Ergebnis.
- Lauf starten (Entscheidung 2026-12-07): `POST /api/hub/monitor/run` `{ "key", "file"? }` (in `MUTATION_ROUTES`).
  `Monitor::run_ask` nimmt `key` nur, wenn die Flotte des Exports ihn jetzt hat, `file` nur als Datei eines roten Falls
  aus `repos/<key>.json` (gleiche Leserregeln wie `cases`), beides zusätzlich in der Form, die `open` verlangt
  (`is_run_key`, `is_run_file` = testing-desktop `is_repo_key`/`is_file_text`). Nur daraus entsteht ein `RunAsk`;
  `Launcher::run_tests` startet damit das erkannte Programm von `testing` (`Native::AppKitHub`, `testing-hub`) mit
  `open --run <key> [--file <file>]`, Single-Flight wie ein Start. testing-desktop baut den gepairten Link selbst und
  fragt; der Hub liest kein Secret und ruft nie `POST /api/testing/run/start`. `runnable` an Zeile und Fall sagt der
  Seite, ob die Form passt; Knöpfe „Run…“/„Run this file…“ nur mit installiertem testing-desktop (`App.canRun`),
  sonst ein Satz. Tests: `tests/it/monitor_run.rs` (fake-app als `testing-hub`), e2e mit `Machine.testing`. Der echte
  Weg bis zum Klick in testing-desktop: Abnahme `testing-desktop/abnahme-open-run-oeffnet-im-echten-browser-die-frage-nach`.

## CI-Beobachter (`ciwatch.rs`)

- Schreibt das Urteil der gehosteten CI in erledigte Tasks mit `ci: pending` (oder `red`), nur über die tasks-CLI
  (`tasks set <id> ci=green|red --by=hub-desktop`), nie in eine Datei. Standardmäßig an, `"ci_watch": false` in
  `config.json` schaltet ihn ab; `"ci_watch_interval_min"` (Standard 5, 1 bis 60; außerhalb: Standard mit Hinweis im
  Log, `ciwatch::schedule_of`) ist der Takt. Beides liest die Schleife alle 30 s (`TICK`) über `Prefs::ci_schedule`
  neu: wirkt ohne Neustart; die Seite setzt beides unter „Options“, „CI watcher“ (`CiOptions.svelte`, `POST /api/hub/ci/settings`
  in `MUTATION_ROUTES`, schreibt über `Prefs::set_ci`, Standardwerte als fehlende Schlüssel). **Nie in einem Testlauf** (`ciwatch::allowed`): ist `HUB_DESKTOP_CONFIG_DIR`,
  `HUB_DESKTOP_NO_LAUNCH` oder `HUB_DESKTOP_NO_LOGIN_SYNC` gesetzt, läuft er nicht, egal was `config.json` sagt, denn
  ein Hub eines Tests hat die Umgebung der Person (`REPOS_DIR`, `TASKS_VAULT`). Ein neuer Test, der das echte Binary
  startet, setzt mindestens eine davon (die Helfer in `tests/it/cli.rs` und `ui/e2e/fixture.ts` tun es). Belegt von
  `tests/it/cli.rs` (Fake-nvim/-git, Vault bleibt unberührt) und `e2e/hub.spec.ts` (die Seite sagt „does not run“).
  Erste Runde 60 s nach dem Start, dann im eingestellten Takt, in `spawn_blocking`.
- Eine Runde: `tasks list --done --ci=pending,red --format=ids` (leer: fertig), dann `tasks call finished` seitenweise
  bis alle IDs gefunden sind (`commits`), je Repo `testing ci remote --json <$REPOS_DIR/repo>`, je Commit
  `git cat-file -e <kopf>^{commit}` und `git merge-base --is-ancestor`. Grün: im Kopf enthalten und `success` (auch
  ein späterer Lauf); rot: nur der eigene Lauf des Commits (Kopf = Commit) `failure`/`rejected`, ein späterer roter
  Push sagt nichts gegen einen älteren Commit; alles andere pending. Bei rotem Kopf fragt eine Runde den eigenen Lauf
  (`--sha=`) je `(repo, sha)` höchstens einmal und höchstens `OWN_ASKS_PER_ROUND` (8) Mal; „kein eigener Lauf“, „läuft“,
  „Freigabe fehlt“ und rot (ein Rerun kann grün werden) merkt sie `OWN_KEEP_ROUNDS` (3) Runden, grün solange der Commit beobachtet wird (`OwnRuns`). `queued`/`waiting_runner` über 30 min ist ein Hinweis, nie rot.
  Repos mit `land`: der Push-Lauf auf `main` hat keine Legs (`already-verified`), die Systeme stehen im Lauf des
  Prüf-Branchs `ci/**`; deshalb zählt allein `overall` von `testing ci remote --json` (das rechnet es), nie der rohe
  Lauf des Kopfs.
- Programme nur per argv aus `Programs::find` (nvim und git auf dem PATH, `$REPOS_DIR/tasks.nvim/scripts/tasks.lua`,
  `$REPOS_DIR/testing.nvim/scripts/testing.lua`, Vault aus `TASKS_VAULT`), über `appkit_core::child::run`
  (`SystemAsk`). Tests: Fake-`Ask` in `tests/it/ciwatch.rs`, nie die echten Programme.
- Anzeige: `GET /api/hub/ci` (`Watcher::view`: `off` mit Grund, `waiting`, `ran` mit Urteilen, Hinweisen, Problem;
  nur Repo-Namen, Task-IDs, feste Wörter). Die Seite zeigt Stand und Hinweise im Abschnitt „Testing“
  (`ui/src/lib/ci.ts`; mit Hinweisen auch ohne Export-Ordner), der Tray die Zeile „CI: n hints“
  (`Watcher::hint_count` = Hinweise + nicht angenommene Urteile + Problem; Klick öffnet die Seite).

## Runner im Tray (`runners.rs`)

- Zeigt im Menü des Icons je selbst gehostetem Runner, ob er läuft, und ob ein Push auf ihn wartet. Quelle ist allein
  `$NVIM_CONFIG_DIR/scripts/runners.ps1` (`status all`, `ensure <repo>`), per argv über `pwsh -NoProfile
  -NonInteractive -File` (`Runners::find`: pwsh vom PATH, das Skript aus `NVIM_CONFIG_DIR`). **Ausnahme vom „nie
  PowerShell“ der Updates**, mit Grund: eine Quelle der Wahrheit für die Runner (dieselbe wie für die Person und
  `:MyPlugins runner`); nie ein anderes Skript, nie ein Pfad aus einer Anfrage.
- Nur auf dem privaten Rechner (`machine::Role::Private`; Workstation und unklar: nichts, FALCON-11) und nie für einen
  Test (`ciwatch::allowed`). Runde im Takt des Beobachters (`ci_watch_interval_min`): `status all`, für jeden
  gestoppten Runner mit Checkout `testing ci remote --json`; `waiting_runner` = ein Push wartet. Start nur auf Klick
  (`runner:<repo>`, geprüft gegen den letzten Blick, `RunnerWatch::start`), ohne Rückfrage nur mit
  `"runners": { "start_when_waiting": true }` in `config.json`.
- Tests: Fake-`Ask` in `tests/it/runners.rs` (Fake-pwsh, Fake-testing), `tests/it/cli.rs` (ein Hub eines Tests sieht keine
  Runner); nie die echten Runner. Handlauf mit echtem Tray und echten Runnern: eigene Abnahme-Task.

## Web-Hub (`hub.html`, M1W)

- Dieselbe Oberfläche als eine HTML-Datei (`ui/index.web.html`, `src/main.web.ts`, `vite build --mode web`, gepackt von
  `ui/web/pack.mjs` mit `CSP_STRICT`). `src/web/hub.ts` (`WebHub`) beantwortet die Aufrufe des Hubs in der Seite: keine
  Erkennung, Web-Einträge sind Links `../<dir>/<datei>`, Programme "Native only", "fehlt" ist eine Markierung des
  Betrachters (IndexedDB `hub-web`). Veröffentlicht wird nach `WKDSteve/hub-web` (`web.yml`, auf einem Tag `v*` oder von
  Hand), Branch `main`; der Workflow schreibt dort alles (`hub.html`, `SHA256SUMS`, README und `.gitattributes` aus
  `ui/web/hub-web/`, `LICENSE`, `THIRD-PARTY-NOTICES.md`). Die Notices kommen aus `ui/web/notices.mjs` (Versionen aus
  dem Lockfile, auch als Kommentar in `hub.html`); nach einem Svelte-Update `node web/notices.mjs` (aus `ui/`), sonst
  ist `pnpm web:test` rot.
- Ordnerwahl: "Choose the folder of the clones" (nur mit `showDirectoryPicker`, sonst kein Knopf) setzt die Marken aller
  Web-Varianten auf einmal: vorhanden ist, wessen `<dir>/<entry>` im gewählten Ordner liegt (`presentIn`, nur Namen, höchstens
  2000 Einträge je Ordner). Der Ordner selbst wird nicht gespeichert, nur die Marken; im Test ein Fake-Picker (`addInitScript`).
- `ui/src/web/catalog.json` ist die Wiedergabe von `catalog.rs` (`webcatalog.rs`); ein Test hält sie gleich. Nach einer
  Änderung am Katalog: `UPDATE_WEB_CATALOG=1 cargo test -p hub-desktop web_catalog`.

## Svelte 5 und Browser-Tests

- Ein `$effect` trackt alles, was der Aufruf in ihm liest: Aufrufe, die selbst Zustand lesen, gehören in
  `untrack(() => ...)`. Unit-Tests sehen keine `$effect`; was ein Effekt tut, gehört in den Browser-Test (Anfragen
  zählen, nicht nur das Ergebnis ansehen).
- Nach `pnpm build` ist das eingebettete Binary alt: `touch crates/hub-desktop/src/ui.rs`, dann bauen, dann testen.
- Neue Abhängigkeiten nur nach Rückfrage; Rust-Library-Code ohne `unwrap()`/`expect()` (Fehler über `Result`).

## Web platform
- Browser Support: Baseline Widely available (`.mwgrc`, `browserslist` in `ui/package.json`). Newer features only behind feature detection with a fallback; polyfills where browsers still in use need them (rather one too many), run only after the check: dynamic `import()`, or bundled in a `file://` page.
- Before writing or changing HTML, CSS or client-side JS, use the `modern-web-guidance` skill (`search` → `retrieve` → verify). Not for Rust, backend, CI or build config.
- For open-ended modernisation: `npx -y modern-web-guidance@latest legacy-scan ui/src --json`, check each finding against `keepWhen`/`dropWhen`.
- Rules: the maintainer's ruleset for the web platform (private, so not named or cited here by id).
- `cd ui && pnpm lint:legacy` is a CI gate: the legacy scan of the pinned scanner (an exact devDependency of `ui`, the
  policy of `ui/pnpm-workspace.yaml` applies) finds nothing beyond `ui/lint/legacy-scan.baseline.json`. A new finding is
  fixed, or goes there with its reason; a new version of the scanner renews the file in the same commit.
  `.claude/settings.json` turns the tool's telemetry off and allows only `npx -y modern-web-guidance@latest *`.
- CSS is checked against the target of `.mwgrc` by Biome's `useBaseline` (`ui/biome.jsonc`, exact devDependency): `cd ui && pnpm lint:css`, a CI gate. A feature outside Baseline widely available goes behind `@supports` with its fallback before it.
- Git: In einer Cloud-Sitzung (`CLAUDE_CODE_REMOTE` gesetzt) nie auf `main` pushen, nur auf den eigenen Branch `claude/…`; gelandet wird lokal per Rebase, der Geräteschlüssel signiert dabei (`GIT-09`). Das „auf main pushen“ (`GIT-01`) gilt nur lokal.
