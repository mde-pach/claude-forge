//! The one writer (design rule 11, ARCHITECTURE.md): it performs a change set's changes, each atomically, then writes the record
//! last (10.54). Nothing else in Forge writes a file Forge owns.

use std::fs::Permissions;
use std::io;
use std::path::{Path, PathBuf};

use forge_core::fs::{Lock, Mode, ReadError, led_to, read_optional, write_atomic};
use forge_core::state::STATE_WAIT;

use crate::artifact::FileMode;
use crate::change::{After, Change, ChangeSet};
use crate::place::{ArtifactPath, Bases, Root};
use crate::record::Record;

/// Whether stuck changes are written (10.5, 10.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Force {
    /// Stuck changes stop the write.
    No,
    /// Modified and not-Forge's files are overwritten (`--force`).
    Yes,
}

/// What a write did.
#[derive(Debug, Clone)]
pub struct Written {
    /// The changes written.
    pub changes: usize,
    /// The record as written.
    pub record: Record,
}

/// Why a write stopped.
#[derive(Debug, thiserror::Error)]
pub enum WriteError {
    /// Stuck changes and no `--force`: nothing was written (10.5).
    #[error("stopped. Re-run with --force to overwrite, or move the files away.")]
    Stopped {
        /// The stuck changes' paths.
        stuck: Vec<ArtifactPath>,
    },
    /// A file changed between the diff and the write: what was written before it is recorded.
    #[error("{path} changed while forge was writing; run the command again")]
    Changed {
        /// The file.
        path: ArtifactPath,
        /// The changes written before it.
        written: usize,
    },
    /// A write failed: what was written before it is recorded (10.12).
    #[error("{}: {source}", path.display())]
    Failed {
        /// The file.
        path: PathBuf,
        /// Why.
        #[source]
        source: io::Error,
        /// The changes written before it.
        written: usize,
    },
    /// The record could not be written.
    #[error("cannot write the record {}: {source}", path.display())]
    Record {
        /// The record.
        path: PathBuf,
        /// Why.
        #[source]
        source: io::Error,
    },
}

impl WriteError {
    /// The error of a file that could not be read before its write.
    fn from_read(e: ReadError, written: usize) -> WriteError {
        WriteError::Failed { path: e.path, source: e.source, written }
    }
}

/// Whether the file at `path` holds `text` (`None`: there is no file).
pub(crate) fn holds(path: &Path, text: Option<&str>) -> Result<bool, ReadError> {
    Ok(read_optional(path)?.as_deref() == text.map(str::as_bytes))
}

/// Files as they are before a setup changes them, byte for byte: what a failed one puts back (05.75).
pub(crate) struct Snapshot(Vec<Before>);

/// A file as it was.
struct Before {
    path: ArtifactPath,
    /// Where symbolic links led it, itself where it was none.
    at: PathBuf,
    /// What it held; `None`: there was no file.
    kept: Option<Kept>,
}

/// A file's bytes and permissions.
struct Kept {
    bytes: Vec<u8>,
    permissions: Permissions,
}

impl Snapshot {
    /// The files at `paths` now; an error where one could not be put back, as it cannot be read.
    pub(crate) fn of(paths: impl IntoIterator<Item = ArtifactPath>, bases: &Bases) -> Result<Snapshot, ReadError> {
        let keep = |path: ArtifactPath| {
            let abs = bases.abs(&path);
            let kept = match read_optional(&abs)? {
                Some(bytes) => {
                    let permissions = std::fs::metadata(&abs).map_err(ReadError::at(&abs))?.permissions();
                    Some(Kept { bytes, permissions })
                }
                None => None,
            };
            Ok(Before { at: led_to(&abs).map_err(ReadError::at(&abs))?, path, kept })
        };
        paths.into_iter().map(keep).collect::<Result<_, _>>().map(Snapshot)
    }

    /// The files that are no longer as they were (one that cannot be read is not).
    fn differing<'s>(&'s self, bases: &'s Bases) -> impl Iterator<Item = &'s Before> {
        self.0.iter().filter(|was| {
            !read_optional(&bases.abs(&was.path)).is_ok_and(|now| now.as_ref() == was.kept.as_ref().map(|k| &k.bytes))
        })
    }

    /// The files changed since.
    pub(crate) fn changed(&self, bases: &Bases) -> Vec<ArtifactPath> {
        self.differing(bases).map(|was| was.path.clone()).collect()
    }

    /// Puts every file back as it was; what could not be, each with why.
    pub(crate) fn put_back(&self, bases: &Bases) -> Vec<String> {
        let restore = |was: &Before| {
            let abs = bases.abs(&was.path);
            // the link there led to the file; one made since is not followed: what it leads to was never the file
            let (at, made) = match (abs.is_symlink(), was.at == abs) {
                (true, true) => (&abs, gone(std::fs::remove_file(&abs))),
                (true, false) => (&was.at, Ok(())),
                (false, _) => (&abs, Ok(())),
            };
            made.and_then(|()| match &was.kept {
                Some(k) => write_atomic(at, &k.bytes, Mode::Keep)
                    .map_err(|e| e.source)
                    .and_then(|()| std::fs::set_permissions(at, k.permissions.clone())),
                None => gone(std::fs::remove_file(at)),
            })
        };
        self.differing(bases).filter_map(|was| restore(was).err().map(|e| format!("{}: {e}", was.path))).collect()
    }
}

/// Where a change is made (10.86): the file its path leads to, or the directory it names, itself when it is a link.
fn place(c: &Change, bases: &Bases) -> io::Result<PathBuf> {
    match c.after {
        After::Text { .. } | After::Deleted => bases.led_to(&c.path),
        After::DirDeleted => bases.held_at(&c.path),
    }
}

fn perform(c: &Change, bases: &Bases) -> io::Result<()> {
    let at = place(c, bases)?;
    let write = |text: &str, mode| write_atomic(&at, text.as_bytes(), mode).map_err(|e| e.source);
    match &c.after {
        After::Text { text, mode: FileMode::Plain } => write(text, Mode::Keep),
        After::Text { text, mode: FileMode::Executable } => write(text, Mode::Executable),
        After::Deleted => gone(std::fs::remove_file(&at)),
        After::DirDeleted => gone(std::fs::remove_dir_all(&at)),
    }
}

/// A removal's result, a file already gone being removed.
fn gone(removed: io::Result<()>) -> io::Result<()> {
    match removed {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// The directories under `.forge/` a deletion emptied, deepest first, `.forge` itself included (10.14).
fn prune_forge_dirs(bases: &Bases, deleted: &ArtifactPath) {
    if !deleted.is_under(Root::Base, FORGE_DIR) {
        return;
    }
    let mut dir = bases.abs(deleted);
    let stop = bases.base().to_path_buf();
    while dir.pop() && dir != stop {
        if std::fs::remove_dir(&dir).is_err() {
            break;
        }
    }
}

/// Forge's directory in a repository.
const FORGE_DIR: &str = ".forge";

fn write_record(cs: &ChangeSet, bases: &Bases, record: &Record, done: &[&Change]) -> Result<(), WriteError> {
    // The shared record is the repository's file.
    let path = bases.shared_record();
    let text = record.render(cs.level()).0;
    if !holds(&path, text.as_deref()).unwrap_or(false) {
        let res = bases.led_to(&bases.shared_record_path()).and_then(|at| match text {
            Some(t) => write_atomic(&at, t.as_bytes(), Mode::Keep).map_err(|e| e.source),
            None => gone(std::fs::remove_file(&at)),
        });
        res.map_err(|source| WriteError::Record { path: path.clone(), source })?;
    }
    if let Some(p) = bases.machine_record() {
        write_machine_record(cs, bases, p, done)
            .map_err(|source| WriteError::Record { path: p.to_path_buf(), source })?;
    }
    Ok(())
}

/// The machine record is Forge's own state file (12.44): this write's record changes are made under its lock, on
/// the record as it is then, so another apply's entries written since this one read it are kept. A record that
/// cannot be read is an error, never emptied.
fn write_machine_record(cs: &ChangeSet, bases: &Bases, path: &Path, done: &[&Change]) -> io::Result<()> {
    let _lock = Lock::of(path, STATE_WAIT).map_err(io::Error::other)?;
    let mut items = Record::machine_now(path, bases).map_err(io::Error::other)?;
    let before = Record::render_machine(&items);
    cs.record_ops_on(&mut items, done.iter().copied());
    match Record::render_machine(&items) {
        text if text == before => Ok(()),
        Some(t) => write_atomic(path, t.as_bytes(), Mode::Private).map_err(|e| e.source),
        None => gone(std::fs::remove_file(path)),
    }
}

/// Performs changes in order, each checked against the file as the diff read it; stops at the first failure.
pub(crate) fn perform_all<'c>(
    changes: impl Iterator<Item = &'c Change>,
    bases: &Bases,
) -> (Vec<&'c Change>, Option<WriteError>) {
    let mut done: Vec<&Change> = Vec::new();
    for c in changes {
        let abs = bases.abs(&c.path);
        if !matches!(c.after, After::DirDeleted) {
            match holds(&abs, c.before.as_deref()) {
                Ok(true) => {}
                Ok(false) => {
                    return (done.clone(), Some(WriteError::Changed { path: c.path.clone(), written: done.len() }));
                }
                Err(e) => {
                    return (done.clone(), Some(WriteError::from_read(e, done.len())));
                }
            }
        }
        if let Err(source) = perform(c, bases) {
            return (done.clone(), Some(WriteError::Failed { path: abs, source, written: done.len() }));
        }
        if matches!(c.after, After::Deleted | After::DirDeleted) {
            prune_forge_dirs(bases, &c.path);
        }
        done.push(c);
    }
    (done, None)
}

/// Writes the change set under `bases`: none of it when a link leads a change out of the project (10.86); else each
/// change atomically, in path order, each checked against the file as the diff read it; then the emptied `.forge/`
/// directories go; then the record. A failure records what was written before it.
pub fn write(cs: &ChangeSet, bases: &Bases, force: Force) -> Result<Written, WriteError> {
    if force == Force::No {
        let stuck: Vec<ArtifactPath> = cs.stuck().map(|c| c.path.clone()).collect();
        if !stuck.is_empty() {
            return Err(WriteError::Stopped { stuck });
        }
    }
    for c in cs.changes() {
        place(c, bases).map_err(|source| WriteError::Failed { path: bases.abs(&c.path), source, written: 0 })?;
    }
    bases
        .led_to(&bases.shared_record_path())
        .map_err(|source| WriteError::Record { path: bases.shared_record(), source })?;
    let (done, failure) = perform_all(cs.changes().iter(), bases);
    let record = cs.record_with(done.iter().copied());
    write_record(cs, bases, &record, &done)?;
    match failure {
        Some(e) => Err(e),
        None => Ok(Written { changes: done.len(), record }),
    }
}
