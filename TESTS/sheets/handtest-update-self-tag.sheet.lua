-- A hub of a tag release updates itself for real to the next tag release (decided 2026-12-08, "tag -> next tag"):
-- "Check for updates" asks the list of the tag releases, About names the newest one above the running version, and
-- "Update the hub" downloads exactly that tag (gh, SHA256SUMS, attested by release.yml), never the rolling build.
-- A sheet never installs a release (.testing.lua keeps every hub on NVIM_MACHINE_ROLE=workstation);
-- tests/it/update_route.rs checks the steps with a fake runner, ui/e2e/update.spec.ts the offer with the demo machine's
-- fake of the releases (TAG_HUB). Possible only after a tag release that carries the mark (v0.2.0 or later: v0.1.0
-- looks like a local build), installed with its install.ps1, and a second, higher tag release published after it.
return {
  id = "hub-desktop.handtest-update-self-tag",
  feature = "hub-desktop.update-self",
  title = "hub-desktop: a hub of a tag release is offered the next tag release and updates itself to it",
  task = "hub-desktop/abnahme-der-hub-aktualisiert-sich-selbst-aus-seinem-release",
  engine = "manual",
  steps = {
    { ask = "hub-desktop --version names only the version (no build), from a tag release v0.2.0 or later?" },
    { ask = "Check for updates, then Options -> About: a newer release of the hub, vX.Y.Z, linked to its tag?" },
    { ask = "A pre-release or a lower tag is never named, and the rolling build is never offered?" },
    { ask = "Update the hub: the output names gh release download vX.Y.Z and release.yml, then Handed over?" },
    { ask = "The new hub runs: hub-desktop --version names vX.Y.Z, and Check for updates names nothing newer?" },
  },
}
