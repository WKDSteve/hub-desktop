// The demo machine of the test sheets (.testing.lua, the app hub-demo): the machine of e2e/machine.ts in the folder
// of the run, with a running hub of tasks that names its build and a fake of GitHub's releases that names a newer one.
// "Check for updates" on the page then finds an update for Tasks, so the tile shows its filled button "Update". The
// machine is the workstation's (nothing is ever installed) and every folder and port is the run's.
//
// It prints the pairing link of the hub on stdout and runs until its stdin closes (the end of a sheet) or it is
// stopped; then it stops the hub and its fakes. No dependency beyond node (which strips the types of this file).
//
// usage: node ui/e2e/demo.ts <root>    (target/debug/hub-desktop and fake-app built)

import { DEMO, startHub } from './machine.ts';

const root = process.argv[2];
if (!root || root.startsWith('--')) {
  console.error('usage: node ui/e2e/demo.ts <root>');
  process.exit(2);
}

const { hub, stop } = await startHub(DEMO, { root });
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
