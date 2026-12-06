//! The actual state (spec 10 "Actual state"): the files as they are on disk, read once each, lazily, by path.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::place::{ArtifactPath, Bases};

/// A file apply needs could not be read.
#[derive(Debug, thiserror::Error)]
#[error("cannot read {}: {source}", path.display())]
pub struct ReadError {
    /// The file.
    pub path: PathBuf,
    /// Why.
    #[source]
    pub source: std::io::Error,
}

/// The files of one level as they are now.
#[derive(Debug)]
pub struct Actual {
    bases: Bases,
    texts: RefCell<BTreeMap<ArtifactPath, Option<String>>>,
}

impl Actual {
    /// The actual state under `bases`; nothing is read yet.
    pub fn new(bases: Bases) -> Actual {
        Actual {
            bases,
            texts: RefCell::new(BTreeMap::new()),
        }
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
        let abs = self.bases.abs(p);
        let text = match std::fs::read(&abs) {
            Ok(bytes) => Some(String::from_utf8(bytes).map_err(|e| ReadError {
                path: abs.clone(),
                source: std::io::Error::new(std::io::ErrorKind::InvalidData, e),
            })?),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::IsADirectory
                ) =>
            {
                None
            }
            Err(e) => {
                return Err(ReadError {
                    path: abs,
                    source: e,
                });
            }
        };
        self.texts.borrow_mut().insert(p.clone(), text.clone());
        Ok(text)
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
        ArtifactPath::base(rel)
            .ok()
            .and_then(|p| self.text(&p).ok().flatten())
    }
}
