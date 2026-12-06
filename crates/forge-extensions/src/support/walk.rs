//! The unit's own files, for the extensions that need more of the project than the run's files and their roles
//! (a module's importers, a class's ancestors, the documents an OpenAPI `$ref` reaches), walked through the unit's
//! [`FileView`]: hidden directories, installed packages, bytecode caches and virtual environments (a `pyvenv.cfg`)
//! left out. The request's `listing` already holds the unit's files; this walk is a second definition of them.

use forge_sdk::files::{EntryKind, FileView};

use super::ExtError;
use super::text::join;

/// Directories never holding the project's own sources.
const NOT_SOURCES: &[&str] = &["node_modules", "__pycache__", "site-packages"];

/// The file that marks a virtual environment's directory.
const VENV_MARKER: &str = "pyvenv.cfg";

/// How deep directories are walked (a link cycle ends here).
const MAX_DEPTH: usize = 32;

/// At most this many files are returned.
const MAX_FILES: usize = 5000;

/// The unit's files that `keep` takes, by path, at most [`MAX_FILES`]; the directories of `skip` (unit-relative)
/// left out too.
pub(crate) fn walk(unit: &FileView, skip: &[String], keep: impl Fn(&str) -> bool) -> Result<Vec<String>, ExtError> {
    let mut out = Vec::new();
    let mut todo = vec![String::new()];
    while let Some(dir) = todo.pop() {
        let entries = unit.entries(&dir)?;
        if !dir.is_empty() && entries.iter().any(|e| e.name == VENV_MARKER) {
            continue;
        }
        for e in entries {
            if e.name.starts_with('.') || NOT_SOURCES.contains(&e.name.as_str()) {
                continue;
            }
            let rel = join(&dir, &e.name);
            match e.kind {
                EntryKind::Dir if rel.matches('/').count() < MAX_DEPTH && !skip.contains(&rel) => todo.push(rel),
                EntryKind::File if keep(&rel) => out.push(rel),
                EntryKind::Dir | EntryKind::File | EntryKind::Other => {}
            }
        }
        if out.len() >= MAX_FILES {
            break;
        }
    }
    out.sort();
    out.truncate(MAX_FILES);
    Ok(out)
}
