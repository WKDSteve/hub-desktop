# Updating

## Looking for updates

**Check for updates** in the row of tools asks GitHub about the apps, and the hub itself, at most once a day each. A tile with a newer build says so.

## One app, all apps

**Update** in the menu of a tile updates one app. **Update all** updates everything that can be updated here, one after the other. A web app is pulled into its clone; a native program is installed from its release, checked against its sums, on a private machine only. The list under the tiles shows each step.

## Without a click

In **Options**, **Automatic updates** has a box for every app and one per installed app. All are clear until you tick one; the hub says so once above the tiles. With a box ticked, the hub looks for a newer build about every six hours. It installs one only while the app is closed and nobody has changed anything on this page for five minutes, with the same checks as the button, and never a build whose attestation could not be checked. A running app is never stopped: the update waits until it is closed, and Options says what waited and why. What was installed stands above the tiles until you confirm it. The hub itself is never updated without a click.

## The hub itself

Under **Options**, **About**, **Check the hub for updates** asks which releases there are. When a newer one is named, **Update the hub** installs it: the hub stops, the new one starts, and this page has to be paired again. Where the hub cannot update itself, About says why.

In a terminal, `hub-desktop update` does the same, whether the hub runs or not. `hub-desktop update --check` only says whether there is a newer version. `hub-desktop update --build` pulls the clone of the hub, builds it and installs that. While an update runs in a terminal, this page starts none.
