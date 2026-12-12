//! Notes hooks leave for the person (09.110): never printed, recorded for `forge status` and `forge apply` (11.9),
//! the newest notes-budget of them, each note (kind, `about`, text) once. One file per repository
//! (`<state>/<repo-id>/notes/hooks.json`) and one for the user level (`<state>/user/notes/hooks.json`), in the format of spec 09 Formats, "Notes file".
//! This module is its only reader and writer.

use std::path::PathBuf;

use forge_core::output::{NextStep, Note, NoteKind};
use forge_core::world::home::{Home, RepoId};
use serde::{Deserialize, Serialize};

use crate::hook::error::HookError;
use crate::hook::store::{read_json, write_json};

/// The notes file's name in its directory.
const FILE: &str = "hooks.json";

/// A note as the file holds it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct StoredNote {
    at: u64,
    kind: String,
    #[serde(default)]
    about: Option<String>,
    text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    next: Option<NextStep>,
}

impl StoredNote {
    /// The same note (11.10): kind, `about` and text; the time it was recorded is not part of it.
    fn same_note(&self, other: &StoredNote) -> bool {
        (&self.kind, &self.about, &self.text) == (&other.kind, &other.about, &other.text)
    }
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

    fn stored(&self) -> Result<Vec<StoredNote>, HookError> {
        read_json(&self.file)
    }

    /// The notes, oldest first, and the file emptied (`forge status`, `forge apply`: read and cleared, 11.9). A
    /// kind this Forge does not know is left out; `about` stays in the text, where a note's line shows it anyway
    /// (`<about>: <text>`).
    pub fn take(&self) -> Vec<Note> {
        let notes = self.read();
        let _ = std::fs::remove_file(&self.file);
        notes
    }

    /// The notes, oldest first, the file left as it is (a JSON report, the session line, the statusline: 11.9).
    pub fn read(&self) -> Vec<Note> {
        self.stored()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|s| {
                let kind: NoteKind = s.kind.parse().ok()?;
                let mut note = match s.about {
                    Some(about) => Note::new(kind, format!("{about}: {}", s.text)),
                    None => Note::new(kind, s.text),
                };
                note.next = s.next;
                Some(note)
            })
            .collect()
    }

    /// Records `notes` at `at`, keeping the newest `keep`, each note once: one recorded again with the same kind,
    /// `about` and text replaces the earlier one and moves to the end (11.10).
    pub(crate) fn record(&self, notes: &[Note], at: u64, keep: usize) -> Result<(), HookError> {
        if notes.is_empty() {
            return Ok(());
        }
        let mut all = self.stored().unwrap_or_default();
        for n in notes {
            let new = StoredNote {
                at,
                kind: n.kind.to_string(),
                about: n.subject.as_ref().map(|s| s.as_str().to_owned()),
                text: n.text.clone(),
                next: n.next.clone(),
            };
            all.retain(|s| !s.same_note(&new));
            all.push(new);
        }
        let extra = all.len().saturating_sub(keep);
        all.drain(..extra);
        if let Some(dir) = self.file.parent() {
            crate::hook::store::private_dir(dir)?;
        }
        write_json(&self.file, &all)
    }
}
