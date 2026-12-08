// The machine of a test sheet (TESTS/sheets, .testing.lua): the `prepare` step of the apps hub-machine, hub-overlay and
// hub-export. It writes into <root> (the folder of the run, ${temp}) what ui/e2e/fixture.ts writes for an e2e test, in
// the layout the env of those apps names: the fake program of crates/fake-app (built by the app's `build`) for tasks,
// rules and docmap under Local/, a vault, and on request the overlay of the catalog and a testing export with the
// config.json that names it (and then testing-desktop, so that the monitor offers a run). It starts nothing and ends; no dependency beyond node.
//
// usage: node tools/sheet-machine.mjs <root> [--overlay <json>] [--testing-export]

import { copyFileSync, existsSync, mkdirSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";

const args = process.argv.slice(2);
const root = args[0];
if (!root || root.startsWith("--")) {
  console.error("usage: node tools/sheet-machine.mjs <root> [--overlay <json>] [--testing-export]");
  process.exit(2);
}
const overlayAt = args.indexOf("--overlay");
const overlay = overlayAt > 0 ? args[overlayAt + 1] : undefined;
if (overlayAt > 0 && overlay === undefined) {
  console.error("sheet-machine: --overlay needs the text of the file");
  process.exit(2);
}
const exe = process.platform === "win32" ? ".exe" : "";
const fake = resolve("target", "debug", `fake-app${exe}`);
if (!existsSync(fake)) {
  console.error(`sheet-machine: ${fake} is missing: build it first (cargo build -p fake-app)`);
  process.exit(1);
}
const at = (below) => join(resolve(root), ...below.split("/"));

// as PROGRAMS of ui/e2e/fixture.ts: where the hub looks for each program, below LOCALAPPDATA of the run
for (const below of [
  "Local/tasks-desktop/bin/tasks-hub",
  "Local/rules-desktop/bin/rules-hub",
  "Local/docmap-desktop/docmap-desktop",
]) {
  const file = at(below + exe);
  mkdirSync(dirname(file), { recursive: true });
  copyFileSync(fake, file);
}
for (const dir of ["Repos", "vault", "cfg-hub"]) mkdirSync(at(dir), { recursive: true });

if (overlay !== undefined) writeFileSync(at("cfg-hub/catalog-overlay.json"), overlay);

if (args.includes("--testing-export")) {
  // testing-desktop as well (Machine.testing of ui/e2e/machine.ts): the monitor then offers a run, which starts this
  // fake program with `open --run` (it logs its argument list in fake-app.log next to it and ends)
  const testing = at(`Local/testing-desktop/bin/testing-hub${exe}`);
  mkdirSync(dirname(testing), { recursive: true });
  copyFileSync(fake, testing);
  // the fleet of ui/e2e/fixture.ts: one repository of each light, alpha red with two red cases
  const dir = at("Export");
  mkdirSync(join(dir, "repos"), { recursive: true });
  const row = (name, extra) => ({ key: `${name}-0123456789ab`, name, ...extra });
  const fleet = JSON.stringify({
    schema: "testing-export/1",
    kind: "fleet",
    form: "export",
    generated_at: "2026-11-01T10:00:00Z",
    classes: { checked: true, problem: null },
    repos: [
      row("beta.nvim", { local: { verdict: "green", stale: 0 }, ci_remote: { state: "success" } }),
      row("alpha.nvim", { local: { verdict: "red", stale: 0 }, counts: { fail: 3, flaky: 0 } }),
      row("gamma.nvim", { local: { verdict: "green", stale: 2 } }),
      row("delta.nvim", { local: null }),
    ],
  });
  const red = (file, line, status, message) => ({
    id: `${file}::${line}`,
    file,
    line,
    status,
    name: `case at ${line}`,
    describe: ["reader"],
    duration_ms: 1,
    flaky: false,
    message,
    expected: status === "fail" ? "one\ntwo" : null,
    actual: status === "fail" ? "one\nthree" : null,
    fails: [],
    fails_total: null,
  });
  const alpha = JSON.stringify({
    schema: "testing-export/1",
    kind: "repo",
    form: "export",
    local_read: true,
    repo: { key: "alpha.nvim-0123456789ab", name: "alpha.nvim" },
    cases_red: 3,
    cases_omitted: 1,
    cases: [
      red("TESTS/z_spec.lua", 4, "timeout", "the case ran longer than 5000 ms"),
      red("TESTS/a_spec.lua", 20, "fail", "expected two"),
    ],
  });
  writeFileSync(join(dir, "fleet.json"), fleet);
  writeFileSync(join(dir, "repos", "alpha.nvim-0123456789ab.json"), alpha);
  const files = [
    { path: "fleet.json", sha256: "0".repeat(64), bytes: Buffer.byteLength(fleet) },
    { path: "repos/alpha.nvim-0123456789ab.json", sha256: "0".repeat(64), bytes: Buffer.byteLength(alpha) },
  ];
  writeFileSync(
    join(dir, "testing-export.json"),
    JSON.stringify({ schema: "testing-export/1", kind: "manifest", form: "export", files }),
  );
  writeFileSync(at("cfg-hub/config.json"), JSON.stringify({ testing_export: dir }));
}
