//! The one writer (design rule 11, ARCHITECTURE.md): under its [`crate::journal`], it performs a change set's changes,
//! each atomically, then writes the record (10.54, 10.89). Nothing else in Forge writes a file Forge owns.

use std::fs::Permissions;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use forge_core::fs::{Mode, ReadError, led_to, read_optional, write_atomic};
use forge_core::hash::Sha256Hex;
use forge_core::world::World;
use serde::{Deserialize, Serialize};

use crate::artifact::{Audience, FileMode};
use crate::change::{After, Change, ChangeSet, Ended};
use crate::journal::{Changes, Journal, JournalError, Turn};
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

/// What a write made, whole or not: what its command tells, and what is to commit (10.74).
#[derive(Debug, Clone, Default)]
pub struct Made {
    /// Each file or directory written or deleted, and whom it is for.
    pub changes: Vec<(ArtifactPath, Audience)>,
    /// Whether the shared (or user) record's bytes changed.
    pub record: bool,
}

/// Why a write stopped before its end.
#[derive(Debug, thiserror::Error)]
pub enum Halt {
    /// A file changed since the write began.
    #[error("{0} changed while forge was writing; run the command again")]
    Changed(ArtifactPath),
    /// A file could not be read, written or deleted.
    #[error("{}: {source}", path.display())]
    Failed {
        /// The file.
        path: PathBuf,
        /// Why.
        #[source]
        source: io::Error,
    },
    /// The record could not be written: the journal stays, and the next command records what was written (10.90).
    #[error("cannot write the record {}: {source}", path.display())]
    Record {
        /// The record.
        path: PathBuf,
        /// Why.
        #[source]
        source: io::Error,
    },
}

impl Halt {
    fn failed(path: PathBuf) -> impl FnOnce(io::Error) -> Halt {
        |source| Halt::Failed { path, source }
    }
}

impl From<ReadError> for Halt {
    fn from(e: ReadError) -> Halt {
        Halt::Failed { path: e.path, source: e.source }
    }
}

/// Why a change set is not written, or not whole.
#[derive(Debug, thiserror::Error)]
pub enum WriteError {
    /// Stuck changes and no `--force`: nothing was written (10.5).
    #[error("stopped. Re-run with --force to overwrite, or move the files away.")]
    Stopped {
        /// The stuck changes' paths.
        stuck: Vec<ArtifactPath>,
    },
    /// What it was planned on is no longer so: nothing was written, the change set is to be made again (10.95).
    #[error(transparent)]
    Stale(#[from] Stale),
    /// It ended before its end; what was written before is recorded (10.12).
    #[error("{why}")]
    Unfinished {
        /// What was written before.
        made: Made,
        /// Why it ended.
        why: Halt,
    },
    /// The journal could not be written, or another command is writing: nothing was written.
    #[error(transparent)]
    Journal(JournalError),
}

impl From<JournalError> for WriteError {
    /// A command stopped since the plan left a journal: it is settled before anything is planned on it.
    fn from(e: JournalError) -> WriteError {
        match e {
            JournalError::Left(path) => WriteError::Stale(Stale(path.display().to_string())),
            e => WriteError::Journal(e),
        }
    }
}

/// What a plan stands on changed since (10.95): the file, or the record.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0} changed while forge was planning; run the command again")]
pub struct Stale(pub String);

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

    /// The files.
    pub(crate) fn paths(&self, bases: &Bases) -> Vec<ArtifactPath> {
        self.0.iter().filter_map(|was| was.path(bases)).collect()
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

/// Deletes the file at `path`, where its links lead; one already gone is deleted.
pub(crate) fn delete(path: &ArtifactPath, bases: &Bases) -> io::Result<()> {
    gone(std::fs::remove_file(bases.led_to(path)?))
}

/// A removal's result, a file already gone being removed.
fn gone(removed: io::Result<()>) -> io::Result<()> {
    match removed {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// The directories under `.forge/` a deletion emptied, deepest first, `.forge` itself included (10.14).
pub(crate) fn prune_forge_dirs(bases: &Bases, deleted: &ArtifactPath) {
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

/// Writes both stores of `record` where they hold something else, under the journal's lock (12.44); whether the shared
/// one changed.
pub(crate) fn write_records(bases: &Bases, record: &Record) -> Result<bool, Halt> {
    let (shared, machine) = record.render(bases.level());
    // the shared record is the repository's file (10.86), the machine record Forge's own (12.44)
    let path = bases.shared_record();
    let changed = write_store(&path, shared, Mode::Keep, || bases.led_to(&bases.shared_record_path()))?;
    if let Some(path) = bases.machine_record() {
        write_store(path, machine, Mode::Private, || Ok(path.to_owned()))?;
    }
    Ok(changed)
}

/// Writes the store at `path`, which is at `place`, or deletes it when it lists nothing; whether it changed.
fn write_store(
    path: &Path,
    text: Option<String>,
    mode: Mode,
    place: impl FnOnce() -> io::Result<PathBuf>,
) -> Result<bool, Halt> {
    if holds(path, text.as_deref()).unwrap_or(false) {
        return Ok(false);
    }
    let written = place().and_then(|at| match text {
        Some(text) => write_atomic(&at, text.as_bytes(), mode).map_err(|e| e.source),
        None => gone(std::fs::remove_file(&at)),
    });
    written.map_err(|source| Halt::Record { path: path.to_owned(), source })?;
    Ok(true)
}

/// Performs changes in order, each checked against the file as the diff read it; stops at the first failure.
pub(crate) fn perform_all<'c>(
    changes: impl Iterator<Item = &'c Change>,
    bases: &Bases,
) -> (Vec<&'c Change>, Option<Halt>) {
    let mut done: Vec<&Change> = Vec::new();
    for c in changes {
        if let Err(halt) = checked(c, bases) {
            return (done, Some(halt));
        }
        done.push(c);
    }
    (done, None)
}

/// Performs `c` where its file is still as the diff read it.
fn checked(c: &Change, bases: &Bases) -> Result<(), Halt> {
    let abs = bases.abs(&c.path);
    if !matches!(c.after, After::DirDeleted) && !holds(&abs, c.before.as_deref())? {
        return Err(Halt::Changed(c.path.clone()));
    }
    perform(c, bases).map_err(Halt::failed(abs))?;
    if matches!(c.after, After::Deleted | After::DirDeleted) {
        prune_forge_dirs(bases, &c.path);
    }
    Ok(())
}

impl ChangeSet {
    /// What it was computed from that is no longer so: a record, or a file it read (10.95).
    fn stale(&self, bases: &Bases) -> Result<(), Stale> {
        if Record::read(bases).ok().as_ref() != Some(&self.before) {
            return Err(Stale(bases.shared_record_path().to_string()));
        }
        let now = |path: &ArtifactPath| read_optional(&bases.abs(path)).map(|b| b.map(|b| Sha256Hex::of_bytes(&b)));
        let changed = self.read.iter().find(|(path, was)| now(path).ok().as_ref() != Some(was));
        changed.map_or(Ok(()), |(path, _)| Err(Stale(path.to_string())))
    }
}

/// Writes the change set under `bases`: none of it when a link leads a change out of the project (10.86), or when what
/// it was computed from changed before this command could write (10.95); else each change atomically, in path order,
/// each checked against the file as the diff read it; then the emptied `.forge/` directories go; then the record. A
/// failure records what was written before it; a signal waits for the record, and a kill leaves the journal the next
/// command records from (10.89, 10.90).
pub fn write(world: &World, cs: &ChangeSet, bases: &Bases, force: Force) -> Result<Made, WriteError> {
    if force == Force::No {
        let stuck: Vec<ArtifactPath> = cs.stuck().map(|c| c.path.clone()).collect();
        if !stuck.is_empty() {
            return Err(WriteError::Stopped { stuck });
        }
    }
    let nothing = |why| WriteError::Unfinished { made: Made::default(), why };
    for c in cs.changes() {
        place(c, bases).map_err(Halt::failed(bases.abs(&c.path))).map_err(nothing)?;
    }
    let shared = bases.shared_record();
    let unwritable = |source| nothing(Halt::Record { path: shared.clone(), source });
    bases.led_to(&bases.shared_record_path()).map_err(unwritable)?;
    let turn = Turn::take(bases)?;
    cs.stale(bases)?;
    let record = read_optional(&shared).map_err(|e| nothing(e.into()))?;
    let writing = turn.start(world, &Journal::Changes(Box::new(Changes::of(cs, record.as_deref()))))?;
    let (done, halt) = perform_all(cs.changes().iter(), bases);
    // what needs no file is recorded, and told, by a whole write alone: the next plan finds it again
    let (ended, settle) = if halt.is_none() { (Ended::Whole, &*cs.settle) } else { (Ended::Partly, &[][..]) };
    let ops = settle.iter().chain(done.iter().flat_map(|c| &c.record));
    let written = write_records(bases, &cs.before.after(ops, cs.meta.as_ref(), ended));
    let made = |record| Made { changes: done.iter().map(|c| (c.path.clone(), c.audience)).collect(), record };
    let record = written.map_err(|why| WriteError::Unfinished { made: made(false), why })?;
    match writing.done().err().or(halt) {
        Some(why) => Err(WriteError::Unfinished { made: made(record), why }),
        None => Ok(made(record)),
    }
}
