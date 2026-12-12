//! File writes that readers never see half-done: a temporary sibling, then a rename; copies with texts replaced.

use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// A file could not be written.
#[derive(Debug, thiserror::Error)]
#[error("cannot write {}: {source}", path.display())]
pub struct WriteError {
    /// The file.
    pub path: PathBuf,
    /// Why.
    #[source]
    pub source: io::Error,
}

/// The permissions a written file gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// An existing file's own; for a new file, `0666` less the umask.
    Keep,
    /// Exactly these bits (`0o600` for a private file, `0o755` for an executable).
    Set(u32),
}

/// Writes `bytes` to `path` atomically, creating its directory; an existing file keeps its permissions.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), WriteError> {
    write_atomic_mode(path, bytes, Mode::Keep)
}

/// Writes `bytes` to `path` atomically with the given permissions, creating its directory.
pub fn write_atomic_mode(path: &Path, bytes: &[u8], mode: Mode) -> Result<(), WriteError> {
    let err = |source| WriteError { path: path.to_path_buf(), source };
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(dir).map_err(err)?;
    let bits = match mode {
        Mode::Set(bits) => Some(bits),
        Mode::Keep => fs::metadata(path).ok().map(|m| m.permissions().mode() & 0o7777),
    };
    // A new file under `Keep` gets `0666` less the umask, as `File::create` gives.
    let mut tmp = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(bits.unwrap_or(0o666)))
        .tempfile_in(dir)
        .map_err(err)?;
    tmp.write_all(bytes).map_err(err)?;
    if let Some(bits) = bits {
        // The umask narrowed the mode given at creation.
        tmp.as_file().set_permissions(fs::Permissions::from_mode(bits)).map_err(err)?;
    }
    tmp.as_file().sync_all().map_err(err)?;
    tmp.persist(path).map_err(|e| err(e.error))?;
    Ok(())
}

/// Whether `path` is a regular file with an execute bit.
pub fn is_executable(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// Copies `src` to `dst` (its directory made) with each `from` of `texts` replaced by its `to`, on the file's bytes:
/// a file that is not UTF-8 is copied as well, its matching bytes replaced the same way.
pub fn copy_replacing<'t>(
    src: &Path,
    dst: &Path,
    texts: impl IntoIterator<Item = (&'t str, &'t str)>,
) -> Result<(), (PathBuf, io::Error)> {
    let mut bytes = fs::read(src).map_err(|e| (src.to_path_buf(), e))?;
    for (from, to) in texts {
        bytes = replace_bytes(&bytes, from.as_bytes(), to.as_bytes());
    }
    if let Some(d) = dst.parent() {
        fs::create_dir_all(d).map_err(|e| (d.to_path_buf(), e))?;
    }
    fs::write(dst, bytes).map_err(|e| (dst.to_path_buf(), e))
}

/// `haystack` with every non-overlapping `from`, left to right, replaced by `to`.
fn replace_bytes(haystack: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    if from.is_empty() {
        return haystack.to_vec();
    }
    let mut out = Vec::with_capacity(haystack.len());
    let mut i = 0;
    while i < haystack.len() {
        if haystack[i..].starts_with(from) {
            out.extend_from_slice(to);
            i += from.len();
        } else {
            out.push(haystack[i]);
            i += 1;
        }
    }
    out
}
