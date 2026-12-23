//! Reading Forge's records (`forge.lock`, the user lock, the machine record, chapter 10) as any TOML reader would:
//! their `[[table]]` entries, key by key.

use std::fs;
use std::path::Path;

use toml_edit::{DocumentMut, Item};

pub use toml_edit::Table;

use crate::project::Project;

/// The TOML document at `path` (empty when the file is absent).
#[track_caller]
fn document(path: &Path) -> DocumentMut {
    let text = fs::read_to_string(path).unwrap_or_default();
    text.parse().unwrap_or_else(|e| panic!("{} is not TOML: {e}\n{text}", path.display()))
}

/// The entries of every `[[table]]` of the record file at `path` (empty when the file is absent).
#[track_caller]
pub fn record_entries(path: &Path) -> Vec<Table> {
    let doc = document(path);
    doc.iter().filter_map(|(_, item)| item.as_array_of_tables()).flat_map(|t| t.iter().cloned()).collect()
}

/// The entries of table `table` in the record file at `path` (empty when the file is absent).
#[track_caller]
pub fn record_table(path: &Path, table: &str) -> Vec<Table> {
    let doc = document(path);
    doc.get(table).and_then(Item::as_array_of_tables).into_iter().flat_map(|t| t.iter().cloned()).collect()
}

/// The string `key` of a record's entry.
pub fn text_of<'e>(entry: &'e Table, key: &str) -> Option<&'e str> {
    entry.get(key).and_then(Item::as_str)
}

/// The `path`s of the owned files a record lists.
#[track_caller]
pub fn recorded_files(path: &Path) -> Vec<String> {
    record_table(path, "files").iter().filter_map(|e| text_of(e, "path").map(str::to_owned)).collect()
}

/// Sets the project lock's `forge = "<version>"` (the version launcher's key, 12.21).
#[track_caller]
pub fn pin_version(p: &Project, version: &str) {
    pin_version_at(&p.path("forge.lock"), version);
}

/// Sets `forge = "<version>"` in the lock at `path` (the project's or the user level's) through a TOML edit.
#[track_caller]
pub fn pin_version_at(path: &Path, version: &str) {
    let mut doc = document(path);
    doc.insert("forge", toml_edit::value(version));
    fs::write(path, doc.to_string()).unwrap_or_else(|e| panic!("cannot write {}: {e}", path.display()));
}
