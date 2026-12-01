//! Builtin data (§6.4): the lists and tables a builtin reads, as pack data. A pack's
//! `builtins/<name>.yaml` is a map; the built-in packs' files of one name are merged by
//! top-level key (one key per pack: the pack that owns the tool or framework), and a project's
//! `.forge/builtins/<name>.yaml` replaces the keys it gives, whole. The built-in files are
//! listed at build time, so a builtin parses only its own.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{LazyLock, Mutex};

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

/// Where a tool reads its settings, in builtin data (pytest's `config`): a file's INI
/// `section`, or a TOML `table` (dotted); `always`: the file is the tool's config whether or not
/// it has the section. A list of them is in the tool's order: the first that holds is the
/// project's.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfigPlace {
    pub file: String,
    #[serde(default)]
    pub section: Option<String>,
    #[serde(default)]
    pub table: Option<String>,
    #[serde(default)]
    pub always: bool,
}

/// The directory of a pack's builtin data.
pub const DIR: &str = "builtins";

/// A project's builtin data, relative to the repository.
pub const LOCAL_DIR: &str = ".forge/builtins";

/// Every built-in pack's `builtins/<name>.yaml`, by path below `packs/`, in path order.
pub fn builtin_files(name: &str) -> Vec<(String, &'static [u8])> {
    let suffix = format!("{DIR}/{name}.yaml");
    crate::DATA_FILES
        .iter()
        .filter(|p| **p == suffix || p.ends_with(&format!("/{suffix}")))
        .filter_map(|p| crate::builtin_file(p).map(|b| (p.to_string(), b)))
        .collect()
}

/// Every name of built-in builtin data (`builtins/<name>.yaml` in some pack), sorted.
pub fn builtin_names() -> Vec<String> {
    let mut out: Vec<String> = crate::DATA_FILES
        .iter()
        .filter_map(|p| {
            let (dir, file) = p.rsplit_once('/')?;
            (dir == DIR || dir.ends_with(&format!("/{DIR}")))
                .then(|| file.strip_suffix(".yaml"))
                .flatten()
        })
        .map(str::to_owned)
        .collect();
    out.sort();
    out.dedup();
    out
}

fn parse(text: &str, file: &str) -> Result<Map<String, Value>, String> {
    let doc = crate::yaml::parse_strict(text).map_err(|e| format!("{file}: {e}"))?;
    match doc.value {
        Value::Object(m) => Ok(m),
        _ => Err(format!("{file}: builtin data is a map")),
    }
}

/// The built-in packs' data of `name`, merged; a top-level key two packs give is an error.
fn merged_builtin(name: &str) -> Result<Map<String, Value>, String> {
    let mut out = Map::new();
    let mut from: HashMap<String, String> = HashMap::new();
    for (file, bytes) in builtin_files(name) {
        let shown = format!("packs/{file}");
        for (k, v) in parse(&String::from_utf8_lossy(bytes), &shown)? {
            if let Some(other) = from.get(&k) {
                return Err(format!("{shown}: {k} is also {other}'s"));
            }
            from.insert(k.clone(), shown.clone());
            out.insert(k, v);
        }
    }
    Ok(out)
}

/// A built-in data set, merged, or why it does not load.
type Merged = Result<Map<String, Value>, String>;

static BUILTIN: LazyLock<Mutex<HashMap<String, Merged>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// The built-in packs' data of `name` (parsed once per process).
pub fn builtin(name: &str) -> Result<Map<String, Value>, String> {
    let mut cache = BUILTIN.lock().unwrap_or_else(|e| e.into_inner());
    cache
        .entry(name.to_owned())
        .or_insert_with(|| merged_builtin(name))
        .clone()
}

/// The data of `name` for the repository at `repo`: the built-in packs', the keys of its
/// `.forge/builtins/<name>.yaml` replacing theirs.
pub fn of(name: &str, repo: Option<&Path>) -> Result<Map<String, Value>, String> {
    let mut out = builtin(name)?;
    if let Some(repo) = repo {
        let rel = format!("{LOCAL_DIR}/{name}.yaml");
        if let Ok(text) = std::fs::read_to_string(repo.join(&rel)) {
            out.extend(parse(&text, &rel)?);
        }
    }
    Ok(out)
}

/// The data of `name` for `repo`, read as `T`.
pub fn read<T: DeserializeOwned>(name: &str, repo: Option<&Path>) -> Result<T, String> {
    let m = of(name, repo)?;
    serde_json::from_value(Value::Object(m)).map_err(|e| {
        format!("builtin data {name} ({DIR}/{name}.yaml, {LOCAL_DIR}/{name}.yaml): {e}")
    })
}

/// One entry of the data of `name` for `repo` (`key`: a tool, a package manager), read as `T`;
/// None when no pack and not the project gives it.
pub fn entry<T: DeserializeOwned>(
    name: &str,
    key: &str,
    repo: Option<&Path>,
) -> Result<Option<T>, String> {
    let mut m = of(name, repo)?;
    match m.remove(key) {
        None => Ok(None),
        Some(v) => serde_json::from_value(v)
            .map(Some)
            .map_err(|e| format!("builtin data {name}, {key}: {e}")),
    }
}
