//! Notes hooks leave for the person (09.110): never printed, recorded for `forge status` and `forge apply` (11.9),
//! the newest notes-budget of them, each note (kind, `about`, text) once. One file per repository
//! (`<state>/<repo-id>/notes/hooks.json`) and one for the user level (`<state>/user/notes/hooks.json`), in the format of spec 09 Formats, "Notes file".
//! This module is its only reader and writer.

use std::path::{Path, PathBuf};

use forge_core::output::{Note, NoteKind};
use forge_core::world::home::{Home, RepoId};
use serde::{Deserialize, Serialize};

use crate::error::HookError;
use crate::store::{read_json, write_json};

/// The notes file's name in its directory.
const FILE: &str = "hooks.json";
/// The user level's notes directory under its state directory.
const USER_NOTES: &str = "notes";

/// Every note kind, to read a stored kind back.
const KINDS: [NoteKind; 6] = [
    NoteKind::MissingTool,
    NoteKind::NotEnforced,
    NoteKind::NotApplicable,
    NoteKind::Machine,
    NoteKind::Config,
    NoteKind::ForgeFailure,
];

/// A note as the file holds it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct StoredNote {
    at: u64,
    kind: String,
    #[serde(default)]
    about: Option<String>,
    text: String,
}

impl StoredNote {
    /// The same note (11.10): kind, `about` and text; the time it was recorded is not part of it.
    fn same_note(&self, other: &StoredNote) -> bool {
        (&self.kind, &self.about, &self.text) == (&other.kind, &other.about, &other.text)
    }
}

/// A note a hook recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedNote {
    /// When it was recorded (seconds since the epoch).
    pub at: u64,
    /// Its kind.
    pub kind: NoteKind,
    /// The item it is about, as written (a rule, capability or tool id), when one.
    pub about: Option<String>,
    /// What it says.
    pub text: String,
}

/// The notes file of a repository or of the user level.
#[derive(Debug, Clone)]
pub struct NoteStore {
    file: PathBuf,
}

impl NoteStore {
    /// The notes of the repository `repo`.
    pub fn of_repo(home: &Home, repo: &RepoId) -> NoteStore {
        NoteStore::in_dir(&home.notes_dir(repo))
    }

    /// The notes of the user level (hooks outside any project).
    pub fn of_user(home: &Home) -> NoteStore {
        NoteStore::in_dir(&home.user_state_dir().join(USER_NOTES))
    }

    fn in_dir(dir: &Path) -> NoteStore {
        NoteStore {
            file: dir.join(FILE),
        }
    }

    fn stored(&self) -> Result<Vec<StoredNote>, HookError> {
        read_json(&self.file)
    }

    /// The notes, oldest first; a kind this Forge does not know is left out.
    pub fn read(&self) -> Result<Vec<RecordedNote>, HookError> {
        Ok(self
            .stored()?
            .into_iter()
            .filter_map(|s| {
                let kind = KINDS.into_iter().find(|k| k.as_str() == s.kind)?;
                Some(RecordedNote {
                    at: s.at,
                    kind,
                    about: s.about,
                    text: s.text,
                })
            })
            .collect())
    }

    /// The notes, oldest first, and the file emptied (`forge status`, `forge apply`: read and cleared, 11.9).
    pub fn take(&self) -> Result<Vec<RecordedNote>, HookError> {
        let notes = self.read()?;
        match std::fs::remove_file(&self.file) {
            Ok(()) => Ok(notes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(notes),
            Err(e) => Err(HookError::state(&self.file, e)),
        }
    }

    /// Records `notes` at `at`, keeping the newest `keep`, each note once: one recorded again with the same kind,
    /// `about` and text replaces the earlier one and moves to the end (11.10, R180).
    pub(crate) fn record(&self, notes: &[Note], at: u64, keep: usize) -> Result<(), HookError> {
        if notes.is_empty() {
            return Ok(());
        }
        let mut all = self.stored().unwrap_or_default();
        for n in notes {
            let new = StoredNote {
                at,
                kind: n.kind.as_str().to_owned(),
                about: n.subject.as_ref().map(|s| s.as_str().to_owned()),
                text: n.text.clone(),
            };
            all.retain(|s| !s.same_note(&new));
            all.push(new);
        }
        let extra = all.len().saturating_sub(keep);
        all.drain(..extra);
        if let Some(dir) = self.file.parent() {
            crate::store::private_dir(dir)?;
        }
        write_json(&self.file, &all)
    }
}
