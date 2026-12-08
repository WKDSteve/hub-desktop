-- .testing.lua -- what the test sheets of this repository run against (testing.nvim, docs/SHEETS.md there). The sheets
-- in TESTS/sheets only name an app; how it starts is here, under testing.nvim's trust gate. hub-desktop has no Lua
-- spec.
--
-- `ci`: the pipeline of `testing ci` / `testing ci commit` (testing.nvim docs/CI.md, "Native apps") as process steps,
-- so a commit is checked in a worktree of its own and never in the checkout other sessions work in. hub-desktop has no
-- Lua spec, so `--quick` has no spec selection to make: `quick` is the cheap part that reaches every diff (format, the
-- repository's own checks, svelte-check, vitest and the Node tests of the web page), `full` adds the page build (the
-- hub embeds ui/dist), clippy and the Rust tests, as the jobs hygiene, ui, web and rust of the CI. `browser` is the
-- e2e tests of the hub and of the web page (Playwright, the Chrome of the machine): not in `full`; run it by name
-- (`--profile=browser`). A worktree has no `target/` and no `node_modules`: start the run with CARGO_TARGET_DIR set to
-- the target of the main checkout (cargo locks it), pnpm links from its store. cargo and node live on Windows, not in
-- WSL2: start a quick run with `--no-wsl`. ui/e2e/fixture.ts starts target/debug/hub-desktop and fake-app of the tree:
-- `stage` copies them there from CARGO_TARGET_DIR (two programs, not a second build of the workspace).

-- On Windows pnpm is a shell script libuv cannot spawn, so the step starts the pnpm.cmd shim; elsewhere it is `pnpm`.
local windows = package.config:sub(1, 1) == "\\"
local pnpm = windows and "pnpm.cmd" or "pnpm"
local exe = windows and ".exe" or ""

-- the programs named after the code, from CARGO_TARGET_DIR/debug to target/debug of the tree; without the variable
-- cargo built into target/ already
local stage = table.concat({
  "import os, pathlib, shutil, sys",
  "built = os.environ.get('CARGO_TARGET_DIR')",
  "for name in sys.argv[1:] if built else []:",
  "    src, dst = pathlib.Path(built, 'debug', name), pathlib.Path('target', 'debug', name)",
  "    if src.resolve() != dst.resolve():",
  "        dst.parent.mkdir(parents=True, exist_ok=True)",
  "        shutil.copy2(src, dst)",
  "        print(f'{src} -> {dst}')",
}, "\n")

---The real binary against a machine of the run, as ui/e2e/fixture.ts makes it (the apps hub, hub-machine, hub-overlay,
---hub-export): every folder it looks at is in the run's folder, so it finds no app, no vault and no settings of the
---person but what `prepare` writes there, and NVIM_MACHINE_ROLE=workstation keeps it from installing releases. Both
---ports are 0, a free one for each run: with fixed ports the hub of the sheet before may still answer on them while
---the next one starts, which then ends ("already running"). The sheets open the link the hub prints, which names its
---port. HUB_DESKTOP_NO_LAUNCH prints the pairing link instead of opening a browser. The binary embeds ui/dist, so the
---build makes the interface first (a build without it embeds a placeholder).
---@param prepare string[]|nil what `prepare` writes into the run's folder (tools/sheet-machine.mjs)
---@return table
local function hub(prepare)
  local build = {
    { "pnpm", "--dir", "ui", "build" },
    { "cargo", "build", "-p", "hub-desktop", "--locked" },
  }
  if prepare then
    -- the fake program of crates/fake-app that sheet-machine.mjs puts where the hub looks for each app
    build[2] = { "cargo", "build", "-p", "hub-desktop", "-p", "fake-app", "--locked" }
  end
  return {
    build = build,
    prepare = prepare,
    run = { "target/debug/hub-desktop" .. exe },
    env = {
      HUB_DESKTOP_CONFIG_DIR = "${temp}/cfg-hub",
      HUB_DESKTOP_PORT = "0",
      HUB_DESKTOP_WEB_PORT = "0",
      HUB_DESKTOP_NO_LAUNCH = "1",
      HUB_DESKTOP_BROWSER_LOG = "${temp}/browser.log",
      TASKS_DESKTOP_CONFIG_DIR = "${temp}/cfg-tasks",
      RULES_DESKTOP_CONFIG_DIR = "${temp}/cfg-rules",
      TESTING_DESKTOP_CONFIG_DIR = "${temp}/cfg-testing",
      TASKS_VAULT = "${temp}/vault",
      LOCALAPPDATA = "${temp}/Local",
      APPDATA = "${temp}/Roaming",
      PROGRAMFILES = "${temp}/Program Files",
      USERPROFILE = "${temp}/Home",
      HOME = "${temp}/Home",
      REPOS_DIR = "${temp}/Repos",
      NVIM_MACHINE_ROLE = "workstation",
    },
    ready = { stdout = "^http://127%.0%.0%.1:%d+/#pair=%x+$", as = "link" },
  }
end

---tools/sheet-machine.mjs on the run's folder, with these options.
---@param ... string
---@return string[]
local function machine(...)
  return { "node", "tools/sheet-machine.mjs", "${temp}", ... }
end

return {
  ci = {
    default = "full",
    profiles = {
      quick = {
        "fmt",
        "tools-test",
        "control-chars",
        "process-starts",
        "color-literals",
        "ui-install",
        "ui-check",
        "ui-test",
        "web-test",
      },
      full = { "quick", "ui-build", "clippy", "rust-test" },
      browser = { "ui-install", "ui-build", "build", "stage", "e2e", "web-build", "web-e2e", "sheets" },
    },
    steps = {
      fmt = { run = { "cargo", "fmt", "--all", "--check" } },
      ["tools-test"] = {
        run = { "python", "-m", "unittest", "discover", "-s", "tools", "-p", "test_*.py" },
        timeout = "5m",
      },
      ["control-chars"] = { run = { "python", "tools/check-control-chars.py" }, timeout = "2m" },
      ["process-starts"] = { run = { "python", "tools/check-process-starts.py" }, timeout = "2m" },
      ["color-literals"] = {
        run = { "python", "tools/check-color-literals.py", "--tokens", "ui/src/palette.css" },
        timeout = "2m",
      },
      ["ui-install"] = {
        run = { pnpm, "--dir", "ui", "install", "--frozen-lockfile", "--prefer-offline" },
        timeout = "10m",
      },
      ["ui-check"] = { run = { pnpm, "--dir", "ui", "check" }, timeout = "10m" },
      ["ui-test"] = { run = { pnpm, "--dir", "ui", "test" }, timeout = "15m" },
      ["web-test"] = { run = { pnpm, "--dir", "ui", "web:test" }, timeout = "10m" },
      ["ui-build"] = { run = { pnpm, "--dir", "ui", "build" }, timeout = "10m" },
      clippy = {
        run = { "cargo", "clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings" },
        timeout = "40m",
      },
      ["rust-test"] = { run = { "cargo", "test", "--workspace", "--locked" }, timeout = "40m" },
      build = { run = { "cargo", "build", "--workspace", "--locked" }, timeout = "30m" },
      stage = { run = { "python", "-c", stage, "hub-desktop" .. exe, "fake-app" .. exe }, timeout = "2m" },
      e2e = { run = { pnpm, "--dir", "ui", "e2e" }, timeout = "30m" },
      ["web-build"] = { run = { pnpm, "--dir", "ui", "web:build" }, timeout = "10m" },
      ["web-e2e"] = { run = { pnpm, "--dir", "ui", "web:e2e" }, timeout = "30m" },
      -- the test sheets of the browser engine, as the job browser runs them: link-start-error (a desktop sheet, a
      -- window started as a link starts it) stays out
      sheets = { preset = "sheets", args = { "--all", "--engine", "browser", "--strict" } },
    },
  },
  sheets = {
    -- the Chrome of the machine, as the e2e tests; playwright-core comes at the version of ui/pnpm-lock.yaml
    browser = { playwright_dir = "ui", channel = "chrome" },
    apps = {
      -- An empty machine: no app is installed (see `hub` above).
      ["hub"] = hub(),
      -- tasks, rules and docmap installed as the fake program of crates/fake-app (tiles).
      ["hub-machine"] = hub(machine()),
      -- The same with a catalog-overlay.json that hides docmap and streamtap and puts rules first (overlay).
      ["hub-overlay"] = hub(
        machine("--overlay", '{"schema":"hub-catalog/1","hidden":["docmap","streamtap"],"order":["rules","tasks"]}')
      ),
      -- The same with a testing export of four repositories that config.json names (testing-monitor).
      ["hub-export"] = hub(machine("--testing-export")),
      -- The demo machine of ui/e2e/demo.ts (the machine of the e2e tests, ui/e2e/machine.ts, in the run's folder):
      -- tasks installed, its hub running with a build, and a fake of GitHub's releases that names a newer one, which
      -- the debug build of the hub is told by HUB_DESKTOP_RELEASES_ORIGIN (a release build ignores it). "Check for
      -- updates" then shows the filled button "Update" on the tile of Tasks (button-looks). The script makes every
      -- folder in ${temp}, picks free ports, keeps the workstation's role (nothing is installed) and starts the hub
      -- with an environment of its own; it prints the pairing link and ends the hub when the sheet closes its stdin.
      ["hub-demo"] = {
        build = {
          { "pnpm", "--dir", "ui", "build" },
          { "cargo", "build", "-p", "hub-desktop", "-p", "fake-app", "--locked" },
        },
        run = { "node", "ui/e2e/demo.ts", "${temp}" },
        ready = { stdout = "^http://127%.0%.0%.1:%d+/#pair=%x+$", as = "link" },
      },
      -- hub.html of the web variant from disk, next to the page of a neighbour (tools/sheet-web-hub.mjs): no hub, no
      -- server (web-hub).
      ["web-hub"] = {
        build = { "pnpm", "--dir", "ui", "web:build" },
        run = { "node", "tools/sheet-web-hub.mjs", "${temp}" },
        ready = { stdout = "^file:", as = "link" },
      },
      -- The release build (a window program) started the way a link starts it (testing.nvim `start = "link"`: no
      -- standard handles, no console of a parent), against a config.json it cannot use in a folder of the run. The hub
      -- in the background ends at once on the config; the start sees that within about 2 s (appkit v0.62.0) and the
      -- program says so in a message box that names the cause from hub.log: its only window, titled hub-desktop.
      -- Nothing is started that outlives the sheet, and the person's settings and hub stay untouched (own folder, own
      -- ports, no browser).
      ["link-start-error"] = {
        build = { "cargo", "build", "--release", "-p", "hub-desktop", "--locked" },
        prepare = { "python", "tools/sheet-write-file.py", "${temp}/cfg-hub/config.json", '{ "port": ' },
        run = { "target/release/hub-desktop.exe" },
        start = "link",
        window = "hub-desktop",
        window_ms = 15000,
        env = {
          HUB_DESKTOP_CONFIG_DIR = "${temp}/cfg-hub",
          HUB_DESKTOP_PORT = "47393",
          HUB_DESKTOP_WEB_PORT = "47394",
          HUB_DESKTOP_NO_LAUNCH = "1",
          HUB_DESKTOP_BROWSER_LOG = "${temp}/browser.log",
          NVIM_MACHINE_ROLE = "workstation",
        },
      },
    },
  },
}
