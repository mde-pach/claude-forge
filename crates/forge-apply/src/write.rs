//! The one writer (design rule 11, ARCHITECTURE.md): under its [`crate::journal`], it performs a change set's changes,
//! each atomically, then writes the record (10.54, 10.89). Nothing else in Forge writes a file Forge owns.

use std::fs::Permissions;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use forge_core::fs::{Lock, Mode, ReadError, led_to, read_optional, write_atomic};
use forge_core::hash::Sha256Hex;
use forge_core::state::STATE_WAIT;
use forge_core::world::World;
use serde::{Deserialize, Serialize};

use crate::artifact::{FileMode, Meta};
use crate::change::{After, Change, ChangeSet, RecordOp, apply_ops};
use crate::journal::{Changes, Journal, JournalError, Writing};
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
    /// The journal could not be written, or another command is writing: nothing was written.
    #[error(transparent)]
    Journal(#[from] JournalError),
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

/// Files as they are before a setup changes them, byte for byte: what a failed or stopped one puts back (05.75, 10.91).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Snapshot(Vec<Before>);

/// A file as it was.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Before {
    /// Its recorded path.
    path: String,
    /// Where symbolic links led it, itself where it was none.
    at: PathBuf,
    /// What it held; `None`: there was no file.
    kept: Option<Held>,
    /// The hash of what the setup's own edit writes there; `None`: a command's to change.
    edit: Option<Sha256Hex>,
}

/// A file's bytes and permissions.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Held {
    bytes: Bytes,
    mode: u32,
}

/// A file's bytes, a text as one.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
enum Bytes {
    Text(String),
    Raw(Vec<u8>),
}

impl Bytes {
    fn of(bytes: Vec<u8>) -> Bytes {
        String::from_utf8(bytes).map_or_else(|e| Bytes::Raw(e.into_bytes()), Bytes::Text)
    }

    fn get(&self) -> &[u8] {
        match self {
            Bytes::Text(text) => text.as_bytes(),
            Bytes::Raw(bytes) => bytes,
        }
    }
}

impl Before {
    fn path(&self, bases: &Bases) -> Option<ArtifactPath> {
        ArtifactPath::parse_recorded(&self.path, bases.level()).ok()
    }
}

impl Snapshot {
    /// The files at `paths` now, each with the hash of what the setup's edit writes there; an error where one could not
    /// be put back, as it cannot be read.
    pub(crate) fn of(
        paths: impl IntoIterator<Item = (ArtifactPath, Option<Sha256Hex>)>,
        bases: &Bases,
    ) -> Result<Snapshot, ReadError> {
        let keep = |(path, edit): (ArtifactPath, Option<Sha256Hex>)| {
            let abs = bases.abs(&path);
            let kept = match read_optional(&abs)? {
                Some(bytes) => {
                    let mode = std::fs::metadata(&abs).map_err(ReadError::at(&abs))?.permissions().mode();
                    Some(Held { bytes: Bytes::of(bytes), mode })
                }
                None => None,
            };
            Ok(Before { at: led_to(&abs).map_err(ReadError::at(&abs))?, path: path.recorded(), kept, edit })
        };
        paths.into_iter().map(keep).collect::<Result<_, _>>().map(Snapshot)
    }

    /// The files that are no longer as they were (one that cannot be read is not), each with what it holds now.
    fn differing<'s>(&'s self, bases: &'s Bases) -> impl Iterator<Item = (&'s Before, ArtifactPath, Option<Vec<u8>>)> {
        self.0.iter().filter_map(|was| {
            let path = was.path(bases)?;
            let now = read_optional(&bases.abs(&path));
            let same = now.as_ref().is_ok_and(|now| now.as_deref() == was.kept.as_ref().map(|k| k.bytes.get()));
            (!same).then(|| (was, path, now.ok().flatten()))
        })
    }

    /// The files changed since.
    pub(crate) fn changed(&self, bases: &Bases) -> Vec<ArtifactPath> {
        self.differing(bases).map(|(_, path, _)| path).collect()
    }

    /// The files holding neither what they held nor what the setup's own edits write, and what they hold.
    pub(crate) fn not_forges(&self, bases: &Bases) -> Vec<(ArtifactPath, Vec<u8>)> {
        self.differing(bases)
            .filter_map(|(was, path, now)| {
                let now = now?;
                (was.edit != Some(Sha256Hex::of_bytes(&now))).then_some((path, now))
            })
            .collect()
    }

    /// Puts every file back as it was; what could not be, each with why.
    pub(crate) fn put_back(&self, bases: &Bases) -> Vec<String> {
        let restore = |was: &Before, path: &ArtifactPath| {
            let abs = bases.abs(path);
            // the link there led to the file; one made since is not followed: what it leads to was never the file
            let (at, made) = match (abs.is_symlink(), was.at == abs) {
                (true, true) => (&abs, gone(std::fs::remove_file(&abs))),
                (true, false) => (&was.at, Ok(())),
                (false, _) => (&abs, Ok(())),
            };
            made.and_then(|()| match &was.kept {
                Some(k) => write_atomic(at, k.bytes.get(), Mode::Keep)
                    .map_err(|e| e.source)
                    .and_then(|()| std::fs::set_permissions(at, Permissions::from_mode(k.mode))),
                None => gone(std::fs::remove_file(at)),
            })
        };
        self.differing(bases)
            .filter_map(|(was, path, _)| restore(was, &path).err().map(|e| format!("{path}: {e}")))
            .collect()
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

/// Writes both records: `ops` made on what `before` holds of the shared one, with `meta`, and on the machine record as it
/// is now.
pub(crate) fn write_records(
    bases: &Bases,
    before: &Record,
    meta: Option<&Meta>,
    ops: &[RecordOp],
) -> Result<Record, WriteError> {
    let mut items = before.items.clone();
    apply_ops(&mut items, ops);
    let meta = if items.is_empty() { None } else { meta.cloned() };
    let record = Record { meta, items, ..before.clone() };
    // The shared record is the repository's file.
    let path = bases.shared_record();
    let text = record.render(bases.level()).0;
    if !holds(&path, text.as_deref()).unwrap_or(false) {
        let res = bases.led_to(&bases.shared_record_path()).and_then(|at| match text {
            Some(t) => write_atomic(&at, t.as_bytes(), Mode::Keep).map_err(|e| e.source),
            None => gone(std::fs::remove_file(&at)),
        });
        res.map_err(|source| WriteError::Record { path: path.clone(), source })?;
    }
    if let Some(p) = bases.machine_record() {
        write_machine_record(ops, bases, p).map_err(|source| WriteError::Record { path: p.to_path_buf(), source })?;
    }
    Ok(record)
}

/// The machine record is Forge's own state file (12.44): this write's record changes are made under its lock, on
/// the record as it is then, so another apply's entries written since this one read it are kept. A record that
/// cannot be read is an error, never emptied.
fn write_machine_record(ops: &[RecordOp], bases: &Bases, path: &Path) -> io::Result<()> {
    let _lock = Lock::of(path, STATE_WAIT).map_err(io::Error::other)?;
    let mut items = Record::machine_now(path, bases).map_err(io::Error::other)?;
    let before = Record::render_machine(&items);
    apply_ops(&mut items, ops);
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
/// directories go; then the record. A failure records what was written before it; a signal waits for the record, and a
/// kill leaves the journal the next command records from (10.89, 10.90).
pub fn write(world: &World, cs: &ChangeSet, bases: &Bases, force: Force) -> Result<Written, WriteError> {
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
    let writing = Writing::start(world, bases, &Journal::Changes(Box::new(Changes::of(cs))))?;
    let (done, failure) = perform_all(cs.changes().iter(), bases);
    let ops: Vec<RecordOp> = cs.settle.iter().chain(done.iter().flat_map(|c| &c.record)).cloned().collect();
    let record = write_records(bases, &cs.before, cs.meta.as_ref(), &ops)?;
    writing.done()?;
    match failure {
        Some(e) => Err(e),
        None => Ok(Written { changes: done.len(), record }),
    }
}
