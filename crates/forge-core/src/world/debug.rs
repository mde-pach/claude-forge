//! The debug log (`FORGE_DEBUG`, an absolute path, 11.39): one JSON line per Forge command and per process it ran,
//! appended to that file, and one per state file Forge found unreadable. It says nothing to the agent or the person:
//! it is read beside the session.

use std::path::Path;

/// Appends `line` to the debug log `log` (`FORGE_DEBUG`), when there is one, with this process's `pid`. A log that
/// cannot be written is skipped: the debug log never changes what Forge does.
pub fn log(log: Option<&Path>, mut line: serde_json::Value) {
    let Some(path) = log else {
        return;
    };
    if let Some(fields) = line.as_object_mut() {
        fields.insert("pid".to_owned(), std::process::id().into());
    }
    let _ = crate::fs::append(path, &[line.to_string()]);
}
