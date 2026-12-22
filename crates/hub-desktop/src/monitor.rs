//! The monitor: a light per repository, read from an export folder of testing.nvim (`testing-export/1`).
//!
//! testing.nvim owns the history and the start of a run; the hub keeps none of it and starts nothing here
//! (concept 10, M3). It reads one folder the person named (`testing_export` in `config.json`) and follows the
//! rules for a reader of `docs/OUTPUT-FORMATS.md` of testing.nvim:
//!
//! - the manifest `testing-export.json` first, and only the file it lists (`fleet.json`) with the size it says;
//! - a higher `schema` major, a document of another `kind`, a document bigger than 8 MiB, and a fleet that is
//!   not in the export form or whose data classes were not asked are refused;
//! - an unknown field is ignored, a missing or `null` value is unknown, never 0.
//!
//! Nothing a foreign file says reaches the page as it is: every word is mapped to a word of this module,
//! every text is cut. The reason a folder cannot be read is a fixed sentence, never a path.
//!
//! The light of a repository: the last local result, and next to it what the pipelines say ([`pipelines_light`]: the
//! run in the working tree, the check of a commit, the proof of a tree, the hosted CI). The worse of the two wins.
//!
//! The red cases of one repository (`repos/<key>.json`, kind `repo`) are read the same way, on request: only a file
//! the manifest lists, of the size it says, whose `repo.key` is the key asked for.
//!
//! The check of `sha256` of the manifest is not made on purpose (the hub runs nothing from the export, and the
//! manifest is written last, so the size catches a half-written export); the size is checked.

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

/// The folder's documents the hub reads; the manifest names the rest.
const MANIFEST: &str = "testing-export.json";
const FLEET: &str = "fleet.json";

/// A document bigger than this is refused (the contract's limit).
const MAX_BYTES: u64 = 8 * 1024 * 1024;
/// More rows than this are not shown.
const MAX_ROWS: usize = 500;
/// A name longer than this is cut.
const MAX_NAME: usize = 80;

/// The highest major version of `testing-export` this hub reads.
const MAJOR: u64 = 1;

/// More red cases than this are not shown (the document holds at most 500).
const MAX_CASES: usize = 200;
/// A failure text (message, expected, actual) longer than this is cut (the contract cuts at 4 KiB).
const MAX_TEXT: usize = 4096;
/// A file, a case name or a describe title longer than this is cut.
const MAX_LABEL: usize = 300;
/// At most this many describe titles of a case.
const MAX_DESCRIBE: usize = 10;
/// A key longer than this is no key of the export.
const MAX_KEY: usize = 120;

/// How a repository stands, worst first when sources disagree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Light {
    Red,
    Amber,
    Green,
    /// No source says anything.
    Unknown,
}

/// A kept result of testing.nvim that an older engine does not export (capability `ci_commit`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Kept<T> {
    /// The export does not say: an engine before the capability, no local read, or a value this hub cannot read.
    Unknown,
    /// The export says that none is kept.
    None,
    Kept(T),
}

impl<T> Kept<T> {
    fn get(&self) -> Option<&T> {
        match self {
            Self::Kept(value) => Some(value),
            Self::Unknown | Self::None => None,
        }
    }
}

/// The youngest kept result of `testing ci commit`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommitCheck {
    /// `clean`, `flaky`, `known_red`, `regression`, `unclassified`, `docs_only`, `empty`, `nothing_affected`.
    pub verdict: &'static str,
    /// A quick check: whatever it says, it proves no tree.
    pub quick: bool,
    /// `snapshot` (a worktree of the commit) or `wsl`; `None`: not known.
    pub origin: Option<&'static str>,
    /// `windows`, `linux`, `macos`; `None`: not known.
    pub system: Option<&'static str>,
    pub time: Option<String>,
}

/// The youngest proof of a tree: a complete, green run of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TreeProof {
    pub origin: Option<&'static str>,
    pub system: Option<&'static str>,
    pub time: Option<String>,
}

/// One repository of the fleet, reduced to what the page shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RepoLight {
    pub key: String,
    pub name: String,
    pub light: Light,
    /// The last local result: `green`, `green_partial`, `red`; `None`: no result (or not read here).
    pub local: Option<&'static str>,
    /// Red cases of that result.
    pub fail: Option<u64>,
    /// Spec files whose result is outdated.
    pub stale: Option<u64>,
    /// The last local pipeline run: `green`, `green_partial`, `red`, `error`, `infra`.
    pub ci_local: Option<&'static str>,
    /// When that run was (UTC).
    pub ci_local_time: Option<String>,
    pub ci_commit: Kept<CommitCheck>,
    pub ci_proof: Kept<TreeProof>,
    /// The latest GitHub run for the head: a state word of the contract, or `None` when not asked.
    pub ci_remote: Option<&'static str>,
    /// When that run ended (UTC); `None` while it has not, or when the document does not say.
    pub ci_remote_time: Option<String>,
    /// When the local result was made, as the document says (UTC).
    pub ts: Option<String>,
    /// The key has the form `testing-desktop open --run` takes: the page may offer a run of it.
    pub runnable: bool,
}

/// What the page gets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Reading {
    /// No folder named: the page shows nothing of the monitor.
    NotConfigured,
    /// The folder is there but cannot be read; the reason is one of the fixed sentences.
    Problem { problem: &'static str },
    Ready {
        generated_at: Option<String>,
        /// `false`: the export was made where nothing runs (the workstation); the local columns are unknown.
        local_read: bool,
        repos: Vec<RepoLight>,
    },
}

/// One red case of the last local run, as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RedCase {
    /// The spec file, relative to the repository (as the export writes it).
    pub file: String,
    pub line: Option<u64>,
    /// `fail`, `error`, `timeout`, `crash`, `xpass`.
    pub status: &'static str,
    pub name: String,
    /// The describe titles, outermost first.
    pub describe: Vec<String>,
    /// The texts of the failure, redacted by testing.nvim; line breaks kept, shown as text only.
    pub message: Option<String>,
    pub expected: Option<String>,
    pub actual: Option<String>,
    pub flaky: bool,
    /// The file has the form `testing-desktop open --run … --file` takes: the page may offer a run of it.
    pub runnable: bool,
}

/// What the page gets for the red cases of one repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum CasesReading {
    NotConfigured,
    Problem {
        problem: &'static str,
    },
    Ready {
        key: String,
        /// `false`: the export was made where nothing runs; there are no cases to tell.
        local_read: bool,
        /// All red cases of the last run (`None`: unknown).
        cases_red: Option<u64>,
        /// Red cases that are not in `cases` (left out by the export or by the hub).
        cases_omitted: Option<u64>,
        cases: Vec<RedCase>,
    },
}

/// Why the folder is not read (the words of the page; no path in them).
mod why {
    pub const MISSING: &str = "the export folder has no testing-export.json";
    pub const TOO_BIG: &str = "a document of the export is bigger than the hub reads";
    pub const UNREADABLE: &str = "the export cannot be read";
    pub const NOT_JSON: &str = "a document of the export is not JSON";
    pub const NOT_AN_EXPORT: &str = "testing-export.json is not a manifest of testing-export";
    pub const TOO_NEW: &str = "the export is of a newer schema than this hub reads";
    pub const NO_FLEET: &str = "the manifest does not list fleet.json";
    pub const SIZE: &str =
        "fleet.json is not the size the manifest says (an export in the middle of a write?)";
    pub const NOT_A_FLEET: &str = "fleet.json is not a fleet of the export form";
    pub const CLASSES: &str = "fleet.json was made without asking the data classes";
    pub const NO_REPO: &str = "the export has no document for this repository";
    pub const REPO_SIZE: &str =
        "the document of the repository is not the size the manifest says (an export in the middle of a write?)";
    pub const NOT_A_REPO: &str = "the document of the repository is not one of the export form";
}

/// The monitor of a hub: the folder, or none.
#[derive(Debug, Clone, Default)]
pub struct Monitor {
    dir: Option<PathBuf>,
}

impl Monitor {
    #[must_use]
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self { dir }
    }

    /// Read the folder now (a few small files; the page asks when it shows the monitor).
    #[must_use]
    pub fn read(&self) -> Reading {
        let Some(dir) = &self.dir else {
            return Reading::NotConfigured;
        };
        match read_dir(dir) {
            Ok(ready) => ready,
            Err(problem) => Reading::Problem { problem },
        }
    }

    /// The red cases of the repository `key` of the fleet, read now.
    #[must_use]
    pub fn cases(&self, key: &str) -> CasesReading {
        let Some(dir) = &self.dir else {
            return CasesReading::NotConfigured;
        };
        match read_cases(dir, key) {
            Ok(ready) => ready,
            Err(problem) => CasesReading::Problem { problem },
        }
    }

    /// A run a page asks for, taken only when the export, read now, has it: `key` a repository of the fleet, and
    /// `file`, if given, the file of a red case of its last run (`repos/<key>.json`, read as [`Monitor::cases`]
    /// reads it). Both must also have the form `testing-desktop open --run` takes; it checks them again.
    ///
    /// # Errors
    ///
    /// [`RunRefused`]: nothing may be started.
    pub fn run_ask(&self, key: &str, file: Option<&str>) -> Result<RunAsk, RunRefused> {
        if !is_run_key(key) {
            return Err(RunRefused::UnknownRepo);
        }
        if file.is_some_and(|f| !is_run_file(f)) {
            return Err(RunRefused::UnknownFile);
        }
        match self.read() {
            Reading::Ready { repos, .. } if repos.iter().any(|r| r.key == key) => {}
            Reading::NotConfigured => return Err(RunRefused::NoExport),
            _ => return Err(RunRefused::UnknownRepo),
        }
        if let Some(file) = file {
            let CasesReading::Ready { cases, .. } = self.cases(key) else {
                return Err(RunRefused::UnknownFile);
            };
            if !cases.iter().any(|c| c.file == file) {
                return Err(RunRefused::UnknownFile);
            }
        }
        Ok(RunAsk {
            key: key.to_owned(),
            file: file.map(str::to_owned),
        })
    }
}

/// A run of testing-desktop the export has: only [`Monitor::run_ask`] makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunAsk {
    key: String,
    file: Option<String>,
}

impl RunAsk {
    /// The key of the repository (`<name>-<12 hex digits>`).
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// The spec file of a red case, as the export names it (testing.nvim takes it as a part of the file name).
    #[must_use]
    pub fn file(&self) -> Option<&str> {
        self.file.as_deref()
    }
}

/// Why a run is not taken (fixed words; nothing of the request in them).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunRefused {
    /// No export folder is named.
    NoExport,
    /// The key is no repository of the export as it is now (or not of the form a run takes).
    UnknownRepo,
    /// The file is no red case of that repository's last run (or not of the form a run takes).
    UnknownFile,
}

/// The longest file part `testing-desktop open --run … --file` takes.
const MAX_RUN_FILE: usize = 100;
/// The longest key it takes.
const MAX_RUN_KEY: usize = 140;

/// A key `testing-desktop open --run` takes (its `engine::is_repo_key`): `<name>-<12 hex digits>`, the name of
/// letters, digits, `_`, `.` and `-`, and not `.` or `..`.
#[must_use]
pub fn is_run_key(key: &str) -> bool {
    let Some((name, hash)) = key.rsplit_once('-') else {
        return false;
    };
    key.len() <= MAX_RUN_KEY
        && !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
        && name != "."
        && name != ".."
        && hash.len() == 12
        && hash.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A file part `testing-desktop open --run … --file` takes (its `launch::is_file_text`): letters, digits,
/// `_ - . /`, not starting with `- . /`, no `..`, at most 100 characters.
#[must_use]
pub fn is_run_file(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= MAX_RUN_FILE
        && !text.starts_with(['-', '.', '/'])
        && !text.contains("..")
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-' | b'/'))
}

/// A key of the export: `<name>-<hex>`, letters, digits, `.`, `_` and `-`, not starting with a dot. Anything else
/// is no file name of `repos/` and is never joined to a path.
fn plain_key(key: &str) -> bool {
    (1..=MAX_KEY).contains(&key.len())
        && !key.starts_with('.')
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn read_cases(dir: &Path, key: &str) -> Result<CasesReading, &'static str> {
    if !plain_key(key) {
        return Err(why::NO_REPO);
    }
    let (text, _) = read_text(&dir.join(MANIFEST))?;
    let manifest: Value = serde_json::from_str(&text).map_err(|_| why::NOT_JSON)?;
    check_head(&manifest, "manifest", why::NOT_AN_EXPORT)?;
    let path = format!("repos/{key}.json");
    let listed = manifest
        .get("files")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|f| f.get("path").and_then(Value::as_str) == Some(path.as_str()))
        .ok_or(why::NO_REPO)?;
    let (text, size) = match read_text(&dir.join("repos").join(format!("{key}.json"))) {
        Err(problem) if problem == why::MISSING => return Err(why::NO_REPO),
        other => other?,
    };
    if listed.get("bytes").and_then(Value::as_u64) != Some(size) {
        return Err(why::REPO_SIZE);
    }
    let doc: Value = serde_json::from_str(&text).map_err(|_| why::NOT_JSON)?;
    check_head(&doc, "repo", why::NOT_A_REPO)?;
    if doc.get("form").and_then(Value::as_str) != Some("export")
        || doc.pointer("/repo/key").and_then(Value::as_str) != Some(key)
    {
        return Err(why::NOT_A_REPO);
    }
    let local_read = doc.get("local_read").and_then(Value::as_bool) != Some(false);
    let all: Vec<RedCase> = doc
        .get("cases")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(red_case)
        .collect();
    let dropped = all.len().saturating_sub(MAX_CASES) as u64;
    let mut cases: Vec<RedCase> = all.into_iter().take(MAX_CASES).collect();
    // By file and line, as a person goes through them.
    cases.sort_by(|a, b| a.file.cmp(&b.file).then_with(|| a.line.cmp(&b.line)));
    // Without a local read the counts are unknown, whatever integers the document holds (the contract).
    let (cases_red, cases_omitted) = if local_read {
        (
            count(doc.get("cases_red")),
            count(doc.get("cases_omitted")).map(|n| n + dropped),
        )
    } else {
        (None, None)
    };
    Ok(CasesReading::Ready {
        key: key.to_owned(),
        local_read,
        cases_red,
        cases_omitted,
        cases: if local_read { cases } else { Vec::new() },
    })
}

/// A text of the document cut to `max` characters, without control characters; `keep_lines` keeps line
/// breaks and tabs (a failure text), else they go too.
fn cut(value: Option<&Value>, max: usize, keep_lines: bool) -> Option<String> {
    let raw = value?.as_str()?;
    let clean: String = raw
        .chars()
        .filter(|c| !c.is_control() || (keep_lines && matches!(c, '\n' | '\t')))
        .take(max)
        .collect();
    (!clean.is_empty()).then_some(clean)
}

fn red_word(word: &str) -> Option<&'static str> {
    match word {
        "fail" => Some("fail"),
        "error" => Some("error"),
        "timeout" => Some("timeout"),
        "crash" => Some("crash"),
        "xpass" => Some("xpass"),
        _ => None,
    }
}

fn red_case(value: &Value) -> Option<RedCase> {
    let status = red_word(value.get("status")?.as_str()?)?;
    let file = cut(value.get("file"), MAX_LABEL, false)?;
    Some(RedCase {
        runnable: is_run_file(&file),
        file,
        line: count(value.get("line")).filter(|n| *n > 0),
        status,
        name: cut(value.get("name"), MAX_LABEL, false).unwrap_or_default(),
        describe: value
            .get("describe")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|d| cut(Some(d), MAX_LABEL, false))
            .take(MAX_DESCRIBE)
            .collect(),
        message: cut(value.get("message"), MAX_TEXT, true),
        expected: cut(value.get("expected"), MAX_TEXT, true),
        actual: cut(value.get("actual"), MAX_TEXT, true),
        flaky: value.get("flaky").and_then(Value::as_bool) == Some(true),
    })
}

/// The text of a file no bigger than [`MAX_BYTES`]; `size` is what the file says.
fn read_text(path: &Path) -> Result<(String, u64), &'static str> {
    let meta = match std::fs::metadata(path) {
        Ok(meta) if meta.is_file() => meta,
        Ok(_) => return Err(why::UNREADABLE),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(why::MISSING),
        Err(_) => return Err(why::UNREADABLE),
    };
    if meta.len() > MAX_BYTES {
        return Err(why::TOO_BIG);
    }
    // The file may have grown since the look at it: read no more than the limit plus one byte.
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(MAX_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|_| why::UNREADABLE)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(why::TOO_BIG);
    }
    let size = bytes.len() as u64;
    let text = String::from_utf8(bytes).map_err(|_| why::NOT_JSON)?;
    Ok((text, size))
}

/// The major of `testing-export/<n>`.
fn major_of(doc: &Value) -> Option<u64> {
    let schema = doc.get("schema")?.as_str()?;
    let digits = schema.strip_prefix("testing-export/")?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// A document of the contract: the schema is ours and not too new, the kind is the one asked for.
fn check_head(doc: &Value, kind: &str, not_it: &'static str) -> Result<(), &'static str> {
    let major = major_of(doc).ok_or(not_it)?;
    if major > MAJOR {
        return Err(why::TOO_NEW);
    }
    if doc.get("kind").and_then(Value::as_str) != Some(kind) {
        return Err(not_it);
    }
    Ok(())
}

fn read_dir(dir: &Path) -> Result<Reading, &'static str> {
    let (text, _) = read_text(&dir.join(MANIFEST))?;
    let manifest: Value = serde_json::from_str(&text).map_err(|_| why::NOT_JSON)?;
    check_head(&manifest, "manifest", why::NOT_AN_EXPORT)?;
    let listed = manifest
        .get("files")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|f| f.get("path").and_then(Value::as_str) == Some(FLEET))
        .ok_or(why::NO_FLEET)?;

    let (text, size) = read_text(&dir.join(FLEET))?;
    // The manifest is written last: a fleet of another size is one that is not the exported one.
    if listed.get("bytes").and_then(Value::as_u64) != Some(size) {
        return Err(why::SIZE);
    }
    let fleet: Value = serde_json::from_str(&text).map_err(|_| why::NOT_JSON)?;
    check_head(&fleet, "fleet", why::NOT_A_FLEET)?;
    if fleet.get("form").and_then(Value::as_str) != Some("export") {
        return Err(why::NOT_A_FLEET);
    }
    // An export that did not ask the data classes may hold what must not leave the machine.
    if fleet.pointer("/classes/checked").and_then(Value::as_bool) != Some(true) {
        return Err(why::CLASSES);
    }
    let local_read = fleet.get("local_read").and_then(Value::as_bool) != Some(false);
    let kept_told = local_read && has_capability(&fleet, "ci_commit");
    let mut seen = HashSet::new();
    let mut repos: Vec<RepoLight> = fleet
        .get("repos")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|r| row(r, kept_told))
        // The page keys its rows by the key: a repeated one (a clone twice, a hand-made file) is shown once.
        .filter(|r| seen.insert(r.key.clone()))
        .take(MAX_ROWS)
        .collect();
    // Red first, then by name: what needs a look is on top.
    repos.sort_by(|a, b| a.light.cmp(&b.light).then_with(|| a.name.cmp(&b.name)));
    Ok(Reading::Ready {
        generated_at: stamp(fleet.get("generated_at")),
        local_read,
        repos,
    })
}

/// Whether the engine of the document says it writes `name`.
fn has_capability(doc: &Value, name: &str) -> bool {
    doc.get("capabilities")
        .and_then(Value::as_array)
        .is_some_and(|all| all.iter().any(|c| c.as_str() == Some(name)))
}

/// A UTC time as the contract writes it, or nothing.
fn stamp(value: Option<&Value>) -> Option<String> {
    let text = value?.as_str()?;
    let b = text.as_bytes();
    let shape = b.len() == 20
        && b[19] == b'Z'
        && b[4] == b'-'
        && b[7] == b'-'
        && b[10] == b'T'
        && b[13] == b':'
        && b[16] == b':'
        && b[..19]
            .iter()
            .enumerate()
            .all(|(i, c)| matches!(i, 4 | 7 | 10 | 13 | 16) || c.is_ascii_digit());
    shape.then(|| text.to_owned())
}

/// A name or key of the document, cut and cleaned (a person's own file, but still data).
fn text(value: Option<&Value>) -> Option<String> {
    let raw = value?.as_str()?;
    let clean: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect();
    (!clean.is_empty()).then_some(clean)
}

/// A count of the document: an integer, else unknown.
fn count(value: Option<&Value>) -> Option<u64> {
    value?.as_u64()
}

fn local_word(word: &str) -> Option<&'static str> {
    match word {
        "green" => Some("green"),
        "green-partial" => Some("green_partial"),
        "red" => Some("red"),
        _ => None,
    }
}

fn ci_local_word(word: &str) -> Option<&'static str> {
    match word {
        "error" => Some("error"),
        "infra" => Some("infra"),
        other => local_word(other),
    }
}

fn commit_word(word: &str) -> Option<&'static str> {
    match word {
        "clean" => Some("clean"),
        "flaky" => Some("flaky"),
        "known-red" => Some("known_red"),
        "regression" => Some("regression"),
        "unclassified" => Some("unclassified"),
        "docs-only" => Some("docs_only"),
        "empty" => Some("empty"),
        "nothing-affected" => Some("nothing_affected"),
        _ => None,
    }
}

fn origin_word(value: &Value) -> Option<&'static str> {
    match value.get("origin")?.as_str()? {
        "snapshot" => Some("snapshot"),
        "wsl" => Some("wsl"),
        _ => None,
    }
}

fn system_word(value: &Value) -> Option<&'static str> {
    match value.get("system")?.as_str()? {
        "windows" => Some("windows"),
        "linux" => Some("linux"),
        "macos" => Some("macos"),
        _ => None,
    }
}

/// A field of the capability `ci_commit`: `told` says whether the export has it at all. A row without the field, or
/// with a value `read` cannot take, is unknown, never "none".
fn kept<T>(told: bool, value: Option<&Value>, read: fn(&Value) -> Option<T>) -> Kept<T> {
    match value {
        Some(Value::Null) if told => Kept::None,
        Some(doc) if told => read(doc).map_or(Kept::Unknown, Kept::Kept),
        _ => Kept::Unknown,
    }
}

fn commit_check(value: &Value) -> Option<CommitCheck> {
    Some(CommitCheck {
        verdict: commit_word(value.get("verdict")?.as_str()?)?,
        // Only a result that says it is a full one is taken for one.
        quick: value.get("quick").and_then(Value::as_bool) != Some(false),
        origin: origin_word(value),
        system: system_word(value),
        time: stamp(value.get("time")),
    })
}

fn tree_proof(value: &Value) -> Option<TreeProof> {
    // A proof is one of a tree: without its hash the document proves nothing.
    let tree = value.get("tree")?.as_str()?;
    if tree.is_empty() || !tree.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(TreeProof {
        origin: origin_word(value),
        system: system_word(value),
        time: stamp(value.get("time")),
    })
}

/// The states of `ci_remote` (the contract's list).
fn remote_word(word: &str) -> &'static str {
    match word {
        "failure" => "failure",
        "rejected" => "rejected",
        "cancelled" => "cancelled",
        "waiting_runner" => "waiting_runner",
        "queued" => "queued",
        "running" => "running",
        "success" => "success",
        "skipped" => "skipped",
        "no_run" => "no_run",
        "no_github" => "no_github",
        _ => "unknown",
    }
}

/// The light of one source; `None`: the source says nothing about how the repository stands.
fn local_light(word: &str, stale: Option<u64>) -> Light {
    match word {
        "red" => Light::Red,
        "green_partial" => Light::Amber,
        "green" if stale.is_some_and(|n| n > 0) => Light::Amber,
        _ => Light::Green,
    }
}

/// What one pipeline says, and when it said it.
struct Claim<'a> {
    light: Light,
    /// `None`: not known, a state that lasts until now (a run under way), or a red hosted run, which only another
    /// hosted run clears. Such a claim is never outdated.
    time: Option<&'a str>,
}

fn ci_local_light(word: &str) -> Light {
    match word {
        "red" => Light::Red,
        "green" => Light::Green,
        _ => Light::Amber,
    }
}

fn commit_light(check: &CommitCheck) -> Option<Light> {
    match check.verdict {
        "regression" => Some(Light::Red),
        // Good news, but no proof: see `pipelines_light`.
        "clean" if check.quick => None,
        "clean" => Some(Light::Green),
        "flaky" | "known_red" | "unclassified" => Some(Light::Amber),
        // Nothing ran: nothing to say.
        _ => None,
    }
}

fn remote_light(word: &str) -> Option<Light> {
    match word {
        "failure" | "rejected" => Some(Light::Red),
        "success" => Some(Light::Green),
        "cancelled" | "unknown" | "waiting_runner" | "queued" | "running" => Some(Light::Amber),
        // No run, no GitHub, skipped: nothing to say.
        _ => None,
    }
}

/// The light of the pipelines together, when they disagree.
///
/// The youngest wins, but only a complete green result makes an older one outdated: a green pipeline, a clean full
/// check of a commit, the proof of a tree, a hosted run that succeeded. Of what is left the worst counts. So a later
/// red shows at once, a later full green clears an older red, and nothing less clears it: not a quick check, not
/// a partial run, not one that found only known failures. A claim without a time is never outdated and outdates nothing.
///
/// A red hosted run is such a claim (Stefan's decision of 2026-12-22): it may be red on a system the local run was not
/// on. The export holds the latest hosted run only, so the next one that succeeds takes its place by itself.
fn pipelines_light(claims: &[Claim]) -> Option<Light> {
    let green = claims
        .iter()
        .filter(|c| c.light == Light::Green)
        .filter_map(|c| c.time)
        .max();
    claims
        .iter()
        // The times are UTC of one fixed form (`stamp`), so their order as text is their order in time.
        .filter(|c| !matches!((c.time, green), (Some(at), Some(green)) if at < green))
        .map(|c| c.light)
        .min()
}

/// The time of a hosted run that ended; one under way has none.
fn remote_time(value: &Value, word: &str) -> Option<String> {
    if !matches!(word, "success" | "failure" | "rejected" | "cancelled") {
        return None;
    }
    stamp(value.pointer("/run/updated_at")).or_else(|| stamp(value.pointer("/run/created_at")))
}

/// A row of the fleet; `kept_told`: the export says what is kept of `ci commit` (capability `ci_commit`).
fn row(value: &Value, kept_told: bool) -> Option<RepoLight> {
    let key = text(value.get("key"))?;
    let name = text(value.get("name"))?;
    let local_doc = value.get("local").filter(|l| l.is_object());
    let word = local_doc
        .and_then(|l| l.get("verdict"))
        .and_then(Value::as_str)
        .and_then(local_word);
    let stale = local_doc.and_then(|l| count(l.get("stale")));
    let ci_local_doc = value.get("ci_local").filter(|c| c.is_object());
    let ci_local = ci_local_doc
        .and_then(|c| c.get("verdict"))
        .and_then(Value::as_str)
        .and_then(ci_local_word)
        // A green run of only a part of the pipeline is no green pipeline.
        .map(|w| {
            let partial = ci_local_doc
                .and_then(|c| c.get("partial"))
                .and_then(Value::as_bool);
            if w == "green" && partial == Some(true) {
                "green_partial"
            } else {
                w
            }
        });
    let ci_local_time = ci_local.and_then(|_| stamp(ci_local_doc?.get("time")));
    let ci_commit = kept(kept_told, value.get("ci_commit"), commit_check);
    let ci_proof = kept(kept_told, value.get("ci_proof"), tree_proof);
    let ci_remote_doc = value.get("ci_remote").filter(|c| c.is_object());
    let ci_remote =
        ci_remote_doc.map(|c| remote_word(c.get("state").and_then(Value::as_str).unwrap_or("")));
    let ci_remote_time = ci_remote.and_then(|w| remote_time(ci_remote_doc?, w));

    let claims: Vec<Claim> = [
        ci_local.map(|w| (ci_local_light(w), &ci_local_time)),
        ci_commit
            .get()
            .and_then(|c| Some((commit_light(c)?, &c.time))),
        ci_proof.get().map(|p| (Light::Green, &p.time)),
        ci_remote.and_then(remote_light).map(|l| {
            (
                l,
                if l == Light::Red {
                    &None
                } else {
                    &ci_remote_time
                },
            )
        }),
    ]
    .into_iter()
    .flatten()
    .map(|(light, time)| Claim {
        light,
        time: time.as_deref(),
    })
    .collect();
    let light = [
        word.map(|w| local_light(w, stale)),
        pipelines_light(&claims),
    ]
    .into_iter()
    .flatten()
    .min()
    // A clean quick check alone: something is known, but nothing is proven.
    .or_else(|| {
        ci_commit
            .get()
            .filter(|c| c.quick && c.verdict == "clean")
            .map(|_| Light::Amber)
    })
    .unwrap_or(Light::Unknown);
    Some(RepoLight {
        name,
        light,
        local: word,
        fail: value.get("counts").and_then(|c| count(c.get("fail"))),
        stale,
        ci_local,
        ci_local_time,
        ci_commit,
        ci_proof,
        ci_remote,
        ci_remote_time,
        ts: local_doc.and_then(|l| stamp(l.get("ts"))),
        runnable: is_run_key(&key),
        key,
    })
}

#[cfg(test)]
mod tests {
    use appkit_scratch::Scratch;
    use serde_json::json;

    use super::*;

    fn manifest(bytes: usize) -> String {
        json!({
            "schema": "testing-export/1", "kind": "manifest", "form": "export",
            "files": [{ "path": "fleet.json", "sha256": "0".repeat(64), "bytes": bytes }]
        })
        .to_string()
    }

    fn fleet(rows: Value) -> String {
        json!({
            "schema": "testing-export/1", "kind": "fleet", "form": "export",
            "generated_at": "2026-11-01T10:00:00Z",
            "classes": { "checked": true, "problem": null },
            "repos": rows
        })
        .to_string()
    }

    /// A folder with a fleet and the manifest that lists it with its real size.
    fn folder(fleet_text: &str) -> Scratch {
        let dir = Scratch::new("hub-monitor");
        std::fs::write(dir.path().join(FLEET), fleet_text).unwrap();
        std::fs::write(dir.path().join(MANIFEST), manifest(fleet_text.len())).unwrap();
        dir
    }

    fn read(dir: &Scratch) -> Result<Reading, &'static str> {
        read_dir(dir.path())
    }

    fn ready(reading: Reading) -> Vec<RepoLight> {
        match reading {
            Reading::Ready { repos, .. } => repos,
            other => panic!("not ready: {other:?}"),
        }
    }

    fn one(row: Value) -> RepoLight {
        let dir = folder(&fleet(json!([row])));
        ready(read(&dir).unwrap()).remove(0)
    }

    fn named(extra: Value) -> Value {
        let mut base = json!({ "key": "a-0123456789ab", "name": "a" });
        base.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        base
    }

    #[test]
    fn no_folder_is_not_configured() {
        assert_eq!(Monitor::new(None).read(), Reading::NotConfigured);
    }

    #[test]
    fn a_green_repository_is_green_and_a_red_case_makes_it_red() {
        let green = one(named(json!({
            "local": { "verdict": "green", "stale": 0, "ts": "2026-11-01T09:00:00Z" },
            "counts": { "fail": 0, "flaky": 0 }
        })));
        assert_eq!(green.light, Light::Green);
        assert_eq!(green.ts.as_deref(), Some("2026-11-01T09:00:00Z"));
        let red = one(named(json!({
            "local": { "verdict": "red", "stale": 0 },
            "counts": { "fail": 3, "flaky": 0 }
        })));
        assert_eq!((red.light, red.fail), (Light::Red, Some(3)));
    }

    #[test]
    fn the_worst_source_wins() {
        let r = one(named(json!({
            "local": { "verdict": "green" },
            "ci_remote": { "state": "failure" }
        })));
        assert_eq!(
            (r.light, r.local, r.ci_remote),
            (Light::Red, Some("green"), Some("failure"))
        );
        let amber = one(named(json!({
            "local": { "verdict": "green" },
            "ci_remote": { "state": "running" }
        })));
        assert_eq!(amber.light, Light::Amber);
        let ci = one(named(json!({ "ci_local": { "verdict": "infra" } })));
        assert_eq!((ci.light, ci.ci_local), (Light::Amber, Some("infra")));
    }

    /// A row of an export that has the capability `ci_commit`.
    fn told(extra: Value) -> RepoLight {
        let text = fleet(json!([named(extra)])).replace(
            r#""kind":"fleet""#,
            r#""kind":"fleet","capabilities":["ci_commit","fleet"]"#,
        );
        ready(read(&folder(&text)).unwrap()).remove(0)
    }

    fn check(verdict: &str, quick: bool, time: &str) -> Value {
        json!({ "verdict": verdict, "sha": "a1", "base": null, "quick": quick, "profile": "full",
            "origin": "wsl", "system": "linux", "time": time })
    }

    fn proof(time: &str) -> Value {
        json!({ "tree": "b2", "commit": "a1", "profile": "full", "origin": "snapshot", "system": "windows", "time": time })
    }

    fn hosted(state: &str, time: &str) -> Value {
        json!({ "state": state, "run": { "created_at": "2026-11-01T00:00:00Z", "updated_at": time } })
    }

    const T1: &str = "2026-11-01T08:00:00Z";
    const T2: &str = "2026-11-01T09:00:00Z";

    #[test]
    fn a_kept_check_and_a_proof_come_with_where_and_when() {
        let r = told(json!({ "ci_commit": check("clean", true, T1), "ci_proof": proof(T2) }));
        assert_eq!(
            r.ci_commit,
            Kept::Kept(CommitCheck {
                verdict: "clean",
                quick: true,
                origin: Some("wsl"),
                system: Some("linux"),
                time: Some(T1.to_owned())
            })
        );
        assert_eq!(
            r.ci_proof,
            Kept::Kept(TreeProof {
                origin: Some("snapshot"),
                system: Some("windows"),
                time: Some(T2.to_owned())
            })
        );
        // The words the page reads.
        let page = serde_json::to_value(&r).unwrap();
        assert_eq!(page["ci_commit"]["state"], "kept");
        assert_eq!(page["ci_commit"]["verdict"], "clean");
        assert_eq!(page["ci_proof"]["state"], "kept");
    }

    #[test]
    fn an_export_that_does_not_tell_the_checks_is_unknown_and_not_none() {
        let both = json!({ "ci_commit": check("regression", false, T1), "ci_proof": proof(T2) });
        // Without the capability: unknown, whether the row has the field, has null or has none.
        for extra in [
            json!({}),
            json!({ "ci_commit": null, "ci_proof": null }),
            both.clone(),
        ] {
            let r = one(named(extra));
            assert_eq!(
                (&r.ci_commit, &r.ci_proof),
                (&Kept::Unknown, &Kept::Unknown)
            );
            assert_eq!(r.light, Light::Unknown);
        }
        // With it: null is "none", a row without the field is still unknown.
        let none = told(json!({ "ci_commit": null, "ci_proof": null }));
        assert_eq!((none.ci_commit, none.ci_proof), (Kept::None, Kept::None));
        assert_eq!(told(json!({})).ci_commit, Kept::Unknown);
        // Without a local read every one of them is unknown.
        let text = fleet(json!([named(both)])).replace(
            r#""kind":"fleet""#,
            r#""kind":"fleet","local_read":false,"capabilities":["ci_commit"]"#,
        );
        let r = ready(read(&folder(&text)).unwrap()).remove(0);
        assert_eq!((r.ci_commit, r.ci_proof), (Kept::Unknown, Kept::Unknown));
    }

    #[test]
    fn a_check_or_proof_the_hub_cannot_read_is_unknown_and_no_foreign_word_passes() {
        let r = told(json!({
            "ci_commit": { "verdict": "<script>", "quick": false, "time": T1 },
            "ci_proof": { "tree": "<script>", "time": T1 }
        }));
        assert_eq!(
            (&r.ci_commit, &r.ci_proof),
            (&Kept::Unknown, &Kept::Unknown)
        );
        assert_eq!(r.light, Light::Unknown);
        let odd = told(json!({ "ci_commit": {
            "verdict": "clean", "origin": "<b>", "system": "<b>", "time": "<b>" } }));
        assert_eq!(
            odd.ci_commit,
            Kept::Kept(CommitCheck {
                verdict: "clean",
                quick: true,
                origin: None,
                system: None,
                time: None
            }),
            "a check that does not say it is a full one is no proof"
        );
    }

    #[test]
    fn a_later_complete_green_outdates_a_red_and_a_later_red_shows_at_once() {
        let red_run = json!({ "verdict": "red", "time": T1 });
        for later in [
            json!({ "ci_commit": check("clean", false, T2) }),
            json!({ "ci_proof": proof(T2) }),
            json!({ "ci_remote": hosted("success", T2) }),
        ] {
            let mut row = later.clone();
            row["ci_local"] = red_run.clone();
            assert_eq!(told(row).light, Light::Green, "{later}");
        }
        for later in [
            json!({ "ci_commit": check("regression", false, T2) }),
            json!({ "ci_commit": check("regression", true, T2) }),
            json!({ "ci_remote": hosted("failure", T2) }),
            json!({ "ci_local": { "verdict": "red", "time": T2 } }),
        ] {
            let mut row = later.clone();
            row["ci_proof"] = proof(T1);
            assert_eq!(told(row).light, Light::Red, "{later}");
        }
    }

    #[test]
    fn a_quick_check_never_hides_a_later_proof_or_a_full_red() {
        // Older than the proof: the proof stands.
        for verdict in ["clean", "regression", "unclassified"] {
            let r = told(json!({ "ci_commit": check(verdict, true, T1), "ci_proof": proof(T2) }));
            assert_eq!(r.light, Light::Green, "{verdict}");
        }
        // Later than a red: the red stands, whoever said it.
        for red in [
            json!({ "ci_local": { "verdict": "red", "time": T1 } }),
            json!({ "ci_remote": hosted("failure", T1) }),
        ] {
            let mut row = red.clone();
            row["ci_commit"] = check("clean", true, T2);
            assert_eq!(told(row).light, Light::Red, "{red}");
        }
        // Later than a proof it takes nothing away; alone it is a reason to look, never green.
        let after = told(json!({ "ci_commit": check("clean", true, T2), "ci_proof": proof(T1) }));
        assert_eq!(after.light, Light::Green);
        assert_eq!(
            told(json!({ "ci_commit": check("clean", true, T2) })).light,
            Light::Amber
        );
    }

    #[test]
    fn less_than_a_complete_green_does_not_clear_a_red() {
        let red = json!({ "verdict": "red", "time": T1 });
        for verdict in [
            "flaky",
            "known-red",
            "unclassified",
            "docs-only",
            "empty",
            "nothing-affected",
        ] {
            let r = told(json!({ "ci_local": red, "ci_commit": check(verdict, false, T2) }));
            assert_eq!(r.light, Light::Red, "{verdict}");
        }
        for local in [
            json!({ "verdict": "green-partial", "time": T2 }),
            json!({ "verdict": "green", "partial": true, "time": T2 }),
            json!({ "verdict": "infra", "time": T2 }),
        ] {
            let r = told(json!({ "ci_remote": hosted("failure", T1), "ci_local": local }));
            assert_eq!(r.light, Light::Red, "{local}");
        }
        // What ran nothing says nothing.
        assert_eq!(
            told(json!({ "ci_commit": check("docs-only", false, T1) })).light,
            Light::Unknown
        );
    }

    #[test]
    fn only_a_hosted_run_clears_a_red_hosted_run() {
        // Red on Windows there, proven on Linux here: nothing local says that the hosted run would pass now.
        for local in [
            json!({ "ci_local": { "verdict": "green", "time": T2 } }),
            json!({ "ci_commit": check("clean", false, T2) }),
            json!({ "ci_proof": proof(T2) }),
        ] {
            for state in ["failure", "rejected"] {
                let mut row = local.clone();
                row["ci_remote"] = hosted(state, T1);
                let r = told(row);
                assert_eq!(r.light, Light::Red, "{state} {local}");
                assert_eq!(
                    r.ci_remote_time.as_deref(),
                    Some(T1),
                    "the page still says when"
                );
            }
            // The next hosted run stands in its place; one that was only cancelled is outdated as before.
            for state in ["success", "cancelled"] {
                let mut row = local.clone();
                row["ci_remote"] = hosted(state, T1);
                assert_eq!(told(row).light, Light::Green, "{state} {local}");
            }
        }
    }

    #[test]
    fn what_has_no_time_or_still_runs_is_never_outdated() {
        let untimed = told(json!({ "ci_local": { "verdict": "red" }, "ci_proof": proof(T2) }));
        assert_eq!(untimed.light, Light::Red);
        let running = told(json!({ "ci_remote": hosted("running", T1), "ci_proof": proof(T2) }));
        assert_eq!(
            (running.light, running.ci_remote_time),
            (Light::Amber, None)
        );
        let same =
            told(json!({ "ci_local": { "verdict": "red", "time": T2 }, "ci_proof": proof(T2) }));
        assert_eq!(
            same.light,
            Light::Red,
            "at the same second the worst counts"
        );
        // The last local result is its own source: a red case there stays red.
        let local = told(json!({ "local": { "verdict": "red", "ts": T1 }, "ci_proof": proof(T2) }));
        assert_eq!(local.light, Light::Red);
    }

    /// `fleet.json` of the golden export of testing.nvim (`TESTS/golden/testing-export-1`), kept here so that the
    /// contract is tested on every machine; next to a checkout of testing.nvim its own file is read too.
    #[test]
    fn the_golden_fleet_tells_the_check_and_the_proof_of_alpha() {
        let ours = include_str!("../tests/fixtures/testing-export-1/fleet.json").to_owned();
        let theirs = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../testing.nvim/TESTS/golden/testing-export-1/fleet.json"),
        );
        for text in std::iter::once(ours).chain(theirs) {
            let repos = ready(read(&folder(&text)).unwrap());
            let by = |name: &str| repos.iter().find(|r| r.name == name).expect("in the fleet");
            let alpha = by("alpha.nvim");
            assert_eq!(
                alpha.ci_commit,
                Kept::Kept(CommitCheck {
                    verdict: "clean",
                    quick: true,
                    origin: Some("wsl"),
                    system: Some("linux"),
                    time: Some("2026-10-31T09:50:00Z".to_owned())
                })
            );
            assert_eq!(
                alpha.ci_proof,
                Kept::Kept(TreeProof {
                    origin: Some("snapshot"),
                    system: Some("windows"),
                    time: Some("2026-10-31T09:55:00Z".to_owned())
                })
            );
            assert_eq!(alpha.ci_local_time.as_deref(), Some("2026-10-31T10:00:00Z"));
            assert_eq!(
                alpha.ci_remote_time.as_deref(),
                Some("2026-10-31T11:10:00Z")
            );
            assert_eq!(alpha.light, Light::Green);
            for other in ["beta.nvim", "gamma.nvim"] {
                assert_eq!(
                    (&by(other).ci_commit, &by(other).ci_proof),
                    (&Kept::None, &Kept::None)
                );
            }

            // The same fleet of an engine before the capability: unknown, not "none".
            let mut old: Value = serde_json::from_str(&text).unwrap();
            old["capabilities"] = json!(["fleet", "manifest", "repo"]);
            for r in old["repos"].as_array_mut().unwrap() {
                let r = r.as_object_mut().unwrap();
                r.remove("ci_commit");
                r.remove("ci_proof");
            }
            for r in ready(read(&folder(&old.to_string())).unwrap()) {
                assert_eq!(
                    (&r.ci_commit, &r.ci_proof),
                    (&Kept::Unknown, &Kept::Unknown),
                    "{}",
                    r.name
                );
            }
        }
    }

    #[test]
    fn outdated_or_partial_is_amber_and_nothing_is_unknown_never_green() {
        assert_eq!(
            one(named(
                json!({ "local": { "verdict": "green", "stale": 2 } })
            ))
            .light,
            Light::Amber
        );
        assert_eq!(
            one(named(json!({ "local": { "verdict": "green-partial" } }))).light,
            Light::Amber
        );
        let none = one(named(
            json!({ "local": null, "ci_local": null, "ci_remote": null }),
        ));
        assert_eq!(none.light, Light::Unknown);
        assert_eq!((none.local, none.fail, none.stale), (None, None, None));
        // "No run" and "no GitHub" say nothing; they do not make a repository green.
        assert_eq!(
            one(named(json!({ "ci_remote": { "state": "no_run" } }))).light,
            Light::Unknown
        );
    }

    #[test]
    fn a_word_nobody_knows_is_unknown_and_never_reaches_the_page() {
        let r = one(named(json!({
            "local": { "verdict": "<script>" },
            "ci_remote": { "state": "<script>" },
            "ci_local": { "verdict": "evil" }
        })));
        assert_eq!(
            (r.local, r.ci_local, r.ci_remote),
            (None, None, Some("unknown"))
        );
        assert_eq!(
            r.light,
            Light::Amber,
            "an unknown remote state is a reason to look"
        );
    }

    #[test]
    fn red_first_then_by_name() {
        let dir = folder(&fleet(json!([
            { "key": "b-1", "name": "b", "local": { "verdict": "green" } },
            { "key": "a-1", "name": "a", "local": { "verdict": "green" } },
            { "key": "c-1", "name": "c", "local": { "verdict": "red" } },
        ])));
        let names: Vec<_> = ready(read(&dir).unwrap())
            .into_iter()
            .map(|r| r.name)
            .collect();
        assert_eq!(names, ["c", "a", "b"]);
    }

    #[test]
    fn unknown_fields_are_ignored_and_a_row_without_a_name_is_dropped() {
        let dir = folder(&fleet(json!([
            { "key": "a-1", "name": "a", "future": { "x": 1 } },
            { "key": "b-1" },
            { "name": "c" },
            7
        ])));
        assert_eq!(ready(read(&dir).unwrap()).len(), 1);
    }

    #[test]
    fn a_key_that_is_repeated_is_shown_once() {
        let dir = folder(&fleet(json!([
            { "key": "a-1", "name": "a" },
            { "key": "a-1", "name": "a again" },
            { "key": "b-1", "name": "b" },
        ])));
        let names: Vec<_> = ready(read(&dir).unwrap())
            .into_iter()
            .map(|r| r.name)
            .collect();
        assert_eq!(names, ["a", "b"]);
    }

    #[test]
    fn texts_are_cut_and_cleaned() {
        let long = "x".repeat(500);
        let r = one(json!({ "key": "k-1", "name": format!("a\u{7}b\n{long}") }));
        assert!(r.name.starts_with("ab") && r.name.chars().count() == MAX_NAME);
    }

    #[test]
    fn a_missing_folder_or_manifest_says_so_without_a_path() {
        let dir = Scratch::new("hub-monitor-empty");
        assert_eq!(read_dir(dir.path()), Err(why::MISSING));
        let reading = Monitor::new(Some(dir.path().join("absent"))).read();
        assert_eq!(
            reading,
            Reading::Problem {
                problem: why::MISSING
            }
        );
    }

    #[test]
    fn a_higher_schema_is_refused_and_a_lower_minor_is_not() {
        let dir = folder(&fleet(json!([])));
        let newer = manifest(0).replace("testing-export/1", "testing-export/2");
        std::fs::write(dir.path().join(MANIFEST), newer).unwrap();
        assert_eq!(read(&dir), Err(why::TOO_NEW));
        let newer_fleet = fleet(json!([])).replace("testing-export/1", "testing-export/9");
        let dir = folder(&newer_fleet);
        assert_eq!(read(&dir), Err(why::TOO_NEW));
    }

    #[test]
    fn what_is_not_a_manifest_or_a_fleet_of_the_export_form_is_refused() {
        let dir = folder(&fleet(json!([])));
        for bad in [
            "{}",
            "[]",
            r#"{"schema":"other/1","kind":"manifest"}"#,
            r#"{"schema":"testing-export/1","kind":"fleet"}"#,
        ] {
            std::fs::write(dir.path().join(MANIFEST), bad).unwrap();
            assert_eq!(read(&dir), Err(why::NOT_AN_EXPORT), "{bad}");
        }
        std::fs::write(dir.path().join(MANIFEST), "nope").unwrap();
        assert_eq!(read(&dir), Err(why::NOT_JSON));

        let local = fleet(json!([])).replace(r#""form":"export""#, r#""form":"local""#);
        assert_eq!(read(&folder(&local)), Err(why::NOT_A_FLEET));
        let repo = fleet(json!([])).replace(r#""kind":"fleet""#, r#""kind":"repo""#);
        assert_eq!(read(&folder(&repo)), Err(why::NOT_A_FLEET));
    }

    #[test]
    fn a_fleet_made_without_the_data_classes_is_refused() {
        for text in [
            fleet(json!([])).replace(r#""checked":true"#, r#""checked":false"#),
            json!({ "schema": "testing-export/1", "kind": "fleet", "form": "export", "repos": [] })
                .to_string(),
        ] {
            assert_eq!(read(&folder(&text)), Err(why::CLASSES));
        }
    }

    #[test]
    fn a_fleet_of_another_size_than_the_manifest_says_is_refused() {
        let dir = folder(&fleet(json!([])));
        std::fs::write(dir.path().join(MANIFEST), manifest(1)).unwrap();
        assert_eq!(read(&dir), Err(why::SIZE));
        let mut without: Value = serde_json::from_str(&manifest(0)).unwrap();
        without["files"] = json!([{ "path": "other.json", "bytes": 1 }]);
        std::fs::write(dir.path().join(MANIFEST), without.to_string()).unwrap();
        assert_eq!(read(&dir), Err(why::NO_FLEET));
    }

    #[test]
    fn a_document_bigger_than_the_limit_is_not_read() {
        let dir = folder(&fleet(json!([])));
        let big = std::fs::File::create(dir.path().join(FLEET)).unwrap();
        big.set_len(MAX_BYTES + 1).unwrap();
        assert_eq!(read(&dir), Err(why::TOO_BIG));
    }

    #[test]
    fn the_workstation_export_says_the_local_columns_are_unknown() {
        let text = fleet(json!([{ "key": "a-1", "name": "a", "local": null,
            "ci_remote": { "state": "success" } }]))
        .replace(r#""kind":"fleet""#, r#""kind":"fleet","local_read":false"#);
        match read(&folder(&text)).unwrap() {
            Reading::Ready {
                local_read, repos, ..
            } => {
                assert!(!local_read);
                assert_eq!(repos[0].light, Light::Green);
            }
            other => panic!("{other:?}"),
        }
    }

    fn repo_doc(key: &str, cases: Value) -> String {
        json!({
            "schema": "testing-export/1", "kind": "repo", "form": "export", "local_read": true,
            "repo": { "key": key, "name": "a" },
            "cases_red": 2, "cases_omitted": 0,
            "cases": cases
        })
        .to_string()
    }

    /// A folder with one repository document, listed by the manifest with `bytes` (its real size by default).
    fn repo_folder(key: &str, doc: &str, bytes: Option<usize>) -> Scratch {
        let dir = Scratch::new("hub-cases");
        std::fs::create_dir_all(dir.path().join("repos")).unwrap();
        std::fs::write(dir.path().join("repos").join(format!("{key}.json")), doc).unwrap();
        let manifest = json!({
            "schema": "testing-export/1", "kind": "manifest", "form": "export",
            "files": [{ "path": format!("repos/{key}.json"), "sha256": "0".repeat(64), "bytes": bytes.unwrap_or(doc.len()) }]
        });
        std::fs::write(dir.path().join(MANIFEST), manifest.to_string()).unwrap();
        dir
    }

    fn red(file: &str, line: u64, status: &str) -> Value {
        json!({
            "id": format!("{file}::x"), "file": file, "line": line, "status": status, "name": "reads a file",
            "describe": ["parser"], "duration_ms": 4, "flaky": false,
            "message": "expected\n\tb", "expected": "b", "actual": null, "fails": [], "fails_total": null
        })
    }

    fn cases_of(dir: &Scratch, key: &str) -> CasesReading {
        Monitor::new(Some(dir.path().to_path_buf())).cases(key)
    }

    #[test]
    fn the_red_cases_of_a_repository_come_by_file_and_line_with_their_texts() {
        let key = "a-0123456789ab";
        let doc = repo_doc(
            key,
            json!([
                red("b_spec.lua", 3, "timeout"),
                red("a_spec.lua", 9, "fail"),
                red("a_spec.lua", 2, "crash")
            ]),
        );
        let dir = repo_folder(key, &doc, None);
        let CasesReading::Ready {
            cases,
            cases_red,
            cases_omitted,
            local_read,
            ..
        } = cases_of(&dir, key)
        else {
            panic!("not ready");
        };
        assert!(local_read);
        assert_eq!((cases_red, cases_omitted), (Some(2), Some(0)));
        let at: Vec<_> = cases
            .iter()
            .map(|c| (c.file.as_str(), c.line, c.status))
            .collect();
        assert_eq!(
            at,
            [
                ("a_spec.lua", Some(2), "crash"),
                ("a_spec.lua", Some(9), "fail"),
                ("b_spec.lua", Some(3), "timeout")
            ]
        );
        // Line breaks and tabs of a failure text stay, as text.
        assert_eq!(cases[0].message.as_deref(), Some("expected\n\tb"));
        assert_eq!(cases[0].describe, ["parser"]);
    }

    #[test]
    fn a_case_that_is_not_red_or_has_no_file_is_left_out_and_texts_are_cut() {
        let key = "a-0123456789ab";
        let mut long = red("x_spec.lua", 1, "fail");
        long["message"] = json!(format!("a\u{1b}[31m{}", "m".repeat(5000)));
        long["name"] = json!("n\r\u{7}".repeat(200));
        let doc = repo_doc(
            key,
            json!([
                red("p_spec.lua", 1, "pass"),
                red("s_spec.lua", 1, "skip"),
                red("w_spec.lua", 1, "weird"),
                json!({ "status": "fail", "line": 1 }),
                long
            ]),
        );
        let dir = repo_folder(key, &doc, None);
        let CasesReading::Ready { cases, .. } = cases_of(&dir, key) else {
            panic!("not ready")
        };
        assert_eq!(cases.len(), 1);
        let message = cases[0].message.as_deref().unwrap();
        assert_eq!(message.chars().count(), MAX_TEXT);
        assert!(!message.contains('\u{1b}'));
        assert!(!cases[0].name.chars().any(char::is_control));
        assert!(cases[0].name.chars().count() <= MAX_LABEL);
    }

    #[test]
    fn more_cases_than_the_hub_shows_are_counted_as_left_out() {
        let key = "a-0123456789ab";
        let many: Vec<Value> = (1..=(MAX_CASES as u64 + 5))
            .map(|n| red("x_spec.lua", n, "fail"))
            .collect();
        let dir = repo_folder(key, &repo_doc(key, json!(many)), None);
        let CasesReading::Ready {
            cases,
            cases_omitted,
            ..
        } = cases_of(&dir, key)
        else {
            panic!("not ready")
        };
        assert_eq!(cases.len(), MAX_CASES);
        assert_eq!(cases_omitted, Some(5));
    }

    #[test]
    fn only_a_listed_document_of_this_key_and_the_listed_size_is_read() {
        let key = "a-0123456789ab";
        let doc = repo_doc(key, json!([red("x_spec.lua", 1, "fail")]));
        // Another size than the manifest says.
        let dir = repo_folder(key, &doc, Some(doc.len() + 1));
        assert_eq!(
            cases_of(&dir, key),
            CasesReading::Problem {
                problem: why::REPO_SIZE
            }
        );
        // A document of another repository under this name.
        let other = repo_doc("b-0123456789ab", json!([]));
        let dir = repo_folder(key, &other, None);
        assert_eq!(
            cases_of(&dir, key),
            CasesReading::Problem {
                problem: why::NOT_A_REPO
            }
        );
        // A key the manifest does not list, also when the file is there.
        let dir = repo_folder(key, &doc, None);
        std::fs::write(dir.path().join("repos").join("c-0123456789ab.json"), &doc).unwrap();
        assert_eq!(
            cases_of(&dir, "c-0123456789ab"),
            CasesReading::Problem {
                problem: why::NO_REPO
            }
        );
        // No folder named.
        assert_eq!(Monitor::new(None).cases(key), CasesReading::NotConfigured);
    }

    #[test]
    fn a_key_that_is_no_plain_name_is_never_joined_to_a_path() {
        let key = "a-0123456789ab";
        let dir = repo_folder(key, &repo_doc(key, json!([])), None);
        for bad in [
            "",
            "../a-0123456789ab",
            "a/b",
            r"a\b",
            ".hidden",
            "a b",
            "a%2e",
            &"k".repeat(121),
        ] {
            assert_eq!(
                cases_of(&dir, bad),
                CasesReading::Problem {
                    problem: why::NO_REPO
                },
                "{bad:?}"
            );
        }
    }

    /// A manifest made by hand may list a path that leaves `repos/`: the key is checked before any path is made.
    #[test]
    fn a_manifest_that_lists_a_path_out_of_repos_is_not_followed() {
        let key = "../secret";
        let dir = Scratch::new("hub-cases");
        std::fs::create_dir_all(dir.path().join("repos")).unwrap();
        let doc = repo_doc(key, json!([red("x_spec.lua", 1, "fail")]));
        std::fs::write(dir.path().join("secret.json"), &doc).unwrap();
        let manifest = json!({
            "schema": "testing-export/1", "kind": "manifest", "form": "export",
            "files": [{ "path": "repos/../secret.json", "sha256": "0".repeat(64), "bytes": doc.len() }]
        });
        std::fs::write(dir.path().join(MANIFEST), manifest.to_string()).unwrap();
        assert_eq!(
            cases_of(&dir, key),
            CasesReading::Problem {
                problem: why::NO_REPO
            }
        );
    }

    #[test]
    fn a_document_of_another_kind_form_or_schema_is_refused() {
        let key = "a-0123456789ab";
        for (field, value, want) in [
            ("kind", json!("fleet"), why::NOT_A_REPO),
            ("form", json!("local"), why::NOT_A_REPO),
            ("schema", json!("testing-export/2"), why::TOO_NEW),
        ] {
            let mut doc: Value = serde_json::from_str(&repo_doc(key, json!([]))).unwrap();
            doc[field] = value;
            let dir = repo_folder(key, &doc.to_string(), None);
            assert_eq!(
                cases_of(&dir, key),
                CasesReading::Problem { problem: want },
                "{field}"
            );
        }
    }

    #[test]
    fn without_a_local_read_there_are_no_cases_and_the_counts_are_unknown() {
        let key = "a-0123456789ab";
        let mut doc: Value =
            serde_json::from_str(&repo_doc(key, json!([red("x_spec.lua", 1, "fail")]))).unwrap();
        doc["local_read"] = json!(false);
        let dir = repo_folder(key, &doc.to_string(), None);
        assert_eq!(
            cases_of(&dir, key),
            CasesReading::Ready {
                key: key.to_owned(),
                local_read: false,
                cases_red: None,
                cases_omitted: None,
                cases: Vec::new()
            }
        );
    }

    /// The red cases of the golden export: beta has two, by file and line.
    #[test]
    fn the_red_cases_of_the_golden_export_are_read() {
        let golden = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../testing.nvim/TESTS/golden/testing-export-1");
        if !golden.join(MANIFEST).is_file() {
            return;
        }
        let repos = ready(read_dir(&golden).expect("the golden export is readable"));
        let beta = repos.iter().find(|r| r.name == "beta.nvim").expect("beta");
        let CasesReading::Ready { cases, .. } = Monitor::new(Some(golden)).cases(&beta.key) else {
            panic!("not ready");
        };
        assert_eq!(cases.len(), 2);
        assert!(cases.iter().all(|c| !c.file.is_empty()));
    }

    /// The golden export of testing.nvim, if this machine has it next to the hub: the contract as it is written.
    #[test]
    fn the_golden_export_of_testing_nvim_is_read() {
        let golden = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../testing.nvim/TESTS/golden/testing-export-1");
        if !golden.join(MANIFEST).is_file() {
            return;
        }
        // The golden manifest lists a fleet of the size on disk (byte-stable files, see its README).
        let repos = ready(read_dir(&golden).expect("the golden export is readable"));
        assert!(!repos.is_empty());
        assert!(repos
            .iter()
            .all(|r| !r.key.is_empty() && !r.name.is_empty()));
    }

    /// An export with a fleet of the one repository `key` and its document with `cases`, both listed with their sizes.
    fn run_folder(key: &str, cases: Value) -> Scratch {
        let dir = Scratch::new("hub-run-ask");
        let fleet_text = fleet(json!([{ "key": key, "name": "a", "local": { "verdict": "red" } }]));
        let doc = repo_doc(key, cases);
        std::fs::create_dir_all(dir.path().join("repos")).unwrap();
        std::fs::write(dir.path().join(FLEET), &fleet_text).unwrap();
        std::fs::write(dir.path().join("repos").join(format!("{key}.json")), &doc).unwrap();
        let manifest = json!({
            "schema": "testing-export/1", "kind": "manifest", "form": "export",
            "files": [
                { "path": FLEET, "sha256": "0".repeat(64), "bytes": fleet_text.len() },
                { "path": format!("repos/{key}.json"), "sha256": "0".repeat(64), "bytes": doc.len() }
            ]
        });
        std::fs::write(dir.path().join(MANIFEST), manifest.to_string()).unwrap();
        dir
    }

    #[test]
    fn a_run_is_taken_only_for_a_repository_and_a_red_file_of_the_export() {
        let key = "alpha.nvim-0123456789ab";
        let dir = run_folder(
            key,
            json!([
                red("TESTS/core_spec.lua", 3, "fail"),
                red("TESTS/x y_spec.lua", 1, "fail")
            ]),
        );
        let monitor = Monitor::new(Some(dir.path().to_path_buf()));
        let whole = monitor.run_ask(key, None).unwrap();
        assert_eq!((whole.key(), whole.file()), (key, None));
        let one = monitor.run_ask(key, Some("TESTS/core_spec.lua")).unwrap();
        assert_eq!(one.file(), Some("TESTS/core_spec.lua"));
        // A key of the right form that the fleet does not have, and one of another form.
        assert_eq!(
            monitor.run_ask("beta.nvim-0123456789ab", None),
            Err(RunRefused::UnknownRepo)
        );
        for bad in [
            "alpha.nvim",
            "-0123456789ab",
            "a-0123456789aZ",
            "../x-0123456789ab",
            "",
        ] {
            assert_eq!(
                monitor.run_ask(bad, None),
                Err(RunRefused::UnknownRepo),
                "{bad}"
            );
        }
        // A file of the right form that is no red case, a part of a red one, and a red one `open` would refuse.
        for bad in [
            "TESTS/other_spec.lua",
            "core",
            "TESTS/x y_spec.lua",
            "--root",
            "../TESTS/core_spec.lua",
        ] {
            assert_eq!(
                monitor.run_ask(key, Some(bad)),
                Err(RunRefused::UnknownFile),
                "{bad}"
            );
        }
        assert_eq!(
            Monitor::new(None).run_ask(key, None),
            Err(RunRefused::NoExport)
        );
    }

    #[test]
    fn the_page_learns_which_keys_and_files_a_run_can_name() {
        let key = "alpha.nvim-0123456789ab";
        let dir = run_folder(
            key,
            json!([
                red("TESTS/core_spec.lua", 3, "fail"),
                red(r"TESTS\win_spec.lua", 1, "fail")
            ]),
        );
        let monitor = Monitor::new(Some(dir.path().to_path_buf()));
        assert!(ready(monitor.read())[0].runnable);
        let CasesReading::Ready { cases, .. } = monitor.cases(key) else {
            panic!("not ready");
        };
        let runnable: Vec<_> = cases
            .iter()
            .map(|c| (c.file.as_str(), c.runnable))
            .collect();
        assert_eq!(
            runnable,
            [
                ("TESTS/core_spec.lua", true),
                (r"TESTS\win_spec.lua", false)
            ]
        );
        assert!(!one(json!({ "key": "a-1", "name": "a" })).runnable);
    }

    #[test]
    fn the_forms_are_those_of_testing_desktop_open() {
        for ok in [
            "a-0123456789ab",
            "my_x.nvim-ABCDEF012345",
            "a-b-0123456789ab",
        ] {
            assert!(is_run_key(ok), "{ok}");
        }
        for bad in [
            "a-0123456789a",
            "a-0123456789abc",
            ".-0123456789ab",
            "..-0123456789ab",
            "a/b-0123456789ab",
        ] {
            assert!(!is_run_key(bad), "{bad}");
        }
        assert!(!is_run_key(&format!("{}-0123456789ab", "a".repeat(128))));
        for ok in ["core", "TESTS/core_spec.lua", "a-b.c_d"] {
            assert!(is_run_file(ok), "{ok}");
        }
        for bad in ["", "-x", ".x", "/x", "a/../b", "a b", r"a\b", "a;b"] {
            assert!(!is_run_file(bad), "{bad}");
        }
        assert!(is_run_file(&"a".repeat(100)));
        assert!(!is_run_file(&"a".repeat(101)));
    }
}
