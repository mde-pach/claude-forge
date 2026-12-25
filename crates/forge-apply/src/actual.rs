//! The actual state (spec 10 "Actual state"): the files as they are on disk, read once each, lazily, by path.

use std::cell::RefCell;
use std::collections::BTreeMap;

use forge_core::fs::{ReadError, read_optional, read_optional_text};
use forge_core::hash::Sha256Hex;

use crate::place::{ArtifactPath, Bases};

/// The files of one level as they are now.
#[derive(Debug)]
pub struct Actual {
    bases: Bases,
    texts: RefCell<BTreeMap<ArtifactPath, Option<String>>>,
}

impl Actual {
    /// The actual state under `bases`; nothing is read yet.
    pub fn new(bases: Bases) -> Actual {
        Actual { bases, texts: RefCell::new(BTreeMap::new()) }
    }

    /// The places.
    pub fn bases(&self) -> &Bases {
        &self.bases
    }

    /// A file's text; `None` when it does not exist. A file that is not UTF-8 is an error.
    pub fn text(&self, p: &ArtifactPath) -> Result<Option<String>, ReadError> {
        if let Some(t) = self.texts.borrow().get(p) {
            return Ok(t.clone());
        }
        let text = read_optional_text(&self.bases.abs(p))?;
        self.texts.borrow_mut().insert(p.clone(), text.clone());
        Ok(text)
    }

    /// The hash of a file, whatever it holds; `None`: there is none.
    pub(crate) fn hash(&self, p: &ArtifactPath) -> Result<Option<Sha256Hex>, ReadError> {
        Ok(read_optional(&self.bases.abs(p))?.map(|bytes| Sha256Hex::of_bytes(&bytes)))
    }

    /// Each file read so far and the hash of what it held (`None`: there was none): what a plan stands on (10.95).
    pub(crate) fn read(&self) -> Vec<(ArtifactPath, Option<Sha256Hex>)> {
        let hash = |text: &String| Sha256Hex::of_bytes(text.as_bytes());
        self.texts.borrow().iter().map(|(path, text)| (path.clone(), text.as_ref().map(hash))).collect()
    }

    /// Whether a directory exists.
    pub fn is_dir(&self, p: &ArtifactPath) -> bool {
        self.bases.abs(p).is_dir()
    }

    /// Whether anything exists at the path.
    pub fn exists(&self, p: &ArtifactPath) -> bool {
        self.bases.abs(p).exists()
    }

    /// A repository file's text by repository-relative path, for forge-tools' renderers; unreadable reads as absent.
    pub fn read_rel(&self, rel: &str) -> Option<String> {
        ArtifactPath::base(rel).ok().and_then(|p| self.text(&p).ok().flatten())
    }
}
