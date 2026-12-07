//! Reading Forge's records (`forge.lock`, the user lock, the machine record, chapter 10) as a person would: their
//! `[[table]]` entries, key by key. A small line reader, not Forge's own parser.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::project::Project;

/// One `[[table]]` entry of a record: its key → value text (quotes removed).
pub type RecordEntry = BTreeMap<String, String>;

/// The `[[table]]` entries of a record's text, in order: `(table, entry)`.
pub fn record_entries(text: &str) -> Vec<(String, RecordEntry)> {
    let mut out: Vec<(String, RecordEntry)> = Vec::new();
    let mut current: Option<usize> = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix("[[").and_then(|l| l.strip_suffix("]]")) {
            out.push((name.to_string(), RecordEntry::new()));
            current = Some(out.len() - 1);
        } else if line.starts_with('[') {
            current = None;
        } else if let (Some(i), Some((k, v))) = (current, line.split_once(" = ")) {
            let v = v.trim();
            let v = v.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(v);
            out[i].1.insert(k.trim().to_string(), v.replace("\\\"", "\""));
        }
    }
    out
}

/// The entries of table `table` in the record file at `path` (empty when the file is absent).
pub fn record_table(path: &Path, table: &str) -> Vec<RecordEntry> {
    let text = fs::read_to_string(path).unwrap_or_default();
    record_entries(&text).into_iter().filter(|(t, _)| t == table).map(|(_, e)| e).collect()
}

/// The `path`s of the owned files a record lists.
pub fn recorded_files(path: &Path) -> Vec<String> {
    record_table(path, "files").into_iter().filter_map(|e| e.get("path").cloned()).collect()
}

/// Sets the project lock's `forge = "<version>"` (the version launcher's key, 12.21), adding the key first when
/// absent.
#[track_caller]
pub fn pin_version(p: &Project, version: &str) {
    pin_version_at(&p.path("forge.lock"), version);
}

/// Sets `forge = "<version>"` in the lock at `path` (the project's or the user level's), adding the key first when
/// absent.
#[track_caller]
pub fn pin_version_at(path: &Path, version: &str) {
    let text = fs::read_to_string(path).unwrap_or_default();
    let mut done = false;
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        if !done && line.trim_start().starts_with("forge = ") {
            lines.push(format!("forge = \"{version}\""));
            done = true;
        } else {
            lines.push(line.to_string());
        }
    }
    if !done {
        lines.insert(0, format!("forge = \"{version}\""));
    }
    fs::write(path, lines.join("\n") + "\n").unwrap_or_else(|e| panic!("cannot write {}: {e}", path.display()));
}
