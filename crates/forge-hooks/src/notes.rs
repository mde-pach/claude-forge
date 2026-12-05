//! Notes hooks leave for the person (09.110): never printed, recorded for `forge status`, the newest notes-budget of
//! them, each text once. One file per repository (or the user level), `notes/hooks.json`, read and written only here.

use std::path::{Path, PathBuf};

use forge_core::output::Note;
use serde::{Deserialize, Serialize};

use crate::error::HookError;
use crate::store::{read_json, write_json};

/// A note as stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StoredNote {
    /// When it was recorded (seconds since the epoch).
    pub at: u64,
    /// Its kind as written (`forge-failure`, `machine`, …).
    pub kind: String,
    /// The item it is about, when one.
    pub about: Option<String>,
    /// What it says.
    pub text: String,
}

/// The notes file of a repository or of the user level.
#[derive(Debug, Clone)]
pub(crate) struct NoteStore {
    file: PathBuf,
}

impl NoteStore {
    /// The store in `notes_dir` (`<state>/<repo-id>/notes/`, or the user level's).
    pub(crate) fn in_dir(notes_dir: &Path) -> NoteStore {
        NoteStore {
            file: notes_dir.join("hooks.json"),
        }
    }

    /// The notes, oldest first.
    pub(crate) fn read(&self) -> Result<Vec<StoredNote>, HookError> {
        read_json(&self.file)
    }

    /// Records `notes` at `at`, keeping the newest `keep`, each text once (a text recorded again moves to the end).
    pub(crate) fn record(&self, notes: &[Note], at: u64, keep: usize) -> Result<(), HookError> {
        if notes.is_empty() {
            return Ok(());
        }
        let mut all = self.read().unwrap_or_default();
        for n in notes {
            all.retain(|s| s.text != n.text);
            all.push(StoredNote {
                at,
                kind: n.kind.as_str().to_owned(),
                about: n.subject.as_ref().map(|s| s.as_str().to_owned()),
                text: n.text.clone(),
            });
        }
        let extra = all.len().saturating_sub(keep);
        all.drain(..extra);
        write_json(&self.file, &all)
    }
}
