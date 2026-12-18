// A machine of the test sheets (.testing.lua, the apps hub, hub-demo, hub-machine, hub-overlay and hub-export): a machine of
// e2e/machine.ts (SHEET_MACHINES) in the folder of the run, with its hub started. The default is the demo machine: a
// running hub of tasks that names its build and a fake of GitHub's releases that names a newer one, so "Check for
// updates" on the page finds an update for Tasks and the tile shows its filled button "Update". Every machine is the
// workstation's (nothing is ever installed) and every folder and port is the run's.
//
// It prints the pairing link of the hub on stdout and runs until its stdin closes (the end of a sheet) or it is
// stopped; then it stops the hub and its fakes. No dependency beyond node (which strips the types of this file).
//
// usage: node ui/e2e/demo.ts <root> [--machine=demo|empty|installed|overlay|export]
//        (target/debug/hub-desktop and fake-app built)

import { SHEET_MACHINES, startHub } from './machine.ts';

const USAGE = `usage: node ui/e2e/demo.ts <root> [--machine=${Object.keys(SHEET_MACHINES).join('|')}]`;
const [root, ...rest] = process.argv.slice(2);
if (!root || root.startsWith('--')) {
  console.error(USAGE);
  process.exit(2);
}
let name = 'demo';
for (const arg of rest) {
  const given = /^--machine=(.+)$/.exec(arg)?.[1];
  if (given === undefined) {
    console.error(`demo: unknown argument ${arg}\n${USAGE}`);
    process.exit(2);
  }
  name = given;
}
if (!Object.hasOwn(SHEET_MACHINES, name)) {
  console.error(`demo: no machine ${name}\n${USAGE}`);
  process.exit(2);
}
const machine = SHEET_MACHINES[name as keyof typeof SHEET_MACHINES];

const { hub, stop } = await startHub(machine, { root });
let ending = false;
const end = (): void => {
  if (ending) return;
  ending = true;
  void stop().then(() => process.exit(0));
};
process.stdin.on('end', end);
process.stdin.on('close', end);
process.stdin.resume();
process.on('SIGINT', end);
process.on('SIGTERM', end);
console.log(hub.link());
