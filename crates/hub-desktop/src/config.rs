//! The settings of the hub: `config.json` in the config folder. The keys every app has come from
//! `appkit-hub`; the hub's own is `web_root`, the folder with the checkouts of the web variants. The
//! mode a tile opens in follows with the page.
//!
//! The file is read by the hub and written by a person. Nothing in it names a program or a way to
//! start one: those are in the catalog.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub use appkit_hub::config::{AppSettings, ConfigError};
pub use appkit_hub::env::Env;

/// The keys of `config.json` that only the hub has.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HubSettings {
    /// The folder that holds the checkouts of the web variants (`tasks-web`, …); none: `$REPOS_DIR`, then
    /// `<home>\hub-web-apps`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web_root: Option<PathBuf>,
    /// The export folder of testing.nvim (`testing export --out`) the monitor reads; none: no monitor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub testing_export: Option<PathBuf>,
    /// What a person chose for a tile, by the id of the app of the catalog.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tiles: BTreeMap<String, TileSettings>,
    /// What an update insists on.
    #[serde(default, skip_serializing_if = "UpdateSettings::is_default")]
    pub update: UpdateSettings,
    /// The apps of the kit whose hub hub-desktop starts in the background when it starts with its icon
    /// in the notification area (`tray`: the login, a link, a double click), by the id of the catalog.
    /// `autostart on` fills it with the apps that had a login entry of their own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub start_with_hub: Vec<String>,
    /// The CI watcher (`ciwatch.rs`) writes the verdict of the hosted CI into the finished tasks whose `ci` is
    /// `pending` or `red`, through the tasks command. None: on; `false` turns it off. A hub of a test never runs
    /// it, whatever this says (`ciwatch::allowed`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ci_watch: Option<bool>,
    /// How many minutes lie between two rounds of the CI watcher; none: 5. A value outside 1 to 60 is the default,
    /// with a note (`ciwatch::schedule_of`). Read before every round: a change counts without a new start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ci_watch_interval_min: Option<u64>,
    /// The self-hosted runners of this machine (`runners.rs`).
    #[serde(default, skip_serializing_if = "RunnerSettings::is_default")]
    pub runners: RunnerSettings,
}

/// The choices for the self-hosted runners (`runners` in `config.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RunnerSettings {
    /// A runner that is not running while a push of its repository waits for it (`waiting_runner`) is started
    /// without asking (`runners.ps1 ensure <repo>`). Off: the icon says so and starts it on a click. Never on the
    /// workstation.
    #[serde(default)]
    pub start_when_waiting: bool,
}

impl RunnerSettings {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// The choices for updates (`update` in `config.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateSettings {
    /// A native build whose attestation could not be checked (`gh attestation verify`) is not installed. Off:
    /// it is installed on its `SHA256SUMS`, with a note. A build whose attestation is wrong is never installed.
    #[serde(default)]
    pub require_attestation: bool,
}

impl UpdateSettings {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// The choices for one tile. Only the mode a click opens: nothing that names a program.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TileSettings {
    /// `native` or `web`; none: the default of the catalog.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
}

/// The mode a word of the settings or of a request names.
#[must_use]
pub fn mode_of(word: &str) -> Option<crate::catalog::Mode> {
    match word {
        "native" => Some(crate::catalog::Mode::Native),
        "web" => Some(crate::catalog::Mode::Web),
        _ => None,
    }
}

/// The word of a mode.
#[must_use]
pub fn mode_word(mode: crate::catalog::Mode) -> &'static str {
    match mode {
        crate::catalog::Mode::Native => "native",
        crate::catalog::Mode::Web => "web",
    }
}

impl AppSettings for HubSettings {
    /// A folder that is not absolute would mean whatever the working folder is; a share or a device
    /// path is not a place the hub looks for programs or pages.
    fn validate(&self) -> Result<(), String> {
        if let Some(root) = &self.web_root
            && crate::paths::usable_root(root.clone()).is_none()
        {
            return Err(format!(
                "web_root: {} is not an absolute folder of this machine",
                root.display()
            ));
        }
        if let Some(dir) = &self.testing_export
            && crate::paths::usable_root(dir.clone()).is_none()
        {
            return Err(format!(
                "testing_export: {} is not an absolute folder of this machine",
                dir.display()
            ));
        }
        for (i, id) in self.start_with_hub.iter().enumerate() {
            if !crate::catalog::find(id).is_some_and(crate::catalog::Entry::is_kit_hub) {
                return Err(format!(
                    "start_with_hub: {id:?} is not an app of the catalog with a hub of the kit"
                ));
            }
            if self.start_with_hub[..i].contains(id) {
                return Err(format!("start_with_hub: {id:?} is named twice"));
            }
        }
        for (id, tile) in &self.tiles {
            if crate::catalog::find(id).is_none() {
                return Err(format!("tiles: {id:?} is not an app of the catalog"));
            }
            if let Some(word) = &tile.mode
                && mode_of(word).is_none()
            {
                return Err(format!("tiles.{id}.mode: {word:?} is not native or web"));
            }
        }
        Ok(())
    }
}

/// The settings file of the hub.
pub type FileConfig = appkit_hub::config::FileConfig<HubSettings>;

/// The config folder of this app on this device (see [`appkit_hub::config::config_dir`]).
#[must_use]
pub fn config_dir(env: &Env) -> Option<PathBuf> {
    appkit_hub::config::config_dir(env, &crate::IDENTITY)
}

/// Load `config.json` from `dir`. A missing file is an empty config.
///
/// # Errors
///
/// [`ConfigError`] when the file exists and cannot be read or is not valid.
pub fn load_file(dir: &Path) -> Result<FileConfig, ConfigError> {
    appkit_hub::config::load_file(dir)
}

/// Load `config.json` from `dir`, let `change` change it and write it, all under the lock of the kit
/// (`config.json.lock`). An app that edits `start_with_hub` (`appkit_hub::loginstate`) takes the same lock, so
/// neither write loses the other's change. A `change` that fails writes nothing.
///
/// # Errors
///
/// The reason, as text: the lock, the file, or what `change` said.
pub fn update_file(
    dir: &Path,
    change: impl FnOnce(&mut FileConfig) -> Result<(), String>,
) -> Result<(), String> {
    appkit_hub::config::update_file(dir, change)
}

/// What an app does when it edits `start_with_hub` (`appkit_hub::loginstate`): under the lock of the kit it reads
/// `config.json`, and writes it back with `id` on the list. While it holds the lock, `hub` runs in another thread
/// and is given time to write; it is joined after the app has written. A write of `hub` that does not take the
/// lock is then overwritten by the app's, a write that does comes after it.
#[cfg(test)]
pub(crate) fn an_app_adds_to_the_list_while(
    dir: &Path,
    id: &str,
    hub: impl FnOnce() + Send + 'static,
) {
    use serde_json::{Map, Value};
    let mut running = None;
    appkit_hub::config::locked(dir, || {
        let path = dir.join("config.json");
        let mut doc: Map<String, Value> = match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).map_err(|e| e.to_string())?,
            Err(_) => Map::new(),
        };
        running = Some(std::thread::spawn(hub));
        // Ample for a load and a save that do not wait for the lock.
        std::thread::sleep(std::time::Duration::from_millis(500));
        doc.entry("start_with_hub")
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .ok_or("start_with_hub is not a list")?
            .push(Value::String(id.to_owned()));
        let text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(|e| e.to_string())
    })
    .expect("the app's edit");
    running
        .expect("the hub ran")
        .join()
        .expect("the hub's write");
}

#[cfg(test)]
mod tests {
    use appkit_scratch::Scratch;

    use super::*;

    #[test]
    fn env_override_wins_for_the_config_dir() {
        let env = Env::from_pairs([("HUB_DESKTOP_CONFIG_DIR", "C:/x/cfg"), ("APPDATA", "C:/a")]);
        assert_eq!(config_dir(&env), Some(PathBuf::from("C:/x/cfg")));
    }

    #[test]
    fn a_missing_file_is_an_empty_config() {
        let parent = Scratch::new("hub-no-such-config-dir");
        let dir = parent.path().join("absent");
        let cfg = load_file(&dir).expect("a missing file is fine");
        assert!(cfg.port.is_none() && cfg.app.web_root.is_none());
    }

    #[test]
    fn a_key_nobody_knows_is_refused() {
        assert!(serde_json::from_str::<FileConfig>(r#"{"port":17610}"#).is_ok());
        assert!(serde_json::from_str::<FileConfig>(r#"{"prot":17610}"#).is_err());
        assert!(serde_json::from_str::<FileConfig>(r#"{"web_root":"C:/w","port":17610}"#).is_ok());
    }

    /// The file can name where the pages are and nothing that is run: a key for a program is a key
    /// nobody knows.
    #[test]
    fn the_file_cannot_name_a_program_or_a_way_to_start_one() {
        for key in [
            "program", "command", "argv", "exe", "launch", "native", "args", "path",
        ] {
            let text = format!(r#"{{"{key}":"C:/Windows/System32/cmd.exe"}}"#);
            assert!(serde_json::from_str::<FileConfig>(&text).is_err(), "{key}");
        }
    }

    #[test]
    fn the_web_root_must_be_an_absolute_folder_of_this_machine() {
        let ok = |root: &str| {
            HubSettings {
                web_root: Some(PathBuf::from(root)),
                ..HubSettings::default()
            }
            .validate()
        };
        let at = if cfg!(windows) { "C:" } else { "" };
        assert!(ok(&format!("{at}/repos")).is_ok());
        for bad in ["repos", r"\\server\share\w", &format!("{at}/a/../b")] {
            assert!(ok(bad).is_err(), "{bad}");
        }
        assert!(HubSettings::default().validate().is_ok());
    }

    #[test]
    fn the_export_folder_of_the_monitor_must_be_an_absolute_folder_of_this_machine() {
        let ok = |dir: &str| {
            HubSettings {
                testing_export: Some(PathBuf::from(dir)),
                ..HubSettings::default()
            }
            .validate()
        };
        let at = if cfg!(windows) { "C:" } else { "" };
        assert!(ok(&format!("{at}/results/export")).is_ok());
        for bad in ["export", r"\\server\share\e", &format!("{at}/a/../b")] {
            assert!(ok(bad).is_err(), "{bad}");
        }
    }

    fn tiles(json: &str) -> Result<HubSettings, String> {
        let cfg: FileConfig = serde_json::from_str(json).map_err(|e| e.to_string())?;
        cfg.app.validate().map(|()| cfg.app)
    }

    #[test]
    fn the_hubs_started_with_hub_desktop_are_apps_of_the_kit_named_once() {
        let ok = tiles(r#"{"start_with_hub":["tasks","rules"]}"#).unwrap();
        assert_eq!(ok.start_with_hub, ["tasks", "rules"]);
        for bad in [
            r#"{"start_with_hub":["nope"]}"#,
            r#"{"start_with_hub":["docmap"]}"#,
            r#"{"start_with_hub":["ai"]}"#,
            r#"{"start_with_hub":["tasks","tasks"]}"#,
            r#"{"start_with_hub":"tasks"}"#,
            r#"{"start_with_hub":[{"program":"C:/x.exe"}]}"#,
        ] {
            assert!(tiles(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_runner_starts_without_asking_only_when_the_file_says_so() {
        assert!(!tiles("{}").unwrap().runners.start_when_waiting);
        assert!(
            tiles(r#"{"runners":{"start_when_waiting":true}}"#)
                .unwrap()
                .runners
                .start_when_waiting
        );
        for bad in [
            r#"{"runners":{"start_when_waiting":"yes"}}"#,
            r#"{"runners":{"script":"C:/x.ps1"}}"#,
            r#"{"runners":true}"#,
        ] {
            assert!(tiles(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_ci_watcher_is_on_unless_the_file_turns_it_off() {
        assert_eq!(tiles("{}").unwrap().ci_watch, None);
        assert_eq!(tiles(r#"{"ci_watch":true}"#).unwrap().ci_watch, Some(true));
        assert_eq!(
            tiles(r#"{"ci_watch":false}"#).unwrap().ci_watch,
            Some(false)
        );
        // A number outside the bounds is no broken file: the watcher takes the default and says so.
        for minutes in [0, 5, 61, 100_000] {
            let text = format!(r#"{{"ci_watch_interval_min":{minutes}}}"#);
            assert_eq!(tiles(&text).unwrap().ci_watch_interval_min, Some(minutes));
        }
        for bad in [
            r#"{"ci_watch":"yes"}"#,
            r#"{"ci_watch":{"vault":"C:/v"}}"#,
            r#"{"ci_watch_interval_min":"5"}"#,
            r#"{"ci_watch_interval_min":-1}"#,
            r#"{"ci_watch_interval_min":2.5}"#,
        ] {
            assert!(tiles(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_tile_can_name_a_mode_of_an_app_of_the_catalog_and_nothing_else() {
        let ok = tiles(r#"{"tiles":{"tasks":{"mode":"web"},"rules":{}}}"#).unwrap();
        assert_eq!(ok.tiles["tasks"].mode.as_deref(), Some("web"));
        for bad in [
            r#"{"tiles":{"nope":{"mode":"web"}}}"#,
            r#"{"tiles":{"tasks":{"mode":"fly"}}}"#,
            r#"{"tiles":{"tasks":{"mode":"native","program":"C:/x.exe"}}}"#,
            r#"{"tiles":{"tasks":{"argv":["--evil"]}}}"#,
            r#"{"tiles":{"hub":{"mode":"native"}}}"#,
        ] {
            assert!(tiles(bad).is_err(), "{bad}");
        }
    }
}
