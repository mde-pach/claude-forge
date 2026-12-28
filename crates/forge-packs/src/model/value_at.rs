//! Where a value is in a file: a check of settings reads it here.

use forge_core::keypath::{KeyPath, Match};
use serde_json::Value;

use crate::model::values::{DataFormat, LiteralPath, Places};

/// A value in a file.
#[derive(Debug, Clone)]
pub struct ValueAt {
    /// The file.
    pub file: LiteralPath,
    /// How it parses, as its name says (03.59).
    pub format: DataFormat,
    /// The key paths, every one of them read.
    pub keys: Vec<KeyPath>,
    /// Where the file is looked for; `None`: in the unit and the directories above it, the nearest read.
    pub places: Option<Places>,
}

impl ValueAt {
    /// What its key paths reach in the document of its file, each with the path's position.
    pub fn matches<'v>(&self, doc: &'v Value) -> Vec<(usize, Match<'v>)> {
        all_matches(&self.keys, doc)
    }
}

/// What each of `keys` reaches in `doc`, with its position among them.
pub fn all_matches<'v>(keys: &[KeyPath], doc: &'v Value) -> Vec<(usize, Match<'v>)> {
    keys.iter().enumerate().flat_map(|(i, p)| p.matches(doc).into_iter().map(move |m| (i, m))).collect()
}
