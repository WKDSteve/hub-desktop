-- The page About of the options and the Help of the hub on an empty machine of the run (.testing.lua). The hub of a
-- sheet is a hub of a test: it asks GitHub nothing and says so. The update of a hub of a person is ui/e2e/hub.spec.ts with a played
-- answer; this sheet keeps the shots for the judgement whether both read well, light and dark.
--   testing sheets step about-help --headed
return {
  id = "hub-desktop.about-help",
  feature = "hub-desktop.about",
  title = "hub-desktop: About with its links and the check, and the Help window, light and dark",
  task = "hub-desktop/abnahme-ueber-hilfe-und-kopfzeile-im-installierten-hub",
  engine = "browser",
  app = "hub",
  sizes = { { cols = 1000, rows = 800 } },
  steps = {
    { scheme = "light" },
    { open = "${link}", note = "the pairing link the hub printed" },
    { wait = "document.getElementById('open-options') !== null", timeout = 10000, note = "paired: the header is there" },
    { expect = "(localStorage.setItem('hub-desktop.lang', 'en'), window.__beforeReload = true, setTimeout(() => location.reload(), 0), true)", note = "the page in English, whatever the language of the browser" },
    { wait = "window.__beforeReload === undefined && document.documentElement.lang === 'en' && document.querySelector('[data-tile=\"tasks\"]') !== null", timeout = 10000, note = "reloaded in English" },
    { click = "#open-options", note = "the options" },
    { wait = "document.querySelector('[data-options-tab=about]') !== null", timeout = 10000 },
    { click = "[data-options-tab=about]", note = "their page About" },
    { wait = "document.querySelector('[data-about] a[href=\"https://github.com/WKDSteve/hub-desktop\"]') !== null" },
    { expect = "document.querySelector('[data-hub-update]').textContent.includes('Not checked yet.')" },
    { click = "[data-hub-release] button" },
    { wait = "document.body.textContent.includes('This hub does not ask GitHub.')", timeout = 5000, note = "a hub of a test" },
    { shot = "about-light" },
    { scheme = "dark" },
    { shot = "about-dark" },
    { press = "?" },
    { wait = "document.querySelector('dialog:modal article') !== null && document.querySelector('dialog:modal article').textContent.length > 20", timeout = 10000, note = "the documentation window" },
    { shot = "help-dark" },
    { scheme = "light" },
    { shot = "help-light" },
  },
  judge = {
    "About reads as two blocks: which hub with its links, and Updates with the status and the buttons, light and dark",
    "The documentation window lists the four documents and shows the chosen one, readable light and dark",
  },
}
