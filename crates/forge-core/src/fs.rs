//! File writes that readers never see half-done: a temporary sibling with a unique name, then a rename.

use std::fs::{self, OpenOptions};
use std::hash::{BuildHasher, Hasher};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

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

/// A unique name beside `path`: `.<name>.<pid>.<n>.<random>.tmp`, so concurrent writers never share one.
fn unique_sibling(path: &Path) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let dir = path.parent().unwrap_or(Path::new("."));
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // RandomState is seeded randomly per process; mixing in the counter gives a fresh value per call.
    let n = N.fetch_add(1, Ordering::Relaxed);
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(n);
    dir.join(format!(".{name}.{}.{n}.{:016x}.tmp", std::process::id(), h.finish()))
}

/// A temporary path removed (file or directory) when dropped, unless kept.
#[derive(Debug)]
pub struct TempPath {
    path: PathBuf,
    kept: bool,
}

impl TempPath {
    /// A fresh unique path beside `path`, in the same directory (so a rename onto `path` is atomic). Nothing is
    /// created.
    pub fn sibling_of(path: &Path) -> TempPath {
        TempPath { path: unique_sibling(path), kept: false }
    }

    /// The path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Keeps the path: it was renamed into place, or is wanted.
    pub fn keep(mut self) {
        self.kept = true;
    }
}

impl Drop for TempPath {
    fn drop(&mut self) {
        if !self.kept {
            let _ = fs::remove_dir_all(&self.path).or_else(|_| fs::remove_file(&self.path));
        }
    }
}

/// Writes `bytes` to `path` atomically, creating its directory; an existing file keeps its permissions.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), WriteError> {
    write_atomic_mode(path, bytes, Mode::Keep)
}

/// Writes `bytes` to `path` atomically with the given permissions, creating its directory.
pub fn write_atomic_mode(path: &Path, bytes: &[u8], mode: Mode) -> Result<(), WriteError> {
    let err = |source| WriteError { path: path.to_path_buf(), source };
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        fs::create_dir_all(dir).map_err(err)?;
    }
    let bits = match mode {
        Mode::Set(bits) => Some(bits),
        Mode::Keep => fs::metadata(path).ok().map(|m| m.permissions().mode() & 0o7777),
    };
    let tmp = TempPath::sibling_of(path);
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    if let Some(bits) = bits {
        opts.mode(bits);
    }
    let mut file = opts.open(tmp.path()).map_err(err)?;
    file.write_all(bytes).map_err(err)?;
    if let Some(bits) = bits {
        // The umask narrowed the mode given at creation.
        file.set_permissions(fs::Permissions::from_mode(bits)).map_err(err)?;
    }
    file.sync_all().map_err(err)?;
    fs::rename(tmp.path(), path).map_err(err)?;
    tmp.keep();
    Ok(())
}

/// Whether `path` is a regular file with an execute bit.
pub fn is_executable(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}
