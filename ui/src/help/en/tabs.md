# The tabs of the hub

The bar has one row: the logo, the areas Apps and Testing, Options, the Help menu, and Sign out on the right. The area in front is marked. Options opens a window over the page, and the page stays usable.

## Apps

A tile for each app. **Installed** holds what is on this machine; **Install or download** holds the rest, with the way to get it. A row of tools under the bar (only under Apps) holds the filter (key `/`), **Look again** (key `r`), **Check for updates** and **Update all**. The filter hides tiles by name; **Look again** makes the hub look at the machine again.

Under the tiles, **Updates** lists for each app what can be updated here, how the last update went and what the programs printed. It is there only when there is something to show; a running update marks Apps in the bar.

## Testing

Shown only when there is something to show: a testing export folder named in `config.json`, or hints of the CI watcher. Each repository has a light with a word, so that colour is never alone. Next to it stands what each source says, where it ran and how long ago; a quick commit check is no proof, a proven tree is one. A later complete green clears an older red, nothing less does; a red CI is cleared only by a newer CI run. **Red cases** lists what failed; **Run…** asks Testing to run it.

## Options

A window with its own tabs. `Esc` closes it. What you typed and did not save is still there when you open it again.

- **General**: the language and the look of the page
- **Updates**: the automatic updates
- **CI watcher**: on or off, and the minutes between two rounds
- **About**: see below

## About

A tab of the options, also in the Help menu (**About the hub**). It shows the version and build of the hub, the repository and license, the newest version release, and the update of the hub itself. **Versions** (also in the Help menu) copies it as text.
