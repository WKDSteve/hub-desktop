-- Update one app or all of them for real: the program from its release (gh, checked against SHA256SUMS and its
-- attestation, installed) and the web variant by git pull. A sheet never installs a release (.testing.lua keeps every
-- hub on NVIM_MACHINE_ROLE=workstation); ui/e2e/update.spec.ts checks the flow with clones of the test. A person does
-- it on the private machine; the sheet asks.
return {
  id = "hub-desktop.handtest-update",
  feature = "hub-desktop.update",
  title = "hub-desktop: Update in a tile's menu and Update all bring the program and the web variant up to date",
  task = "hub-desktop/abnahme-runde-hub-desktop-in-der-echten-app-im-browser-und",
  engine = "manual",
  steps = {
    { ask = "Update in the menu of an app with a newer rolling build: downloaded, attested, installed, restarted?" },
    { ask = "Update output in the menu shows the lines of that update?" },
    { ask = "Update all pulls a web clone that is behind, and leaves a clone with local changes alone, saying why?" },
    { ask = "An app whose setup is an installer (NSIS, Inno) shows its window and the page says it waits for it?" },
  },
}
