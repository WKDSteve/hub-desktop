//! The environment an app gets from the hub: the variables of the user and the machine as they are now, the way
//! Explorer hands them to what it starts after a `setx`.
//!
//! The hub runs for days. What it inherited at its own start is stale after a `setx` (ai-desktop got an old API key
//! and its `PUT /keys` was refused). So before each start the hub reads the variables of the machine
//! (`HKLM\...\Session Manager\Environment`) and of the user (`HKCU\Environment`) anew and applies what changed in them
//! since its own start to its own environment: a changed variable has its new value, a removed one is gone, a new one
//! is there. A variable whose value in the hub differed from the registry at its start was set for the hub alone (a
//! terminal, a test's `HUB_DESKTOP_*`) and stays as it is; one that was in the registry at its start but not in the
//! hub was taken away for the hub alone (a test that empties the environment) and stays away; so do the variables
//! Windows sets per session and that are not in those keys (`USERPROFILE`, `APPDATA`).
//!
//! Built as Windows does: the machine's values, then the user's (the user's wins), `REG_EXPAND_SZ` expanded against
//! what is built so far and the session's own variables, and `Path` as the machine's `;` the user's.
//!
//! No window for `WM_SETTINGCHANGE`: reading the two keys costs a millisecond, so reading them at every start gives
//! the same as reading them again when the message comes.

use std::collections::HashMap;
use std::ffi::OsString;

/// The key of the variables of the machine.
pub const MACHINE_KEY: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment";
/// The key of the variables of the user.
pub const USER_KEY: &str = r"HKCU\Environment";

/// A string value of one of the two keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Var {
    pub name: String,
    pub text: String,
    /// `REG_EXPAND_SZ`: holds `%VAR%` to expand.
    pub expand: bool,
}

/// Where the values come from: the registry, or a stand-in in a test (which never writes the real registry).
pub trait Source: Send + Sync {
    /// The string values of `key` (`MACHINE_KEY` or `USER_KEY`).
    ///
    /// # Errors
    ///
    /// The key could not be read.
    fn values(&self, key: &str) -> Result<Vec<Var>, String>;
}

/// The registry of this machine.
#[cfg(windows)]
pub struct Registry;

#[cfg(windows)]
impl Source for Registry {
    fn values(&self, key: &str) -> Result<Vec<Var>, String> {
        Ok(appkit_hub::winreg::values(key)?
            .into_iter()
            .map(|v| Var {
                name: v.name,
                text: v.text,
                expand: v.expand,
            })
            .collect())
    }
}

/// Names compare without case, as on Windows.
fn key(name: &str) -> String {
    name.to_ascii_uppercase()
}

/// The environment of the hub at its start, what the registry gave at that time, and where to read it now.
pub struct UserEnv {
    source: Box<dyn Source>,
    /// The hub's own environment at its start, in its order.
    process: Vec<(OsString, OsString)>,
    /// The registry variables at the hub's start, built (by upper-cased name); `None` when they could not be read.
    at_start: Option<HashMap<String, (String, String)>>,
}

impl UserEnv {
    /// The registry of this machine and the environment of this process; `None` where there is no registry.
    #[must_use]
    pub fn system() -> Option<Self> {
        #[cfg(windows)]
        {
            Some(Self::new(Box::new(Registry), std::env::vars_os().collect()))
        }
        #[cfg(not(windows))]
        {
            None
        }
    }

    /// `process` is the environment of the hub as it started; `source` is read now, as the state at its start.
    #[must_use]
    pub fn new(source: Box<dyn Source>, process: Vec<(OsString, OsString)>) -> Self {
        let at_start = built(source.as_ref(), &process).ok();
        Self {
            source,
            process,
            at_start,
        }
    }

    /// The whole environment for a program started now. An error when the registry cannot be read now or could not
    /// be at the start: the caller then lets the program inherit the hub's, as before.
    ///
    /// # Errors
    ///
    /// The registry could not be read.
    pub fn current(&self) -> Result<Vec<(OsString, OsString)>, String> {
        let at_start = self
            .at_start
            .as_ref()
            .ok_or("the variables of the registry could not be read at the start")?;
        let now = built(self.source.as_ref(), &self.process)?;
        Ok(apply(&self.process, at_start, &now))
    }
}

/// The hub's own environment with what changed in the registry since its start: `now` names the registry's
/// variables now, `at_start` at the start; a variable the hub had with another value than the registry at its start
/// was set for the hub alone and stays.
fn apply(
    process: &[(OsString, OsString)],
    at_start: &HashMap<String, (String, String)>,
    now: &HashMap<String, (String, String)>,
) -> Vec<(OsString, OsString)> {
    let mut out: Vec<(OsString, OsString)> = Vec::with_capacity(process.len() + now.len());
    let mut seen = std::collections::HashSet::new();
    for (name, value) in process {
        let Some(text) = name.to_str() else {
            out.push((name.clone(), value.clone()));
            continue;
        };
        let k = key(text);
        let from_registry = at_start
            .get(&k)
            .is_some_and(|(_, start)| value.to_str() == Some(start.as_str()));
        if !from_registry {
            // Set for the hub alone, or not a registry variable at all: as it is.
            seen.insert(k);
            out.push((name.clone(), value.clone()));
            continue;
        }
        seen.insert(k.clone());
        // From the registry: its value now, or gone.
        if let Some((_, fresh)) = now.get(&k) {
            out.push((name.clone(), OsString::from(fresh)));
        }
    }
    // New in the registry since the start: there now. One the registry had at the start and the hub did not was
    // taken away for the hub alone and stays away. In the order of the names, so that the list does not depend on
    // the order of a map.
    let mut added: Vec<_> = now
        .iter()
        .filter(|(k, _)| !seen.contains(*k) && !at_start.contains_key(*k))
        .collect();
    added.sort_by(|a, b| a.0.cmp(b.0));
    for (_, (name, value)) in added {
        out.push((OsString::from(name), OsString::from(value)));
    }
    out
}

/// The variables of the two keys as Windows builds them: by upper-cased name, the name as written and the value.
fn built(
    source: &dyn Source,
    process: &[(OsString, OsString)],
) -> Result<HashMap<String, (String, String)>, String> {
    let machine = source.values(MACHINE_KEY)?;
    let user = source.values(USER_KEY)?;
    Ok(build(&machine, &user, process))
}

fn build(
    machine: &[Var],
    user: &[Var],
    process: &[(OsString, OsString)],
) -> HashMap<String, (String, String)> {
    // What `%VAR%` may name: the session's own variables, then what is built so far.
    let mut known: HashMap<String, String> = process
        .iter()
        .filter_map(|(k, v)| Some((key(k.to_str()?), v.to_str()?.to_owned())))
        .collect();
    let mut out: HashMap<String, (String, String)> = HashMap::new();
    let mut machine_path: Option<String> = None;
    for (pass, vars) in [machine, user].into_iter().enumerate() {
        let is_user = pass == 1;
        // Plain values first, so that an expandable one sees them wherever it stands in the key.
        let ordered = vars
            .iter()
            .filter(|v| !v.expand)
            .chain(vars.iter().filter(|v| v.expand));
        for var in ordered {
            let k = key(&var.name);
            let mut value = if var.expand {
                expand(&var.text, &known)
            } else {
                var.text.clone()
            };
            if k == "PATH" {
                if is_user {
                    if let Some(sys) = &machine_path {
                        value = join_path(sys, &value);
                    }
                } else {
                    machine_path = Some(value.clone());
                }
            }
            known.insert(k.clone(), value.clone());
            let name = out
                .get(&k)
                .map_or_else(|| var.name.clone(), |(n, _)| n.clone());
            out.insert(k, (name, value));
        }
    }
    out
}

fn join_path(machine: &str, user: &str) -> String {
    match (machine.is_empty(), user.is_empty()) {
        (_, true) => machine.to_owned(),
        (true, false) => user.to_owned(),
        _ if machine.ends_with(';') => format!("{machine}{user}"),
        _ => format!("{machine};{user}"),
    }
}

/// `%NAME%` replaced by the value of `NAME`; a name that is not known stays as it is, `%` and all (as Windows does).
fn expand(text: &str, known: &HashMap<String, String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) if end > 0 => {
                let name = &after[..end];
                if let Some(value) = known.get(&key(name)) {
                    out.push_str(value);
                } else {
                    out.push('%');
                    out.push_str(name);
                    out.push('%');
                }
                rest = &after[end + 1..];
            }
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// A registry in memory: the test changes it as `setx` would change the real one.
    #[derive(Clone, Default)]
    pub struct FakeRegistry(pub Arc<Mutex<HashMap<String, Vec<Var>>>>);

    impl FakeRegistry {
        pub fn set(&self, key: &str, name: &str, text: &str, expand: bool) {
            let mut map = self.0.lock().unwrap();
            let list = map.entry(key.to_owned()).or_default();
            list.retain(|v| !v.name.eq_ignore_ascii_case(name));
            list.push(Var {
                name: name.to_owned(),
                text: text.to_owned(),
                expand,
            });
        }

        pub fn remove(&self, key: &str, name: &str) {
            if let Some(list) = self.0.lock().unwrap().get_mut(key) {
                list.retain(|v| !v.name.eq_ignore_ascii_case(name));
            }
        }
    }

    impl Source for FakeRegistry {
        fn values(&self, key: &str) -> Result<Vec<Var>, String> {
            Ok(self.0.lock().unwrap().get(key).cloned().unwrap_or_default())
        }
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        list.iter()
            .map(|(k, v)| (OsString::from(k), OsString::from(v)))
            .collect()
    }

    fn get<'a>(env: &'a [(OsString, OsString)], name: &str) -> Option<&'a str> {
        env.iter()
            .find(|(k, _)| k.to_str().is_some_and(|k| k.eq_ignore_ascii_case(name)))
            .and_then(|(_, v)| v.to_str())
    }

    /// A machine as it might be at the hub's start, and the hub's environment that Explorer built from it.
    fn machine() -> (FakeRegistry, Vec<(OsString, OsString)>) {
        let reg = FakeRegistry::default();
        reg.set(MACHINE_KEY, "Path", r"%SystemRoot%\system32;C:\Tools", true);
        reg.set(MACHINE_KEY, "windir", "%SystemRoot%", true);
        reg.set(USER_KEY, "Path", r"%USERPROFILE%\bin", true);
        reg.set(USER_KEY, "ANTHROPIC_API_KEY", "old", false);
        reg.set(USER_KEY, "GONE_SOON", "1", false);
        reg.set(USER_KEY, "TEMP", r"%USERPROFILE%\AppData\Local\Temp", true);
        let process = pairs(&[
            ("SystemRoot", r"C:\Windows"),
            ("USERPROFILE", r"C:\Users\me"),
            ("Path", r"C:\Windows\system32;C:\Tools;C:\Users\me\bin"),
            ("windir", r"C:\Windows"),
            ("ANTHROPIC_API_KEY", "old"),
            ("GONE_SOON", "1"),
            ("TEMP", r"C:\Users\me\AppData\Local\Temp"),
            ("HUB_DESKTOP_PORT", "47830"),
        ]);
        (reg, process)
    }

    /// The acceptance of the task: after a `setx` while the hub runs, the next start sees the new value, a variable
    /// removed since is gone, a new one is there; what the hub alone has stays.
    #[test]
    fn a_setx_while_the_hub_runs_reaches_the_next_start() {
        let (reg, process) = machine();
        let env = UserEnv::new(Box::new(reg.clone()), process);
        // Nothing changed: the hub's own environment, as it is.
        let same = env.current().unwrap();
        assert_eq!(get(&same, "ANTHROPIC_API_KEY"), Some("old"));
        assert_eq!(get(&same, "HUB_DESKTOP_PORT"), Some("47830"));

        // `setx ANTHROPIC_API_KEY new`, `reg delete HKCU\Environment /v GONE_SOON`, `setx FRESH 1`.
        reg.set(USER_KEY, "ANTHROPIC_API_KEY", "new", false);
        reg.remove(USER_KEY, "GONE_SOON");
        reg.set(USER_KEY, "FRESH", "1", false);
        let now = env.current().unwrap();
        assert_eq!(get(&now, "ANTHROPIC_API_KEY"), Some("new"));
        assert_eq!(get(&now, "GONE_SOON"), None);
        assert_eq!(get(&now, "FRESH"), Some("1"));
        assert_eq!(get(&now, "HUB_DESKTOP_PORT"), Some("47830"));
        assert_eq!(get(&now, "USERPROFILE"), Some(r"C:\Users\me"));
    }

    /// `Path` is the machine's `;` the user's, each `REG_EXPAND_SZ` expanded, and a change of either reaches it.
    #[test]
    fn path_and_expandable_values_are_built_as_windows_builds_them() {
        let (reg, process) = machine();
        let env = UserEnv::new(Box::new(reg.clone()), process);
        reg.set(
            USER_KEY,
            "Path",
            r"%USERPROFILE%\bin;%USERPROFILE%\.cargo\bin",
            true,
        );
        let now = env.current().unwrap();
        assert_eq!(
            get(&now, "PATH"),
            Some(r"C:\Windows\system32;C:\Tools;C:\Users\me\bin;C:\Users\me\.cargo\bin")
        );
        assert_eq!(get(&now, "TEMP"), Some(r"C:\Users\me\AppData\Local\Temp"));
        assert_eq!(get(&now, "windir"), Some(r"C:\Windows"));
        // One `Path` only, under the name the hub had.
        let paths: Vec<_> = now
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("PATH"))
            .collect();
        assert_eq!(paths.len(), 1, "{now:?}");
        assert_eq!(paths[0].0, "Path");
    }

    /// A variable set for the hub alone (a terminal, a test) keeps its value even when the registry changes it.
    #[test]
    fn a_variable_set_for_the_hub_alone_stays() {
        let (reg, mut process) = machine();
        for (k, v) in &mut process {
            if k == "ANTHROPIC_API_KEY" {
                *v = OsString::from("from-the-terminal");
            }
        }
        let env = UserEnv::new(Box::new(reg.clone()), process);
        reg.set(USER_KEY, "ANTHROPIC_API_KEY", "new", false);
        let now = env.current().unwrap();
        assert_eq!(get(&now, "ANTHROPIC_API_KEY"), Some("from-the-terminal"));
    }

    /// A variable taken away from the hub (a test empties its environment) does not come back from the registry,
    /// not even after a `setx` of it; one that is new in the registry since the start does come.
    #[test]
    fn a_variable_taken_away_from_the_hub_stays_away() {
        let (reg, mut process) = machine();
        process.retain(|(k, _)| k != "ANTHROPIC_API_KEY");
        let env = UserEnv::new(Box::new(reg.clone()), process);
        assert_eq!(get(&env.current().unwrap(), "ANTHROPIC_API_KEY"), None);
        reg.set(USER_KEY, "ANTHROPIC_API_KEY", "new", false);
        reg.set(USER_KEY, "FRESH", "1", false);
        let now = env.current().unwrap();
        assert_eq!(get(&now, "ANTHROPIC_API_KEY"), None);
        assert_eq!(get(&now, "FRESH"), Some("1"));
    }

    #[test]
    fn expand_leaves_an_unknown_name_and_a_lone_percent_as_they_are() {
        let known = HashMap::from([("A".to_owned(), "x".to_owned())]);
        assert_eq!(expand("%a%-%B%-100%", &known), "x-%B%-100%");
        assert_eq!(expand("%%a", &known), "%%a");
    }

    /// A registry that cannot be read is an error, so that the caller falls back to the hub's environment.
    #[test]
    fn a_registry_that_cannot_be_read_is_an_error() {
        struct Broken;
        impl Source for Broken {
            fn values(&self, _key: &str) -> Result<Vec<Var>, String> {
                Err("denied".to_owned())
            }
        }
        let env = UserEnv::new(Box::new(Broken), pairs(&[("A", "1")]));
        assert!(env.current().is_err());
    }
}
