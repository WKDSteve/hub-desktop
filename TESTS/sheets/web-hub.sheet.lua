-- The web hub: hub.html from disk next to the page of a neighbour (.testing.lua, app "web-hub",
-- tools/sheet-web-hub.mjs). It lists the apps, links a web variant to the page next to it and says it has not checked
-- it, marks a program as one it cannot start, and runs nothing. ui/e2e-web/hub.spec.ts goes further (the policy, the
-- folder of the clones, axe).
--   testing sheets step web-hub --headed
return {
  id = "hub-desktop.web-hub",
  feature = "hub-desktop.web-hub",
  title = "hub-desktop: hub.html opened from disk lists the web variants and runs nothing",
  task = "testing.nvim/feature-blaetter-fuer-die-luecken-der-app-kataloge-pult-stre",
  engine = "browser",
  app = "web-hub",
  sizes = { { cols = 1000, rows = 700 } },
  steps = {
    { scheme = "light" },
    { open = "${link}", note = "hub.html from disk" },
    {
      wait = "document.querySelector('[data-tile=\"tasks\"]') !== null",
      timeout = 10000,
      note = "the apps are listed",
    },
    {
      -- The mark stays on the old page only: the wait below holds on the new one, never before the timer reloads.
      expect = "(localStorage.setItem('hub-desktop.lang', 'en'), window.__beforeReload = true, "
        .. "setTimeout(() => location.reload(), 0), true)",
      note = "the page in English, whatever the language of the browser",
    },
    {
      wait = "window.__beforeReload === undefined && document.documentElement.lang === 'en' "
        .. "&& document.querySelector('[data-tile=\"tasks\"]') !== null",
      timeout = 10000,
      note = "reloaded in English",
    },
    {
      expect = "document.querySelector('[data-tile=\"tasks\"]').getAttribute('href') === '../tasks-web/tasks.html'",
      note = "the web variant of tasks is a link to the page next to this one",
    },
    {
      expect = "document.querySelector('[data-tile=\"tasks\"]').textContent.includes('Not checked')",
      note = "and says it has not been checked",
    },
    {
      expect = "document.querySelector('[data-tile=\"rules\"]').textContent.includes('Not startable in the web hub')",
      note = "a program is listed as one the web hub cannot start",
    },
    { expect = "!document.body.innerText.includes('Look again')", note = "no button that asks the network" },
    { shot = "web-hub" },
  },
}
