# Updating

## Looking for updates

**Check for updates** in the row of tools asks GitHub about the apps, and the hub itself, at most once a day each. A tile with a newer build says so.

## One app, all apps

**Update** in the menu of a tile updates one app. **Update all** updates everything that can be updated here, one after the other. A web app is pulled into its clone; a native program is installed from its release, checked against its sums, on a private machine only. The list under the tiles shows each step.

## The hub itself

In the tab **About**, **Check the hub for updates** asks which releases there are. When a newer one is named, **Update the hub** installs it: the hub stops, the new one starts, and this page has to be paired again. Where the hub cannot update itself, About says why.

In a terminal, `hub-desktop update` does the same, whether the hub runs or not. `hub-desktop update --check` only says whether there is a newer version. `hub-desktop update --build` pulls the clone of the hub, builds it and installs that. While an update runs in a terminal, this page starts none.
