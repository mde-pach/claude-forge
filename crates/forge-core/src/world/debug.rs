//! The debug log (`FORGE_DEBUG`, an absolute path): one JSON line per Forge command and per process it ran, appended
//! to that file. It says nothing to the agent or the person: it is read beside the session.

use std::io::Write;

use super::env::Env;

/// Appends `line` to the debug log, when `FORGE_DEBUG` names one; a log that cannot be written is skipped.
pub fn log(env: &Env, mut line: serde_json::Value) {
    let Some(path) = env.absolute_path("FORGE_DEBUG") else {
        return;
    };
    if let Some(fields) = line.as_object_mut() {
        fields.insert("pid".to_owned(), std::process::id().into());
    }
    let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) else {
        return;
    };
    // One write per line: lines of concurrent hooks do not interleave.
    let _ = file.write_all(format!("{line}\n").as_bytes());
}
