-- Stop in the menu of a running kit app's tile, against a real hub of an app: a sheet would need a second program that
-- answers as that hub for the whole run, which no app of .testing.lua starts (ui/e2e/hub.spec.ts checks the request and
-- the argv with a stand-in server). A person does it in the real profile; the sheet asks.
return {
  id = "hub-desktop.handtest-stop-app",
  feature = "hub-desktop.stop-app",
  title = "hub-desktop: Stop in the menu of a running kit app's tile stops that app",
  task = "hub-desktop/abnahme-runde-hub-desktop-in-der-echten-app-im-browser-und",
  engine = "manual",
  steps = {
    { ask = "With tasks-desktop running, its tile says Running, and Stop in its menu (Shift+Enter) ends it?" },
    { ask = "The page says Stopping Tasks, and a moment later the tile is no longer Running?" },
    { ask = "The tile of an app that is not of the kit (docmap) has Stop disabled in its menu, with the reason?" },
  },
}
