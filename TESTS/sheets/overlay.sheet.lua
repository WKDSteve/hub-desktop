-- The overlay of the catalog on a machine of the run (.testing.lua, app "hub-overlay": tasks, rules and docmap
-- installed, catalog-overlay.json hides docmap and streamtap and orders rules before tasks): the hidden apps are
-- nowhere on the page, installed or not, and the order is the overlay's. A file that cannot be used is checked in
-- crates/hub-desktop/src/overlay.rs and ui/e2e/hub.spec.ts.
--   testing sheets step overlay --headed
return {
  id = "hub-desktop.overlay",
  feature = "hub-desktop.overlay",
  title = "hub-desktop: catalog-overlay.json hides tiles and orders them",
  task = "testing.nvim/feature-blaetter-fuer-die-luecken-der-app-kataloge-pult-stre",
  engine = "browser",
  app = "hub-overlay",
  sizes = { { cols = 1000, rows = 700 } },
  steps = {
    { open = "${link}", note = "the pairing link the hub printed" },
    {
      wait = "document.querySelector('[data-tile=\"tasks\"]') !== null",
      timeout = 10000,
      note = "paired: the tiles are there",
    },
    {
      expect = "document.querySelector('[data-tile=\"docmap\"]') === null",
      note = "docmap is installed, but hidden",
    },
    {
      expect = "document.querySelector('[data-tile=\"streamtap\"]') === null",
      note = "streamtap is not installed, and hidden there too",
    },
    {
      expect = "[...document.querySelectorAll('[data-tile]')].slice(0, 2).map((e) => e.dataset.tile).join()"
        .. " === 'rules,tasks'",
      note = "rules comes before tasks, as the overlay orders",
    },
    { shot = "overlay" },
  },
}
