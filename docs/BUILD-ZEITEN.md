# Build- und Testzeiten von hub-desktop: Analyse (2026-12-12)

Gemessen auf dem privaten Rechner (8 Kerne, 15,8 GB RAM, davon während der Messung nur ~2,4 GB frei), rustc 1.98.1,
in eigenen Target-Ordnern unter `target/` (danach gelöscht). CI-Zahlen aus den grünen Läufen 48228487272,
48215519269 und 48180009504 von `ci.yml`. Lokale Zahlen schwanken unter Last um ±30 %; die Größenordnungen sind
belastbar, einzelne Sekunden nicht.

## Kurzfassung

Die externen Pakete sind **nicht** das Problem: 152 Crates, `axum`/`tokio` schon ohne Default-Features, ein sauberer
Debug-Build dauert ~1,5 min und wird in der CI vom rust-cache gehalten. Die Zeit geht an drei Stellen verloren, alle
im eigenen Repo:

| Wo | Heute | Mit Maßnahme | Maßnahme |
|---|---|---|---|
| Test-Build nach Änderung in der Lib (lokal, warm) | 55–90 s | **16 s** | 19 Integrationstest-Dateien zu einem Binary |
| Testlauf `cargo test --workspace` | ~115 s | **~60 s**, mit Fix unten ~10 s | dito + `program_icon` |
| `program_icon.rs` allein | 48–55 s | 12 s (gemessen), ~1 s (geschätzt) | Suche in der `.exe` |
| CI-Schritt „release build is a window program“ | 87–117 s (lokal warm 247 s) | lokal warm **60 s** | eigenes Profil ohne LTO |

Der Rust-Job der CI (heute 5,5–7,5 min) sollte damit auf etwa 3 min fallen; dann ist der Browser-Job (5,5–6,5 min)
der längste und bestimmt die Wartezeit.

## 1. 19 Test-Binaries statt einem (größter Hebel)

Jede Datei in `crates/hub-desktop/tests/*.rs` ist ein eigenes Crate und ein eigenes `.exe`, das gegen die ganze Lib
samt tokio/axum/winit linkt. Unter Windows ist das Linken (link.exe + PDB) der teure Teil. Eine Änderung in `src/`
linkt alle 19 neu; `cargo clippy --all-targets` prüft 19 Crates; `cargo test` startet die Binaries **nacheinander**.

Experiment (Worktree, alle Dateien als Module unter `tests/it/main.rs`, `mod common;` → `use crate::common;`,
`include_bytes!`-Pfade eine Ebene tiefer): kompiliert ohne Codeänderung sonst, **alle 224 Tests grün in einem
Binary** (kein Konflikt über globalen Zustand).

| warm, nach `touch src/server.rs` | 19 Binaries | 1 Binary |
|---|---|---|
| `cargo test --no-run` | 55 s | 16 s |
| `cargo clippy --all-targets` | 10 s | 6 s |
| Testlauf | ~115 s (Summe sequentiell) | 60 s (davon 55 s `program_icon`) |

Auswirkungen auf andere Stellen:

- testing.nvim (`.testing.lua`, Ziel `rust-test`) ruft `cargo test --workspace` im Ganzen auf: unberührt.
- CI `cargo test --release ... --test window_program --test releases_origin`: diese zwei sollten **eigene kleine
  Binaries bleiben** (sie laufen auch im Release-Profil, ein Release-Build des großen Binaries wäre teurer). Also:
  `tests/it/` für alles andere, die zwei bleiben in `tests/`.
- `CLAUDE.md` und Kommentare nennen Testdateien als `tests/<name>.rs`; die Verweise gehen dann auf `tests/it/<name>.rs`.
- Einen einzelnen Teil laufen lassen geht weiter: `cargo test --test it launch::`.

## 2. `program_icon.rs`: naive Suche in einer 11-MB-Debug-`.exe`

`holds()` sucht per `whole.windows(part.len()).any(|w| w == part)` rund 90 Mal (jedes Bild jedes der 11 Icons, jede
Gruppe) durch das unoptimierte Debug-Binary: 48–55 s, die Hälfte der ganzen Testlaufzeit, lokal und in der CI.

- Sprung von Kandidat zu Kandidat über das erste Byte (`iter().position`): **12 s** (gemessen).
- Ein Durchgang über die `.exe` für alle Nadeln (Index nach den ersten Bytes) oder `memchr::memmem` (wäre eine neue
  Dev-Abhängigkeit, also Rückfrage): geschätzt ~1 s, nicht gemessen.

## 3. Release-Test mit fat LTO

`[profile.release]` hat `lto = "fat"`, `codegen-units = 1` (richtig für das ausgelieferte Programm). Der CI-Schritt
`cargo test --release` für **zwei** Tests baut damit jedes Mal das ganze Binary mit fat LTO. Was die Tests beweisen
(`windows_subsystem` hängt an `cfg_attr(not(debug_assertions))`, `main.rs:11`; der Release-Build ignoriert
`HUB_DESKTOP_RELEASES_ORIGIN` über `cfg!(debug_assertions)`), hängt an `debug_assertions`, nicht an LTO.

| | sauber | warm (nach Änderung in der Lib) |
|---|---|---|
| fat LTO, cgu 1 | 286 s | 247 s |
| ohne LTO, cgu 16 | 206 s | **60 s** |

Vorschlag: `[profile.release-test]` mit `inherits = "release"`, `lto = false`, `codegen-units = 16`,
`incremental = true`, und `cargo test --profile release-test ...`. Das ausgelieferte Binary mit fat LTO bauen
Rolling-Build und Release ohnehin; dort bleibt alles wie es ist.

## 4. Kleinere Punkte

- **`check-hub-rebuild.py`** (CI 39–48 s): mehrere `cargo build -p hub-desktop` hintereinander, um das Verhalten von
  `build.rs` zu prüfen. Nur nötig, wenn sich `build.rs` oder die Logik in `ui.rs` ändert; Kandidat für einen eigenen
  Pfad im `ci-plan.txt` (dann `reuse`), statt bei jeder Änderung unter `crates/`.
- **Sleeps in Tests**: `launch.rs` (27 Tests, 14 s) wartet mit festen `sleep(300..1000 ms)`, `update_route.rs` (8 s),
  `family_cli.rs` (5–8 s), `cli.rs` (5–6 s). Im zusammengelegten Binary laufen sie parallel und verstecken sich hinter
  dem längsten Test; feste Sleeps durch Warten auf ein Ereignis (Datei da, Port offen) zu ersetzen bringt danach noch
  ein paar Sekunden, ist aber nicht vordringlich.
- **Browser-Job** (CI ~6 min): `pnpm e2e` (~100 s) und die Testblätter (~100–140 s) laufen nacheinander, Playwright mit
  `workers: 1`. Wenn der Rust-Job kürzer ist, ist das der kritische Pfad. Optionen: die Blätter in einen eigenen Job
  (kostet einen zweiten Debug-Build ~40 s aus dem Cache, spart ~2 min Wartezeit), oder `workers: 2`, wenn jeder Test
  seinen eigenen Hub mit Port `0` hat (zu prüfen: geteilte Chrome-Instanz, axe).
- **Abhängigkeiten**: doppelt sind nur `syn` 2/3 (`thiserror-impl`/`tokio-macros` gegen den Rest) und `windows-sys`
  0.52/0.61 – klein, verschwindet mit Updates der Upstreams; kein Handlungsbedarf.
- **Linker `rust-lld`** (liegt der Toolchain bei): Messung zu verrauscht (88 s vs. 86 s im zweiten Paar). Nach
  Maßnahme 1 gibt es nur noch wenige Binaries zu linken; erneut auf einem ruhigen Rechner messen, bevor es eine Regel
  wird.

## 5. Beobachtungen zur Umgebung (wichtig für die Regeln)

- **Kein `CARGO_TARGET_DIR` unter `%LOCALAPPDATA%` aus einer Claude-Sitzung**: Der erste Versuch im Scratchpad
  (`AppData\Local\Temp\claude\...`) brach mit rustc-Stack-Overflows, `E0786 invalid metadata` und LNK1102/1140/1201/1318
  (PDB-Fehler) ab; derselbe Build unter `B:\repos\hub-desktop\target\measure` lief sauber. Vermutlich die Umleitung der
  Claude-App unter `%LOCALAPPDATA%` (siehe globale CLAUDE.md).
- `E0786 invalid metadata` trat einmal auch unter `target/` auf, bei hoher Last und wenig freiem RAM; ein erneuter
  Lauf ging durch. Viele parallele Links mit wenig Speicher sind auf diesem Rechner fragil – ein weiterer Grund für
  wenige Test-Binaries.

## Umgesetzt (2026-12-12), lokal nachgemessen

1. `program_icon`: alle Bilder und Gruppen in einem Durchgang (Index nach den ersten 8 Bytes, Vorfilter über das
   erste Byte), ohne neue Abhängigkeit: **55 s → 2,6 s**. Gegenprobe: mit verschobenen Gruppen-IDs wird er rot.
2. Integrationstests in `crates/hub-desktop/tests/it/` (ein Programm `it`, `tests/common/` per `#[path]`),
   `window_program.rs` und `releases_origin.rs` bleiben eigene Programme. `cargo test --workspace`: das Programm `it`
   läuft 222 Tests in **31,8 s**, der ganze Lauf samt Bauen 48 s (vorher ~115 s Laufzeit allein).
3. `[profile.release-test]` (`release` ohne LTO, cgu 16, inkrementell), CI-Schritt auf `--profile release-test`;
   `tests/common` kennt den Ordner `target/release-test`. Nach einer Änderung in der Lib: **6 s** (fat LTO: 247 s).

Offen und als Nächstes zu messen: die CI-Zeiten nach dem Push; dann Browser-Job, `check-hub-rebuild.py` (39 s) und
die festen Sleeps in `launch.rs` (jetzt der längste Teil des Testlaufs).
