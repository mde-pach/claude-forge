//! The one writer (design rule 11, ARCHITECTURE.md): it performs a change set's changes, each atomically, then writes the record
//! last (10.54). Nothing else in Forge writes a file Forge owns.

use std::io;
use std::path::{Path, PathBuf};

use forge_core::fs::{Lock, Mode, write_atomic};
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

fn current(path: &Path) -> io::Result<Option<String>> {
    match std::fs::read(path) {
        Ok(b) => Ok(Some(String::from_utf8_lossy(&b).into_owned())),
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::IsADirectory) => Ok(None),
        Err(e) => Err(e),
    }
}

fn perform(c: &Change, abs: &Path) -> io::Result<()> {
    let into = |e: forge_core::fs::WriteError| e.source;
    match &c.after {
        After::Text { text, mode: FileMode::Plain } => write_atomic(abs, text.as_bytes(), Mode::Keep).map_err(into),
        After::Text { text, mode: FileMode::Executable } => {
            write_atomic(abs, text.as_bytes(), Mode::Executable).map_err(into)
        }
        After::Deleted => gone(std::fs::remove_file(abs)),
        After::DirDeleted => gone(std::fs::remove_dir_all(abs)),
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
    if current(&path).ok().flatten() != text {
        let res = match text {
            Some(t) => write_atomic(&path, t.as_bytes(), Mode::Keep).map_err(|e| e.source),
            None => gone(std::fs::remove_file(&path)),
        };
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
            match current(&abs) {
                Ok(now) if now == c.before => {}
                Ok(_) => {
                    return (done.clone(), Some(WriteError::Changed { path: c.path.clone(), written: done.len() }));
                }
                Err(source) => {
                    return (done.clone(), Some(WriteError::Failed { path: abs, source, written: done.len() }));
                }
            }
        }
        if let Err(source) = perform(c, &abs) {
            return (done.clone(), Some(WriteError::Failed { path: abs, source, written: done.len() }));
        }
        if matches!(c.after, After::Deleted | After::DirDeleted) {
            prune_forge_dirs(bases, &c.path);
        }
        done.push(c);
    }
    (done, None)
}

/// Writes the change set under `bases`: each change atomically, in path order, each checked against the file as
/// the diff read it; then the emptied `.forge/` directories go; then the record. A failure records what was written
/// before it.
pub fn write(cs: &ChangeSet, bases: &Bases, force: Force) -> Result<Written, WriteError> {
    if force == Force::No {
        let stuck: Vec<ArtifactPath> = cs.stuck().map(|c| c.path.clone()).collect();
        if !stuck.is_empty() {
            return Err(WriteError::Stopped { stuck });
        }
    }
    let (done, failure) = perform_all(cs.changes().iter(), bases);
    let record = cs.record_with(done.iter().copied());
    write_record(cs, bases, &record, &done)?;
    match failure {
        Some(e) => Err(e),
        None => Ok(Written { changes: done.len(), record }),
    }
}
