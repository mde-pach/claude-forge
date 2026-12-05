//! Reading the files of one directory (a unit, a copy of it, an environment's package directory) through a view
//! that never leaves it: paths are relative, `/`-separated, without `..`.

use std::path::{Component, Path, PathBuf};

use crate::error::SdkError;

/// What a directory entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    /// A file (or a link to one).
    File,
    /// A directory (or a link to one).
    Dir,
    /// Anything else (a socket, a broken link).
    Other,
}

/// One entry of a directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Its file name.
    pub name: String,
    /// What it is.
    pub kind: EntryKind,
}

/// A read-only view of the files under one directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileView {
    root: PathBuf,
}

impl FileView {
    /// A view of the files under `root`.
    pub fn new(root: impl Into<PathBuf>) -> FileView {
        FileView { root: root.into() }
    }

    /// The directory viewed.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The path of `rel` under the root; `""` is the root. An absolute path or one with `..` is refused.
    pub fn path(&self, rel: &str) -> Result<PathBuf, SdkError> {
        let p = Path::new(rel);
        if p.components().any(|c| !matches!(c, Component::Normal(_) | Component::CurDir)) {
            return Err(SdkError::Escapes(rel.to_owned()));
        }
        Ok(self.root.join(p))
    }

    /// The view of the directory `rel`.
    pub fn sub(&self, rel: &str) -> Result<FileView, SdkError> {
        Ok(FileView::new(self.path(rel)?))
    }

    /// The text of the file `rel`; `None` when there is no such file.
    pub fn read_text(&self, rel: &str) -> Result<Option<String>, SdkError> {
        let path = self.path(rel)?;
        match std::fs::read_to_string(&path) {
            Ok(t) => Ok(Some(t)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(SdkError::Io { path, source }),
        }
    }

    /// Whether `rel` is a file.
    pub fn is_file(&self, rel: &str) -> bool {
        self.path(rel).is_ok_and(|p| p.is_file())
    }

    /// The entries of the directory `rel`, by name; none when there is no such directory.
    pub fn entries(&self, rel: &str) -> Result<Vec<Entry>, SdkError> {
        let path = self.path(rel)?;
        let rd = match std::fs::read_dir(&path) {
            Ok(rd) => rd,
            Err(e) if matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory) => {
                return Ok(Vec::new());
            }
            Err(source) => return Err(SdkError::Io { path, source }),
        };
        let mut out: Vec<Entry> = rd
            .flatten()
            .map(|e| {
                let p = e.path();
                let kind = if p.is_dir() {
                    EntryKind::Dir
                } else if p.is_file() {
                    EntryKind::File
                } else {
                    EntryKind::Other
                };
                Entry { name: e.file_name().to_string_lossy().into_owned(), kind }
            })
            .collect();
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }
}
