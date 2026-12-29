//! The files a setup is proposed on: the repository as it is, with the edits of the actions so far.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::hash::Sha256Hex;
use forge_tools::format::Format;

use super::{FileChange, setup_written};
use crate::actual::Actual;
use crate::place::ArtifactPath;

/// The files a proposal is computed on: the actual state with the earlier actions' edits.
pub(super) struct Overlay<'a> {
    actual: &'a Actual,
    files: BTreeMap<String, Edit>,
    /// The files they delete.
    deleted: BTreeSet<String>,
}

/// A file as the actions so far leave it.
struct Edit {
    /// Its text.
    text: String,
    /// What to say when it cannot be written: the last action's that edits it.
    failed: String,
}

impl<'a> Overlay<'a> {
    /// The actual state, nothing edited yet.
    pub(super) fn on(actual: &'a Actual) -> Overlay<'a> {
        Overlay { actual, files: BTreeMap::new(), deleted: BTreeSet::new() }
    }

    /// How many files the edits leave written.
    pub(super) fn edited(&self) -> usize {
        self.files.len()
    }

    /// A file's text; an error where it is there and cannot be read as text, so no edit is made of what it is not.
    pub(super) fn get(&self, rel: &str) -> Result<Option<String>, String> {
        if self.deleted.contains(rel) {
            return Ok(None);
        }
        match self.files.get(rel) {
            Some(e) => Ok(Some(e.text.clone())),
            None => {
                let path = ArtifactPath::base(rel).map_err(|e| e.to_string())?;
                self.actual.text(&path).map_err(|e| e.to_string())
            }
        }
    }

    pub(super) fn exists(&self, rel: &str) -> bool {
        let there = || ArtifactPath::base(rel).is_ok_and(|p| self.actual.exists(&p));
        !self.deleted.contains(rel) && (self.files.contains_key(rel) || there())
    }

    /// Sets a file, for the action that says `failed`; whether it changed. One whose text cannot be read is not set, nor
    /// one an action before it deletes: the deletion comes after every edit.
    pub(super) fn set(&mut self, rel: &str, text: String, failed: &str) -> Result<bool, String> {
        if self.deleted.contains(rel) {
            return Err(format!("{rel} is deleted by an action before"));
        }
        if self.get(rel)?.as_ref() == Some(&text) {
            return Ok(false);
        }
        self.files.insert(rel.to_owned(), Edit { text, failed: failed.to_owned() });
        Ok(true)
    }

    /// Its edits as changes, each file as `format` leaves it (10.13); a file left as it is makes none.
    pub(super) fn changes(&self, format: &dyn Format) -> Vec<FileChange> {
        self.files
            .iter()
            .filter_map(|(rel, Edit { text, failed })| {
                let path = ArtifactPath::base(rel).ok()?;
                let before = self.actual.text(&path).ok().flatten();
                let after = format.format_text(text.clone(), rel);
                let changed = before.as_ref() != Some(&after);
                changed.then(|| FileChange { change: setup_written(path, before, after), failed: failed.clone() })
            })
            .collect()
    }

    /// Deletes a file, whatever it holds, dropping its edits; the hash of what the repository holds there.
    pub(super) fn delete(&mut self, rel: &str, path: &ArtifactPath) -> Result<Option<Sha256Hex>, String> {
        let was = self.actual.hash(path).map_err(|e| e.to_string())?;
        self.files.remove(rel);
        self.deleted.insert(rel.to_owned());
        Ok(was)
    }
}
