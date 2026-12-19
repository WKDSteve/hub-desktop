-- Tiles of the installed apps on a machine of the run (.testing.lua, app "hub-machine": tasks, rules and docmap are
-- the fake program of crates/fake-app, which only logs its start): each one is a tile under Installed, and one click
-- starts the app and the tile says so. ui/e2e/hub.spec.ts checks the same through the code, with the started argv; this
-- sheet stays with the repository and leaves the shots.
--   testing sheets step tiles --headed
return {
  id = "hub-desktop.tiles",
  feature = "hub-desktop.tiles",
  title = "hub-desktop: every installed app is a tile, and one click starts it",
  task = "testing.nvim/feature-blaetter-fuer-die-luecken-der-app-kataloge-pult-stre",
  engine = "browser",
  app = "hub-machine",
  -- one size: the pairing link of the app is good for one pairing, and the app runs once for all sizes
  sizes = { { cols = 1000, rows = 700 } },
  steps = {
    { scheme = "light" },
    { open = "${link}", note = "the pairing link the hub printed" },
    {
      wait = "document.querySelector('[data-tile=\"tasks\"]') !== null",
      timeout = 10000,
      note = "paired: the tiles are there",
    },
    {
      expect = "(localStorage.setItem('hub-desktop.lang', 'en'), window.__beforeReload = true, setTimeout(() => location.reload(), 0), true)",
      note = "the page in English, whatever the language of the browser",
    },
    {
      wait = "window.__beforeReload === undefined && document.documentElement.lang === 'en' && document.querySelector('[data-tile=\"tasks\"]') !== null",
      timeout = 10000,
      note = "reloaded in English",
    },
    {
      expect = "(() => { const r = [...document.querySelectorAll('section')]"
        .. ".find((s) => s.querySelector('h2')?.textContent.trim() === 'Installed');"
        .. " return ['tasks', 'rules', 'docmap'].every((id) => r?.querySelector(`[data-tile=\"${id}\"]`)) })()",
      note = "tasks, rules and docmap are tiles under Installed",
    },
    { shot = "installed" },
    { click = '[data-tile="tasks"]', note = "one click on the tile of tasks" },
    {
      wait = "[...document.querySelectorAll('[role=status]')].some((s) => s.textContent.includes('Starting Tasks'))",
      timeout = 5000,
      note = "the page says it starts Tasks",
    },
    {
      wait = "document.querySelector('[data-tile=\"tasks\"]').textContent.includes('Starting')",
      note = "and the tile says it is starting",
    },
    { shot = "starting" },
  },
}
