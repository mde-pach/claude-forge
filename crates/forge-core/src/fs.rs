//! Files Forge writes: whole files that readers never see half-done (a temporary sibling with a unique name, then a
//! rename), lines appended to a log in one write, and the cross-process lock of a file. Under the state and cache
//! roots everything is private (spec 12.44): files `0600` (`0700` for an executable), directories `0700`.

use std::fs::{self, File, TryLockError};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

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

impl WriteError {
    fn at(path: &Path) -> impl FnOnce(io::Error) -> WriteError + '_ {
        move |source| WriteError { path: path.to_path_buf(), source }
    }
}

/// The permissions a written file gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// A project's file: an existing file's own permissions; for a new file, `0666` less the umask.
    Keep,
    /// A project's executable: `0755`.
    Executable,
    /// Forge's own file under the state or cache root: `0600`, its missing directories made `0700`.
    Private,
    /// Forge's own executable under the cache root (a launcher): `0700`, its missing directories made `0700`.
    PrivateExecutable,
}

impl Mode {
    fn private(self) -> bool {
        matches!(self, Mode::Private | Mode::PrivateExecutable)
    }
}

/// The mode of a directory Forge makes under its state and cache roots.
const PRIVATE_DIR: u32 = 0o700;
/// The mode of a file Forge writes there.
const PRIVATE_FILE: u32 = 0o600;

/// Creates `dir` and its missing parents, each readable by the user only (`0700`), and makes `dir` itself `0700`
/// when it already existed: what Forge keeps there is the user's alone.
pub fn private_dir(dir: &Path) -> Result<(), WriteError> {
    fs::DirBuilder::new().recursive(true).mode(PRIVATE_DIR).create(dir).map_err(WriteError::at(dir))?;
    let meta = fs::metadata(dir).map_err(WriteError::at(dir))?;
    if meta.permissions().mode() & 0o777 != PRIVATE_DIR {
        fs::set_permissions(dir, fs::Permissions::from_mode(PRIVATE_DIR)).map_err(WriteError::at(dir))?;
    }
    Ok(())
}

/// Writes `bytes` to `path` atomically with `mode`, creating its directory.
pub fn write_atomic(path: &Path, bytes: &[u8], mode: Mode) -> Result<(), WriteError> {
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    if mode.private() {
        private_dir(dir)?;
    } else {
        fs::create_dir_all(dir).map_err(WriteError::at(dir))?;
    }
    let bits = match mode {
        Mode::Keep => fs::metadata(path).ok().map(|m| m.permissions().mode() & 0o7777),
        Mode::Executable => Some(0o755),
        Mode::Private => Some(PRIVATE_FILE),
        Mode::PrivateExecutable => Some(PRIVATE_DIR),
    };
    // A new file under `Keep` gets `0666` less the umask, as `File::create` gives.
    let mut tmp = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(bits.unwrap_or(0o666)))
        .tempfile_in(dir)
        .map_err(WriteError::at(dir))?;
    tmp.write_all(bytes).map_err(WriteError::at(path))?;
    if let Some(bits) = bits {
        // The umask narrowed the mode given at creation.
        tmp.as_file().set_permissions(fs::Permissions::from_mode(bits)).map_err(WriteError::at(path))?;
    }
    tmp.as_file().sync_all().map_err(WriteError::at(path))?;
    tmp.persist(path).map_err(|e| WriteError::at(path)(e.error))?;
    Ok(())
}

/// Copies `src` to `dst` privately (`0600`, its missing directories `0700`), whole: through a temporary sibling with a
/// unique name and a rename. A copy Forge makes for itself (a snapshot's file): not synced to the disk.
pub fn copy_private(src: &Path, dst: &Path) -> Result<(), WriteError> {
    let dir = dst.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    private_dir(dir)?;
    let mut tmp = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(PRIVATE_FILE))
        .tempfile_in(dir)
        .map_err(WriteError::at(dir))?;
    io::copy(&mut File::open(src).map_err(WriteError::at(src))?, &mut tmp).map_err(WriteError::at(dst))?;
    tmp.persist(dst).map_err(|e| WriteError::at(dst)(e.error))?;
    Ok(())
}

/// A file's text, its bytes read lossily; `None` when it cannot be read.
pub fn read_lossy(path: &Path) -> Option<String> {
    fs::read(path).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// Makes `link` a symbolic link to `target`, its missing directories made; an error when something is there. In a
/// tree Forge builds for a run; [`symlink_atomic`] is for a link others read.
pub fn symlink(link: &Path, target: &Path) -> io::Result<()> {
    if let Some(dir) = link.parent() {
        fs::create_dir_all(dir)?;
    }
    std::os::unix::fs::symlink(target, link)
}

/// Makes `link` a symbolic link to `target` atomically (made beside it under a unique name, then renamed over what
/// is there), its missing directories made `0700`; nothing when it already is one.
pub fn symlink_atomic(link: &Path, target: &Path) -> Result<(), WriteError> {
    if fs::read_link(link).is_ok_and(|t| t == target) {
        return Ok(());
    }
    let dir = link.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    private_dir(dir)?;
    let tmp = tempfile::Builder::new().make_in(dir, |p| symlink(p, target)).map_err(WriteError::at(dir))?;
    tmp.persist(link).map_err(|e| WriteError::at(link)(e.error))?;
    Ok(())
}

/// `path` opened for appending, created privately (`0600`, its missing directories `0700`).
pub fn open_append(path: &Path) -> Result<File, WriteError> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        private_dir(dir)?;
    }
    fs::OpenOptions::new().create(true).append(true).mode(PRIVATE_FILE).open(path).map_err(WriteError::at(path))
}

/// Appends `lines` to the log at `path` (created as [`open_append`] does), each ended by a newline, in one write:
/// the lines of concurrent processes never interleave.
pub fn append(path: &Path, lines: &[String]) -> Result<(), WriteError> {
    if lines.is_empty() {
        return Ok(());
    }
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    open_append(path)?.write_all(text.as_bytes()).map_err(WriteError::at(path))
}

/// The pause between two tries of a lock another process holds.
const LOCK_POLL: Duration = Duration::from_millis(20);

/// A cross-process lock could not be taken.
#[derive(Debug, thiserror::Error)]
pub enum LockError {
    /// Another process held it past the wait.
    #[error("{} is held by another Forge process", path.display())]
    Locked {
        /// The lock file.
        path: PathBuf,
    },
    /// The lock file could not be made or locked.
    #[error("cannot lock {}: {source}", path.display())]
    Io {
        /// The lock file.
        path: PathBuf,
        /// Why.
        #[source]
        source: io::Error,
    },
}

/// An exclusive lock across processes (and threads) on a lock file: for a file or directory, `.<name>.lock` beside
/// it ([`Lock::of`]). The system releases it when its holder exits, so a dead holder never keeps it.
#[derive(Debug)]
pub struct Lock {
    _file: File,
}

impl Lock {
    /// The lock file of `path`: `.<name>.lock` in its directory.
    pub fn file_of(path: &Path) -> PathBuf {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        path.with_file_name(format!(".{name}.lock"))
    }

    /// Takes the lock of `path` (its lock file [`Lock::file_of`]), waiting up to `wait` for another holder to release
    /// it (`Duration::ZERO`: one try). Released when dropped.
    pub fn of(path: &Path, wait: Duration) -> Result<Lock, LockError> {
        Lock::take(&Lock::file_of(path), wait)
    }

    /// Takes the lock on the lock file `file_path` itself, made private when absent, waiting as [`Lock::of`] does.
    pub fn take(file_path: &Path, wait: Duration) -> Result<Lock, LockError> {
        let io = |source| LockError::Io { path: file_path.to_path_buf(), source };
        if let Some(dir) = file_path.parent() {
            private_dir(dir).map_err(|e| io(e.source))?;
        }
        let file = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(PRIVATE_FILE)
            .open(file_path)
            .map_err(io)?;
        let until = Instant::now() + wait;
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(Lock { _file: file }),
                Err(TryLockError::Error(e)) => return Err(io(e)),
                Err(TryLockError::WouldBlock) if Instant::now() >= until => {
                    return Err(LockError::Locked { path: file_path.to_path_buf() });
                }
                Err(TryLockError::WouldBlock) => std::thread::sleep(LOCK_POLL),
            }
        }
    }
}

/// A file's bytes, `None` when it does not exist.
pub fn read_optional(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// When `path` itself (a symbolic link not followed) was last modified, since the Unix epoch; `None` when it does not
/// exist, or before the epoch.
pub fn modified(path: &Path) -> Option<Duration> {
    fs::symlink_metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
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
