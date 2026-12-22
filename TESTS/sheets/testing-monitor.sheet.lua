-- The section Testing on a machine of the run (.testing.lua, app "hub-export": config.json names the testing export of
-- four repositories of ui/e2e/machine.ts): a light per repository, red first, each said in words, the red
-- cases of the red one by file and line, as text, and the buttons that ask testing-desktop (a fake program of the
-- run) for a run: the hub starts it with `open --run`, and the page says that Testing asks before it runs.
--   testing sheets step testing-monitor --headed
return {
  id = "hub-desktop.testing-monitor",
  feature = "hub-desktop.testing-monitor",
  title = "hub-desktop: the section Testing shows a light per repository and the red cases of a red run",
  task = "testing.nvim/feature-blaetter-fuer-die-luecken-der-app-kataloge-pult-stre",
  engine = "browser",
  app = "hub-export",
  sizes = { { cols = 1000, rows = 800 } },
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
    { click = 'role=button[name="Testing"]', note = "the area Testing" },
    { wait = "document.querySelectorAll('[data-repo]').length === 4", timeout = 5000, note = "four repositories" },
    {
      expect = "[...document.querySelectorAll('[data-repo]')].map((e) => e.dataset.repo).join()"
        .. " === 'alpha.nvim,gamma.nvim,beta.nvim,delta.nvim'",
      note = "red first, then amber, green and unknown",
    },
    {
      expect = "[...document.querySelectorAll('[data-repo]')].map((e) => e.dataset.light).join()"
        .. " === 'red,amber,green,unknown'",
      note = "each with its light",
    },
    {
      expect = "document.querySelector('[data-repo=\"alpha.nvim\"]').textContent.includes('local red (3 failing)')",
      note = "the light is said in words, not only a colour",
    },
    {
      expect = "((t) => t.includes('quick commit check regression, no proof (WSL2, Linux, ')"
        .. " && t.includes('tree proven (snapshot, Windows, '))"
        .. "(document.querySelector('[data-repo=\"beta.nvim\"]').textContent)",
      note = "beta.nvim is green by the later proof; the quick check before it is said to be none",
    },
    {
      expect = "document.querySelector('[data-repo=\"alpha.nvim\"]').textContent.includes('no commit check')"
        .. " && document.querySelector('[data-repo=\"gamma.nvim\"]').textContent.includes('commit check unknown')",
      note = "no check and one the export does not tell are two answers",
    },
    { shot = "monitor" },
    { click = 'role=button[name="Red cases"]', note = "the red cases of alpha.nvim" },
    {
      wait = "document.body.innerText.includes('TESTS/a_spec.lua')"
        .. " && document.body.innerText.includes('TESTS/z_spec.lua')",
      timeout = 5000,
      note = "its red cases, by file",
    },
    { shot = "red-cases" },
    {
      expect = "document.querySelectorAll('[data-run]').length === 4"
        .. " && document.querySelectorAll('[data-run-file]').length === 2",
      note = "testing-desktop is installed: a run for each row and for each red case",
    },
    { click = 'role=button[name="Run the tests of alpha.nvim in Testing"]', note = "a run of alpha.nvim" },
    {
      wait = "document.body.innerText.includes('Testing opens and asks before alpha.nvim runs.')",
      timeout = 5000,
      note = "the hub started testing-desktop; its page asks before the run starts",
    },
    { shot = "run-asked" },
  },
}
