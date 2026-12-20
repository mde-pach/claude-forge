//! A config part's sources and values (spec 03 Formats, `roles/<name>.yaml`: Source, Value): the file a part reads,
//! and the items each of its values takes from it.

use forge_core::keypath::KeyPath;
use forge_packs::model::role_config::{Invalid, PathBase, RoleValue, Source, Step};
use forge_packs::model::values::DataFormat;
use serde_json::Value;

use crate::doc;
use crate::files::{RepoFiles, dirname};

/// A source as read: the file it was read from and its value.
pub(super) struct Doc {
    pub(super) file: String,
    pub(super) value: Value,
}

/// The first of `s`'s file that exists, at its key, of its kind, through its steps; `None` when it gives nothing.
pub(super) fn read_source(s: &Source, files: &RepoFiles) -> Option<Doc> {
    if let Some(path) = &s.exists {
        let prefix = format!("{}/", path.trim_end_matches('/'));
        let exists = files.contains(path) || files.paths().iter().any(|f| f.starts_with(&prefix));
        return exists.then(|| Doc { file: path.clone(), value: Value::String(path.clone()) });
    }
    let file = s.file.as_ref()?;
    let parsed = s.format.unwrap_or(DataFormat::Text).parse(&files.text(file)?).ok()?;
    let value = match at_keys(parsed, &s.key) {
        Some(v) => v,
        None if s.even_empty => Value::Object(serde_json::Map::new()),
        None => return None,
    };
    if s.is.is_some_and(|k| !doc::is_kind(&value, k)) {
        return None;
    }
    if s.steps.is_empty() {
        return Some(Doc { file: file.clone(), value });
    }
    let items: Vec<Value> =
        items(&value).into_iter().flat_map(|i| Step::run(&s.steps, i)).flatten().map(Value::String).collect();
    (!items.is_empty()).then(|| Doc { file: file.clone(), value: Value::Array(items) })
}

/// The value at a source's key: the whole document without one, the tables found merged in order with several.
fn at_keys(parsed: Value, keys: &[KeyPath]) -> Option<Value> {
    match keys {
        [] => Some(parsed),
        [k] => k.value(&parsed),
        keys => {
            let tables: Vec<serde_json::Map<String, Value>> =
                keys.iter().filter_map(|k| k.value(&parsed)).filter_map(|v| v.as_object().cloned()).collect();
            (!tables.is_empty()).then(|| Value::Object(tables.into_iter().flatten().collect()))
        }
    }
}

/// A value's items: a list's strings, else the value itself.
fn items(v: &Value) -> Vec<String> {
    match v {
        Value::Array(a) => a.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        Value::String(s) if !s.is_empty() => vec![s.clone()],
        Value::Bool(_) | Value::Number(_) => vec![v.to_string()],
        _ => Vec::new(),
    }
}

/// An invalid item of a `fail` value: the part does not apply.
pub(super) struct Failed;

/// A value's items as read from `doc` (before its default).
pub(super) fn read_value(
    files: &RepoFiles,
    doc: &Doc,
    spec: &RoleValue,
    notes: &mut Vec<String>,
) -> Result<Vec<String>, Failed> {
    let own = spec.from.as_ref().map(|s| read_source(s, files));
    let Some(doc) = own.as_ref().map_or(Some(doc), Option::as_ref) else {
        return Ok(Vec::new());
    };
    let Some(raw) = spec.key.as_ref().map_or_else(|| Some(doc.value.clone()), |k| k.value(&doc.value)) else {
        return Ok(Vec::new());
    };
    let mut kept = Vec::new();
    for item in items(&raw) {
        for x in Step::run(&spec.steps, item.clone()) {
            match x.and_then(|x| as_path(x, spec.path, doc)) {
                Some(x) if spec.nonempty && x.is_empty() => {}
                Some(x) => kept.push(x),
                None => invalid(spec, doc, &item, &raw, notes)?,
            }
        }
    }
    Ok(kept)
}

/// An item a value cannot use: its note is said, and the part fails when the value says so.
fn invalid(spec: &RoleValue, doc: &Doc, item: &str, raw: &Value, notes: &mut Vec<String>) -> Result<(), Failed> {
    if let Some(n) = &spec.note {
        let raw = raw.to_string();
        let vars = [("source", doc.file.as_str()), ("value", item), ("raw", raw.as_str())];
        notes.push(forge_core::template::fill(n, &vars));
    }
    if spec.invalid == Invalid::Fail { Err(Failed) } else { Ok(()) }
}

/// An item as a repository path relative to `base`; `None`: it is not one (03.47). Without a base a value still
/// fills repository patterns (03.62): one that is absolute or leaves the repository is invalid.
fn as_path(x: String, base: Option<PathBase>, doc: &Doc) -> Option<String> {
    match base {
        Some(PathBase::Repo) => repo_path(&x, ""),
        Some(PathBase::File) => repo_path(&x, dirname(&doc.file)),
        None if x.is_empty() || repo_path(&x, "").is_some() => Some(x),
        None => None,
    }
}

/// A path from a config file, as a repository path (`./x/` → `x`); `None` when it is absolute or leaves the
/// repository (03.47).
fn repo_path(p: &str, base: &str) -> Option<String> {
    let s = p.trim().replace('\\', "/");
    let drive = s.len() > 1 && s.as_bytes()[1] == b':' && s.as_bytes()[0].is_ascii_alphabetic();
    if s.is_empty() || s.starts_with('/') || drive {
        return None;
    }
    forge_core::relpath::normalize_rel(&format!("{base}/{s}"))
}
