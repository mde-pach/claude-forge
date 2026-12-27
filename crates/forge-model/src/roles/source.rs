//! What a config part reads (spec 03 Formats, `roles/<name>.yaml`: Source, Value): its files, and the items each of its
//! values takes from one.

use forge_core::glob::Polarity;
use forge_core::keypath::{KeyPath, scalar};
use forge_core::lines::Traced;
use forge_core::relpath::dir_of;
use forge_packs::model::data::EngineData;
use forge_packs::model::role_config::{PathBase, RoleValue, Source};
use forge_packs::model::steps::{self, Step};
use forge_packs::model::values::DataFormat;
use serde_json::Value;

use crate::files::RepoFiles;
use crate::patterns::{By, PathPattern};

/// A file as read, and what is there: its whole document, or the values at the source's keys, through its steps.
pub(super) struct Doc {
    pub(super) file: String,
    values: Vec<Value>,
}

/// What `source` finds, by file: nothing where no file of it is there with what it reads.
pub(super) fn read_source(source: &Source, files: &RepoFiles, formats: &EngineData) -> Vec<Doc> {
    let named = PathPattern::of(&source.files, By::Repository);
    let literal = |p: &PathPattern| p.polarity == Polarity::Include && p.glob.is_literal();
    let literal = named.iter().all(literal).then(|| named.iter().map(|p| p.glob.as_str()).collect::<Vec<_>>());
    let listed = literal.unwrap_or_else(|| files.matching(&named));
    listed.into_iter().filter_map(|file| doc(source, file, files, formats)).collect()
}

fn doc(source: &Source, file: &str, files: &RepoFiles, formats: &EngineData) -> Option<Doc> {
    let format = if source.by_key { formats.format_of(file).ok()? } else { DataFormat::Text };
    let document = files.document(file, format)?.ok()?;
    let mut values = at(&source.keys, vec![document]);
    if !source.steps.is_empty() {
        let found = values.iter().flat_map(items).flat_map(|i| through(&source.steps, &i)).flatten();
        values = found.map(Value::String).collect();
    }
    (!values.is_empty()).then(|| Doc { file: file.to_owned(), values })
}

/// The values at each of `keys` in `values`; without one, `values`.
fn at(keys: &[KeyPath], values: Vec<Value>) -> Vec<Value> {
    if keys.is_empty() {
        return values;
    }
    values.iter().flat_map(|v| keys.iter().filter_map(|key| key.value(v))).collect()
}

/// The items `item` gives through `steps`; `None` for each a step refuses.
fn through(steps: &[Step], item: &str) -> Vec<Option<String>> {
    steps::run(steps, Traced::of(item)).into_iter().map(|x| x.map(|x| x.text)).collect()
}

/// A value's items: a list's strings, else the value itself.
fn items(v: &Value) -> Vec<String> {
    match v {
        Value::Array(a) => a.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        v => scalar(v).filter(|s| !s.is_empty()).into_iter().collect(),
    }
}

/// What a value takes from a file.
#[derive(Default)]
pub(super) struct Taken {
    pub(super) items: Vec<String>,
    /// Why some of what is there is no item of it.
    pub(super) refused: Vec<String>,
}

/// The items of the value `spec` in `doc`, before its default.
pub(super) fn read_value(doc: &Doc, spec: &RoleValue) -> Taken {
    let mut taken = Taken::default();
    for item in at(&spec.keys, doc.values.clone()).iter().flat_map(items) {
        for found in through(&spec.steps, &item) {
            let read = match found {
                None => Err(format!("{}: {item} is not what this role reads there", doc.file)),
                Some(x) => as_path(x, spec.path, doc)
                    .ok_or_else(|| format!("{}: {item} is not a path in the repository", doc.file)),
            };
            match read {
                Ok(x) => taken.items.push(x),
                Err(why) => taken.refused.push(why),
            }
        }
    }
    taken
}

/// An item as a repository path relative to `base`; `None`: it is not one (03.47). Without a base a value still
/// fills repository patterns (03.62): one that is absolute or leaves the repository is invalid.
fn as_path(x: String, base: Option<PathBase>, doc: &Doc) -> Option<String> {
    match base {
        Some(PathBase::Repo) => repo_path(&x, ""),
        Some(PathBase::File) => repo_path(&x, dir_of(&doc.file)),
        None if x.is_empty() || repo_path(&x, "").is_some() => Some(x),
        None => None,
    }
}

/// A path from a config file, as a repository path (`./x/` → `x`); `None` when it is absolute or leaves the
/// repository (03.47).
fn repo_path(p: &str, base: &str) -> Option<String> {
    let s = p.trim().replace('\\', "/");
    let drive = s.len() > 1 && s.as_bytes()[1] == b':' && s.as_bytes()[0].is_ascii_alphabetic();
    if s.is_empty() || drive {
        return None;
    }
    forge_core::relpath::join(base, &s)
}
