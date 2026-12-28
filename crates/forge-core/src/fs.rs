//! Files Forge writes: whole files that readers never see half-done (a temporary sibling with a unique name, then a
//! rename), lines appended to a log in one write, and the cross-process lock of a file. Under the state and cache
//! roots everything is private (spec 12.44): files `0600` (`0700` for an executable), directories `0700`. A project's
//! or a person's file is written where its path leads ([`led_to`], [`led_to_within`]), so a link stays one; Forge's own
//! file takes the place of a link.

use std::ffi::OsStr;
use std::fs::{self, File, TryLockError};
use std::io::{self, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::world::home::physically;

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
    /// The error of writing `path`, for `map_err`.
    pub fn at(path: &Path) -> impl FnOnce(io::Error) -> WriteError + '_ {
        move |source| WriteError { path: path.to_path_buf(), source }
    }
}

/// A file could not be read.
#[derive(Debug, thiserror::Error)]
#[error("cannot read {}: {source}", path.display())]
pub struct ReadError {
    /// The file.
    pub path: PathBuf,
    /// Why.
    #[source]
    pub source: io::Error,
}

impl ReadError {
    /// The error of reading `path`, for `map_err`.
    pub fn at(path: &Path) -> impl FnOnce(io::Error) -> ReadError + '_ {
        move |source| ReadError { path: path.to_path_buf(), source }
    }
}

/// A file or directory could not be read, found or changed.
#[derive(Debug, thiserror::Error)]
#[error("{}: {source}", path.display())]
pub struct PathError {
    /// Where.
    pub path: PathBuf,
    /// Why.
    #[source]
    pub source: io::Error,
}

impl PathError {
    /// The error of an operation at `path`, for `map_err`.
    pub fn at(path: &Path) -> impl FnOnce(io::Error) -> PathError + '_ {
        move |source| PathError { path: path.to_path_buf(), source }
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

/// The symbolic links [`led_to`] goes through at most, as Linux does.
const MAX_LINKS: usize = 40;

/// The file `path` leads to: itself, or what the symbolic link there names, link after link, whether it exists or not;
/// an error where the links lead back to themselves.
pub fn led_to(path: &Path) -> io::Result<PathBuf> {
    let mut at = path.to_path_buf();
    for _ in 0..=MAX_LINKS {
        match fs::read_link(&at) {
            Ok(to) => at = at.parent().unwrap_or(Path::new("")).join(to),
            Err(_) => return Ok(at),
        }
    }
    Err(io::Error::other("it is a symbolic link that leads back to itself"))
}

/// The file `path` leads to ([`led_to`]), its directories' links resolved; an error where it is outside `root`: what is
/// written was judged as a file of `root`.
pub fn led_to_within(path: &Path, root: &Path) -> io::Result<PathBuf> {
    let at = physically(&led_to(path)?);
    // `..` is left where a directory before it does not exist: where that leads cannot be told
    if at.starts_with(physically(root)) && !at.components().any(|c| c == Component::ParentDir) {
        return Ok(at);
    }
    Err(io::Error::other(format!(
        "a symbolic link leads it to {}, outside {}; make it a file, or a link inside",
        at.display(),
        root.display()
    )))
}

/// [`write_atomic`] of a file of `root`, refused where its path leads outside it ([`led_to_within`]).
pub fn write_within(root: &Path, path: &Path, bytes: &[u8], mode: Mode) -> Result<(), WriteError> {
    write_atomic(&led_to_within(path, root).map_err(WriteError::at(path))?, bytes, mode)
}

/// How the name of a file [`write_atomic`] has not finished starts.
const HALF_WRITTEN: &str = ".forge-tmp-";

/// Deletes from `dir` what a [`write_atomic`] that was killed left there. For the one who writes there: another's write
/// in progress would lose its file.
pub fn remove_half_written(dir: &Path) {
    let names = fs::read_dir(dir).into_iter().flatten().flatten();
    for left in names.filter(|e| e.file_name().as_encoded_bytes().starts_with(HALF_WRITTEN.as_bytes())) {
        let _ = fs::remove_file(left.path());
    }
}

/// Writes `bytes` to `path` atomically with `mode`, creating its directory. A project's or a person's file is written
/// where `path` leads ([`led_to`]); Forge's own replaces what is at `path`, a link too.
pub fn write_atomic(path: &Path, bytes: &[u8], mode: Mode) -> Result<(), WriteError> {
    let path = &if mode.private() { path.to_path_buf() } else { led_to(path).map_err(WriteError::at(path))? };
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
        .prefix(HALF_WRITTEN)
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

/// What git keeps of a path: a file's bytes, or a symbolic link's text, whatever it points to (08.70).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held {
    /// A file, with its bytes.
    File(Vec<u8>),
    /// A symbolic link, with the path it is written with.
    Link(Vec<u8>),
}

impl Held {
    /// The content.
    pub fn bytes(&self) -> &[u8] {
        match self {
            Held::File(bytes) | Held::Link(bytes) => bytes,
        }
    }

    /// Writes a copy of it at `path`, its missing directories made (0700 and 0600: only this user reads it), whole for
    /// whoever reads it meanwhile; a copy is not worth waiting for the disk.
    pub fn write(&self, path: &Path) -> Result<(), WriteError> {
        if Content::read(path).held().as_ref() == Some(self) {
            return Ok(());
        }
        match self {
            Held::File(bytes) => {
                let dir = path.parent().unwrap_or(Path::new("."));
                private_dir(dir)?;
                let mut tmp = tempfile::Builder::new().tempfile_in(dir).map_err(WriteError::at(dir))?;
                tmp.write_all(bytes).map_err(WriteError::at(path))?;
                tmp.persist(path).map(drop).map_err(|e| WriteError::at(path)(e.error))
            }
            Held::Link(text) => {
                let _ = fs::remove_file(path);
                symlink(path, Path::new(OsStr::from_bytes(text))).map_err(WriteError::at(path))
            }
        }
    }
}

/// What a path of a working tree holds now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    /// No file is there (a directory is none).
    Absent,
    /// This.
    Held(Held),
    /// A file is there and cannot be read.
    Unreadable,
}

impl Content {
    /// What `path` holds.
    pub fn read(path: &Path) -> Content {
        let read = match fs::symlink_metadata(path) {
            Ok(m) if m.is_symlink() => fs::read_link(path).map(|to| Held::Link(to.into_os_string().into_vec())),
            Ok(m) if m.is_file() => fs::read(path).map(Held::File),
            Ok(_) => return Content::Absent,
            Err(e) => Err(e),
        };
        match read {
            Ok(held) => Content::Held(held),
            Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => Content::Absent,
            Err(_) => Content::Unreadable,
        }
    }

    /// What is held, when there is something to read.
    pub fn held(self) -> Option<Held> {
        match self {
            Content::Held(held) => Some(held),
            Content::Absent | Content::Unreadable => None,
        }
    }

    /// Its text, read lossily, when there is something to read.
    pub fn text(self) -> Option<String> {
        self.held().map(|h| String::from_utf8_lossy(h.bytes()).into_owned())
    }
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

/// A directory held by what reads it (a shared lock on the directory itself, so nothing is written in or beside it):
/// while any process holds it, [`drop_unheld`] leaves it. The system releases it when its holder exits.
#[derive(Debug)]
pub struct HeldDir {
    _dir: File,
}

impl HeldDir {
    /// Holds `dir`; `None` when it is not there (any more).
    pub fn of(dir: &Path) -> io::Result<Option<HeldDir>> {
        let opened = match File::open(dir) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        opened.lock_shared()?;
        // dropped between its opening and the lock: another directory may have its name
        let held = opened.metadata()?;
        let same = fs::metadata(dir).is_ok_and(|now| now.dev() == held.dev() && now.ino() == held.ino());
        Ok(same.then_some(HeldDir { _dir: opened }))
    }
}

/// Removes the directory `dir` unless a process holds it ([`HeldDir`]) or `wanted` says, once nothing can take hold of
/// it, that it is still of use.
pub fn drop_unheld(dir: &Path, wanted: impl FnOnce() -> bool) -> Result<(), WriteError> {
    let opened = match File::open(dir) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(WriteError::at(dir)(e)),
    };
    match opened.try_lock() {
        Ok(()) if wanted() => Ok(()),
        Ok(()) => match fs::remove_dir_all(dir) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(WriteError::at(dir)(e)),
            _ => Ok(()),
        },
        Err(TryLockError::WouldBlock) => Ok(()),
        Err(TryLockError::Error(e)) => Err(WriteError::at(dir)(e)),
    }
}

/// The errors of reading where there is no file.
const NO_FILE: [io::ErrorKind; 3] =
    [io::ErrorKind::NotFound, io::ErrorKind::IsADirectory, io::ErrorKind::NotADirectory];

/// A file's bytes; `None` when there is no file at `path` (nothing, a directory, or a path through a file).
pub fn read_optional(path: &Path) -> Result<Option<Vec<u8>>, ReadError> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if NO_FILE.contains(&e.kind()) => Ok(None),
        Err(e) => Err(ReadError::at(path)(e)),
    }
}

/// A file's text, as [`read_optional`] reads it; one that is not UTF-8 is an error.
pub fn read_optional_text(path: &Path) -> Result<Option<String>, ReadError> {
    let Some(bytes) = read_optional(path)? else { return Ok(None) };
    let text = String::from_utf8(bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e));
    text.map(Some).map_err(ReadError::at(path))
}

/// When `path` itself (a symbolic link not followed) was last modified, since the Unix epoch; `None` when it does not
/// exist, or before the epoch.
pub fn modified(path: &Path) -> Option<Duration> {
    fs::symlink_metadata(path).and_then(|m| m.modified()).ok().and_then(since_epoch)
}

/// How far behind the clock a file system may stamp what is written now: it takes the time of the kernel's last tick.
const TICK: Duration = Duration::from_millis(10);

/// Whether the file at `path` was written at `time` or after it.
pub fn written_since(path: &Path, time: SystemTime) -> bool {
    fs::metadata(path).and_then(|m| m.modified()).is_ok_and(|at| at + TICK >= time)
}

fn since_epoch(t: SystemTime) -> Option<Duration> {
    t.duration_since(UNIX_EPOCH).ok()
}

/// What the file system says of a file without reading it (03.65): a file with the same identity holds the same bytes,
/// unless it was modified again within the resolution of the clock that stamps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    /// Its size in bytes.
    pub len: u64,
    /// Its modification time, in nanoseconds since the epoch.
    pub modified_ns: u64,
    /// Its status change time, in nanoseconds since the epoch.
    pub changed_ns: u64,
    /// Its inode.
    pub inode: u64,
    /// Its mode bits.
    pub mode: u32,
}

impl Identity {
    /// The identity of the file or directory `path` leads to; `None` when there is none.
    pub fn of(path: &Path) -> Option<Identity> {
        fs::metadata(path).ok().map(|m| Identity::read(&m))
    }

    /// The identity of what is at `path` itself, a symbolic link not followed; `None` when nothing is.
    pub fn of_entry(path: &Path) -> Option<Identity> {
        fs::symlink_metadata(path).ok().map(|m| Identity::read(&m))
    }

    fn read(m: &fs::Metadata) -> Identity {
        let changed = Duration::new(u64::try_from(m.ctime()).unwrap_or(0), u32::try_from(m.ctime_nsec()).unwrap_or(0));
        let ns = |t: Duration| u64::try_from(t.as_nanos()).unwrap_or(u64::MAX);
        Identity {
            len: m.len(),
            modified_ns: m.modified().ok().and_then(since_epoch).map_or(0, ns),
            changed_ns: ns(changed),
            inode: m.ino(),
            mode: m.mode(),
        }
    }
}

/// Whether `a` and `b`, where something is, are one place to write at, whatever their paths: one folder and one entry of
/// it, a link there being that entry and not what it names.
pub fn is_same_place(a: &Path, b: &Path) -> bool {
    let id = |m: fs::Metadata| (m.dev(), m.ino());
    let place = |path: &Path| Some((id(fs::metadata(path.parent()?).ok()?), id(fs::symlink_metadata(path).ok()?)));
    place(a).is_some_and(|a| Some(a) == place(b))
}

/// Whether `path` is a regular file with an execute bit.
pub fn is_executable(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// The bytes of `src` with each `from` of `texts` replaced by its `to`, those of a file that is not UTF-8 as well.
pub fn read_replacing<'t>(src: &Path, texts: impl IntoIterator<Item = (&'t str, &'t str)>) -> io::Result<Vec<u8>> {
    let replaced = |bytes: Vec<u8>, (from, to): (&str, &str)| replace_bytes(&bytes, from.as_bytes(), to.as_bytes());
    Ok(texts.into_iter().fold(fs::read(src)?, replaced))
}

/// Copies `src` to `dst` (its directory made) as [`read_replacing`] reads it.
pub fn copy_replacing<'t>(
    src: &Path,
    dst: &Path,
    texts: impl IntoIterator<Item = (&'t str, &'t str)>,
) -> Result<(), (PathBuf, io::Error)> {
    let bytes = read_replacing(src, texts).map_err(|e| (src.to_path_buf(), e))?;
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
