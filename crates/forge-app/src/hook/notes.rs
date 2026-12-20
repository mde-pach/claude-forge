//! Notes hooks leave for the person (09.110): never printed, recorded for `forge status` and `forge apply` (11.9),
//! the newest notes-budget of them, each note (kind, `about`, text) once. One file per repository
//! (`<state>/<repo-id>/notes/hooks.json`) and one for the user level (`<state>/user/notes/hooks.json`), in the format of spec 09 Formats, "Notes file".
//! This module is its only reader and writer.

use std::path::PathBuf;

use forge_core::output::Note;
use forge_core::world::home::{Home, RepoId};
use serde::{Deserialize, Serialize};

use crate::hook::error::HookError;
use crate::hook::store::{read_json, write_json};

/// The notes file's name in its directory.
const FILE: &str = "hooks.json";

/// A note as the file holds it: when it was recorded, and the note in its one form (11 Formats `<note>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Recorded {
    at: u64,
    #[serde(flatten)]
    note: Note,
}

/// The notes file of a repository or of the user level.
#[derive(Debug, Clone)]
pub struct NoteStore {
    file: PathBuf,
}

impl NoteStore {
    /// The notes of the repository `repo`, or of the user level (`None`: hooks outside any project).
    pub fn of(home: &Home, repo: Option<&RepoId>) -> NoteStore {
        NoteStore { file: home.notes_dir(repo).join(FILE) }
    }

    fn recorded(&self) -> Result<Vec<Recorded>, HookError> {
        read_json(&self.file)
    }

    /// The notes, oldest first, and the file emptied (`forge status`, `forge apply`: read and cleared, 11.9).
    pub fn take(&self) -> Vec<Note> {
        let notes = self.read();
        let _ = std::fs::remove_file(&self.file);
        notes
    }

    /// The notes, oldest first, the file left as it is (a JSON report, the session line, the statusline: 11.9).
    pub fn read(&self) -> Vec<Note> {
        self.recorded().unwrap_or_default().into_iter().map(|r| r.note).collect()
    }

    /// Records `notes` at `at`, keeping the newest `keep`, each note once: one recorded again replaces the earlier
    /// one and is the newest (11.10).
    pub(crate) fn record(&self, notes: &[Note], at: u64, keep: usize) -> Result<(), HookError> {
        if notes.is_empty() {
            return Ok(());
        }
        let mut all = self.recorded().unwrap_or_default();
        for n in notes {
            all.retain(|r| r.note.identity() != n.identity());
            all.push(Recorded { at, note: n.clone() });
        }
        let extra = all.len().saturating_sub(keep);
        all.drain(..extra);
        if let Some(dir) = self.file.parent() {
            crate::hook::store::private_dir(dir)?;
        }
        write_json(&self.file, &all)
    }
}
