//! Notes hooks leave for the person (09.110): never printed, recorded for `forge status` and `forge apply` (11.9),
//! the newest notes-budget of them, each note (kind, `about`, text) once. One file per repository
//! (`<state>/<repo-id>/notes/hooks.json`) and one for the user level (`<state>/user/notes/hooks.json`), in the format of spec 09 Formats, "Notes file".
//! This module is its only reader and writer.

use forge_core::output::{Note, NoteKind, record_with};
use forge_core::state::{StateError, StateFile};
use forge_core::world::home::{Home, RepoId};
use serde::{Deserialize, Serialize};

use crate::hook::error::HookError;

/// A note as the file holds it: when it was recorded, and the note in its one form (11 Formats `<note>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Recorded {
    at: u64,
    #[serde(flatten)]
    note: Note,
}

/// The notes file of a repository or of the user level. Every change of it is made under its lock: two hooks
/// recording notes at once keep both.
#[derive(Debug, Clone)]
pub struct NoteStore {
    file: StateFile<Vec<Recorded>>,
}

impl NoteStore {
    /// The notes of the repository `repo`, or of the user level (`None`: hooks outside any project).
    pub fn of(home: &Home, repo: Option<&RepoId>) -> NoteStore {
        NoteStore { file: StateFile::new(home, home.notes_file(repo)) }
    }

    /// The notes, oldest first, and the file removed (`forge status`, `forge apply`: read and cleared, 11.9).
    pub fn take(&self) -> Result<Vec<Note>, StateError> {
        Ok(self.file.take()?.into_iter().map(|r| r.note).collect())
    }

    /// What `take` gives: the notes, or, when the file could not be taken, the `forge-failure` note saying so.
    pub fn taken(&self) -> Vec<Note> {
        self.take().unwrap_or_else(|e| {
            vec![Note::new(NoteKind::ForgeFailure, format!("The notes hooks recorded could not be taken: {e}"))]
        })
    }

    /// The notes, oldest first, the file left as it is (a JSON report, the session line, the statusline: 11.9).
    pub fn read(&self) -> Vec<Note> {
        self.file.read().into_iter().map(|r| r.note).collect()
    }

    /// Records `notes` at `at`, keeping the newest `keep`, each note once: one recorded again replaces the earlier
    /// one and is the newest (11.10).
    pub(crate) fn record(&self, notes: &[Note], at: u64, keep: usize) -> Result<(), HookError> {
        if notes.is_empty() {
            return Ok(());
        }
        self.file.update(|all| {
            for n in notes {
                record_with(all, Recorded { at, note: n.clone() }, |r| &r.note);
            }
            let extra = all.len().saturating_sub(keep);
            all.drain(..extra);
        })?;
        Ok(())
    }
}
