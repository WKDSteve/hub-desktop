// The web hub for the test sheets (TESTS/sheets, .testing.lua, app web-hub): the built ui/dist-web/hub.html next to a
// neighbour, the way the clones lie on a machine (<dir>/hub-web/hub.html and <dir>/tasks-web/tasks.html), as
// ui/e2e-web/fixture.ts lays them out. Prints the file: link of hub.html and stays until its stdin closes, as an app of
// a sheet does; the sheet's run removes <dir>. No dependency beyond node.
//
// usage: node tools/sheet-web-hub.mjs <dir>

import { copyFileSync, existsSync, mkdirSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [dir] = process.argv.slice(2);
if (!dir) {
  console.error("usage: node tools/sheet-web-hub.mjs <dir>");
  process.exit(2);
}
const built = resolve("ui", "dist-web", "hub.html");
if (!existsSync(built)) {
  console.error(`sheet-web-hub: ${built} is not there: run "pnpm --dir ui web:build" first`);
  process.exit(1);
}
const root = resolve(dir);
mkdirSync(join(root, "hub-web"), { recursive: true });
mkdirSync(join(root, "tasks-web"), { recursive: true });
copyFileSync(built, join(root, "hub-web", "hub.html"));
writeFileSync(join(root, "tasks-web", "tasks.html"), "<!doctype html><title>Tasks page</title><h1>Tasks page</h1>");
console.log(pathToFileURL(join(root, "hub-web", "hub.html")).href);
process.stdin.resume();
