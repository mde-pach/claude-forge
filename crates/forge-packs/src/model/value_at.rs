//! Where a value is in a file: the checks of a tool's settings and the needs of a file set read it here.

use forge_core::keypath::{KeyPath, Match};
use serde_json::Value;

use crate::model::values::{DataFormat, LiteralPath};

/// Where a value is: a file (`F`), the format of its name (03.59) and the key paths read in it, every one of them.
#[derive(Debug, Clone)]
pub struct ValueAt<F = LiteralPath> {
    /// The file.
    pub file: F,
    /// How it parses.
    pub format: DataFormat,
    /// The key paths.
    pub keys: Vec<KeyPath>,
}

impl<F> ValueAt<F> {
    /// What its key paths reach in the document of its file, each with the path's position.
    pub fn matches(&self, doc: &Value) -> Vec<(usize, Match)> {
        all_matches(&self.keys, doc)
    }

    /// The value of the first of its key paths that has one there, a wildcard path's the list of what it reached.
    pub fn value(&self, doc: &Value) -> Option<Value> {
        self.keys.iter().find_map(|key| key.value(doc))
    }
}

/// What each of `keys` reaches in `doc`, with its position among them.
pub fn all_matches(keys: &[KeyPath], doc: &Value) -> Vec<(usize, Match)> {
    keys.iter().enumerate().flat_map(|(i, p)| p.matches(doc).into_iter().map(move |m| (i, m))).collect()
}
