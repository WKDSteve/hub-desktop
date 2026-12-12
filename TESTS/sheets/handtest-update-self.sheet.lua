-- The hub updates itself for real: "Update the hub" under Options -> About downloads the rolling build of
-- hub-desktop (gh, checked against SHA256SUMS and its attestation), asks it --version and hands its install to a
-- process apart from the hub, which stops this hub and starts the new one. A sheet never installs a release
-- (.testing.lua keeps every hub on NVIM_MACHINE_ROLE=workstation); tests/it/update_route.rs checks the steps with a fake
-- runner and ui/e2e/hub.spec.ts the button with a played hub. A person does it on the private machine, outside the
-- Claude app, with an installed hub that is older than the rolling build; the sheet asks.
return {
  id = "hub-desktop.handtest-update-self",
  feature = "hub-desktop.update-self",
  title = "hub-desktop: Update the hub replaces the running hub with its rolling build, and the page pairs again",
  task = "hub-desktop/abnahme-der-hub-aktualisiert-sich-selbst-aus-seinem-release",
  engine = "manual",
  steps = {
    { ask = "Check for updates, then Options -> About: the newer build, the pairing note and Update the hub?" },
    { ask = "Update the hub: downloaded, attested, then Handed over and the message to pair again?" },
    { ask = "The tray icon goes and comes back; Open hub in its menu shows About with the new build?" },
    { ask = "No console window opened, and Update the hub stays off until the page is paired again?" },
    { ask = "Installed program held open by another process: the old hub comes back, or a message box says why?" },
  },
}
