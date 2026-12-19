-- An empty machine of the run (.testing.lua, app "hub"): no app is installed, the page says so in words, and every app
-- of the catalog is below under Install or download, quieter, with the link to its release or the badge Planned.
--   testing sheets step not-installed --headed
return {
  id = "hub-desktop.not-installed",
  feature = "hub-desktop.not-installed",
  title = "hub-desktop: apps that are not installed are listed quieter under Install or download",
  task = "testing.nvim/feature-blaetter-fuer-die-luecken-der-app-kataloge-pult-stre",
  engine = "browser",
  app = "hub",
  sizes = { { cols = 1000, rows = 700 } },
  steps = {
    { scheme = "light" },
    { open = "${link}", note = "the pairing link the hub printed" },
    {
      wait = "document.querySelector('[data-tile]') !== null",
      timeout = 10000,
      note = "paired: the catalog is drawn",
    },
    {
      expect = "(localStorage.setItem('hub-desktop.lang', 'en'), window.__beforeReload = true, setTimeout(() => location.reload(), 0), true)",
      note = "the page in English, whatever the language of the browser",
    },
    {
      wait = "window.__beforeReload === undefined && document.documentElement.lang === 'en' && document.querySelector('[data-tile]') !== null",
      timeout = 10000,
      note = "reloaded in English",
    },
    {
      wait = "document.body.innerText.includes('No app is installed on this machine yet.')",
      note = "the empty area says so in words",
    },
    {
      expect = "(() => { const r = [...document.querySelectorAll('section')]"
        .. ".find((s) => s.querySelector('h2')?.textContent.trim() === 'Install or download');"
        .. " return r?.querySelectorAll('li').length === 9 })()",
      note = "all nine apps of the catalog are under Install or download",
    },
    {
      expect = "[...document.querySelectorAll('a[data-tile]')].every((a) =>"
        .. " a.href.startsWith('https://github.com/WKDSteve/') && a.target === '_blank' && /noopener/.test(a.rel))",
      note = "each one that can be had links to its release, opened safely",
    },
    {
      expect = "document.querySelector('[data-tile=\"takt\"]')?.textContent.includes('Planned')",
      note = "a planned app says so and is no link",
    },
    { shot = "empty-light" },
    { scheme = "dark" },
    { shot = "empty-dark" },
  },
  judge = { "The tiles under Install or download look quieter than an installed tile would, in light and dark" },
}
