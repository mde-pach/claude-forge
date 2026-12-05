//! Path normalisation, lexical only (symbolic links are never followed here).
//!
//! Repository-relative paths are `/`-separated strings without `.`, empty segments or a leading `/`; the
//! repository root itself is the empty string. A `..` cancels the segment before it; a `..` with nothing before it
//! would leave the base, which is an error, never silently dropped.

use std::path::{Component, Path, PathBuf};

/// A path refused as repository-relative.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RelPathError {
    /// It is absolute.
    #[error("{0:?} is absolute, not relative to the repository")]
    Absolute(String),
    /// Its `..` segments leave the base.
    #[error("{0:?} leaves the repository")]
    Escapes(String),
}

/// Normalises a relative path: drops `.` and empty segments, resolves each `..` against the segment before it.
pub fn normalize_rel(path: &str) -> Result<String, RelPathError> {
    if path.starts_with('/') {
        return Err(RelPathError::Absolute(path.to_owned()));
    }
    let mut out: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if out.pop().is_none() {
                    return Err(RelPathError::Escapes(path.to_owned()));
                }
            }
            s => out.push(s),
        }
    }
    Ok(out.join("/"))
}

/// The repository-relative form of `path` under `root` (both absolute and normalised), or `None` when it is
/// outside. Non-UTF-8 paths are `None`.
pub fn relative_to(root: &Path, path: &Path) -> Option<String> {
    let rest = normalize_lexically(path);
    let rest = rest.strip_prefix(normalize_lexically(root)).ok()?;
    let s = rest.to_str()?;
    Some(s.to_owned())
}

/// Normalises a filesystem path lexically: drops `.`, resolves `..` against the component before it (kept when there
/// is none, as in `../x`; dropped at the root, as `/..` is `/`).
pub fn normalize_lexically(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::RootDir | Component::Prefix(_)) => {}
                _ => out.push(c),
            },
            other => out.push(other),
        }
    }
    out
}
