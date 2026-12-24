//! The journal of a write (10.89–10.91): what `apply` or `remove` is about to change, on disk before the first change
//! and gone after the last, so that a command stopped anywhere between leaves what the next one needs to finish. The
//! changes of a change set are recorded as far as they were made; a setup's are put back.
//!
//! One command writes at a time: the journal's lock is held from its first line to its deletion. INT, HUP and TERM wait
//! for that too, so only a kill leaves a journal.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use forge_core::fs::{Lock, LockError, Mode, private_dir, read_optional, remove_half_written, write_atomic};
use forge_core::hash::Sha256Hex;
use forge_core::state::STATE_WAIT;
use forge_core::world::World;
use forge_core::world::interrupt::Finish;
use serde::{Deserialize, Serialize};

use crate::artifact::Audience;
use crate::change::{After, Change, ChangeSet, RecordOp};
use crate::place::{ArtifactPath, Bases, PathError};
use crate::record::{Record, RecordError, Recorded, Wire, items_of, meta_of, wire};
use crate::write::{Snapshot, WriteError, write_records};

/// A write in progress.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) enum Journal {
    /// A change set's.
    Changes(Box<Changes>),
    /// An accepted setup's.
    Setup {
        /// Its title.
        title: String,
        /// The files it may change, as they were.
        files: Snapshot,
    },
}

/// A change set as it is being written.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Changes {
    /// The record's version keys once written.
    meta: Option<Wire>,
    /// The record changes that need no file.
    settle: Ops,
    /// The changes, in the order they are made.
    steps: Vec<Step>,
}

/// One change of a file or a directory.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    path: String,
    /// The hash of the file before it; `None`: there was none, or a directory is deleted.
    before: Option<Sha256Hex>,
    record: Ops,
}

/// Record changes: what each store gains and loses.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ops {
    add: Stores,
    remove: Stores,
}

/// Artifacts, by the store holding them.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stores {
    shared: Wire,
    machine: Wire,
}

impl Stores {
    fn of(items: &BTreeSet<(Audience, Recorded)>) -> Stores {
        let of = |audience| wire(None, items.iter().filter(|(a, _)| *a == audience).map(|(_, r)| r));
        Stores { shared: of(Audience::Shared), machine: of(Audience::Machine) }
    }

    fn items(self, bases: &Bases) -> Result<impl Iterator<Item = (Audience, Recorded)>, Vec<String>> {
        let shared = items_of(self.shared, bases, Audience::Shared)?.into_iter().map(|r| (Audience::Shared, r));
        let machine = items_of(self.machine, bases, Audience::Machine)?.into_iter().map(|r| (Audience::Machine, r));
        Ok(shared.chain(machine))
    }
}

impl Ops {
    /// What `ops` come to, whatever their order.
    fn of(ops: &[RecordOp]) -> Ops {
        let (mut add, mut remove) = (BTreeSet::new(), BTreeSet::new());
        for op in ops {
            let (to, from, item) = match op {
                RecordOp::Add(a, r) => (&mut add, &mut remove, (*a, r.clone())),
                RecordOp::Remove(a, r) => (&mut remove, &mut add, (*a, r.clone())),
            };
            from.remove(&item);
            to.insert(item);
        }
        Ops { add: Stores::of(&add), remove: Stores::of(&remove) }
    }

    fn read(self, bases: &Bases) -> Result<Vec<RecordOp>, Vec<String>> {
        let remove = self.remove.items(bases)?.map(|(a, r)| RecordOp::Remove(a, r));
        Ok(remove.chain(self.add.items(bases)?.map(|(a, r)| RecordOp::Add(a, r))).collect())
    }
}

impl Changes {
    /// The changes of `cs`.
    pub(crate) fn of(cs: &ChangeSet) -> Changes {
        let step = |c: &Change| Step {
            path: c.path.recorded(),
            before: c.before.as_ref().map(|text| Sha256Hex::of_bytes(text.as_bytes())),
            record: Ops::of(&c.record),
        };
        Changes {
            meta: cs.meta.as_ref().map(|meta| wire(Some(meta), [])),
            settle: Ops::of(&cs.settle),
            steps: cs.changes.iter().map(step).collect(),
        }
    }
}

/// A journal that cannot be written, or settled.
#[derive(Debug, thiserror::Error)]
pub enum JournalError {
    /// Another command is writing.
    #[error("another {} apply or remove is running here; run the command again when it is done", forge_core::PROGRAM)]
    Busy,
    /// A command that was stopped left its journal since this one started.
    #[error("an earlier apply or remove was stopped before it was done; run the command again")]
    Left,
    /// It cannot be read or written, or what it names cannot.
    #[error("{}: {source}", path.display())]
    Io {
        /// The file.
        path: PathBuf,
        /// Why.
        #[source]
        source: io::Error,
    },
    /// It is not one Forge writes.
    #[error("{}: {message}; what was being written is in it: look at the files it names, then delete it", path.display())]
    Unreadable {
        /// The journal.
        path: PathBuf,
        /// Why.
        message: String,
    },
    /// The record it completes cannot be read.
    #[error(transparent)]
    Record(#[from] RecordError),
    /// The record it completes cannot be written.
    #[error(transparent)]
    Write(#[from] Box<WriteError>),
}

impl JournalError {
    fn io(path: &Path) -> impl FnOnce(io::Error) -> JournalError + '_ {
        |source| JournalError::Io { path: path.to_owned(), source }
    }
}

/// The journal's lock, taken.
fn lock(path: &Path) -> Result<Lock, JournalError> {
    Lock::of(path, STATE_WAIT).map_err(|e| match e {
        LockError::Locked { .. } => JournalError::Busy,
        LockError::Io { path, source } => JournalError::Io { path, source },
    })
}

/// A write with its journal on disk: the signals wait until it is dropped.
pub(crate) struct Writing {
    path: PathBuf,
    // dropped in this order: the process may end with the last
    _lock: Lock,
    _signals: Finish,
}

impl Writing {
    /// Puts `journal` on disk: what it says may be changed from now on.
    pub(crate) fn start(world: &World, bases: &Bases, journal: &Journal) -> Result<Writing, JournalError> {
        let path = bases.journal().to_owned();
        let lock = lock(&path)?;
        if path.exists() {
            return Err(JournalError::Left);
        }
        let signals = Finish::start(world);
        let text = serde_json::to_vec(journal).expect("a journal's strings and lists serialize as JSON");
        write_atomic(&path, &text, Mode::Private).map_err(|e| JournalError::io(&path)(e.source))?;
        Ok(Writing { path, _lock: lock, _signals: signals })
    }

    /// Everything it says is done or put back: the journal goes.
    pub(crate) fn done(self) -> Result<(), JournalError> {
        std::fs::remove_file(&self.path).map_err(JournalError::io(&self.path))
    }
}

fn read(path: &Path) -> Result<Option<Journal>, JournalError> {
    let Some(text) = read_optional(path).map_err(|e| JournalError::io(path)(e.source))? else { return Ok(None) };
    serde_json::from_slice(&text)
        .map(Some)
        .map_err(|e| JournalError::Unreadable { path: path.to_owned(), message: e.to_string() })
}

/// Whether a command stopped before it was done left something to settle, and no other is writing now.
pub fn is_left(bases: &Bases) -> bool {
    let path = bases.journal();
    path.exists() && Lock::of(path, std::time::Duration::ZERO).is_ok()
}

/// Settles what a stopped command left (10.90, 10.91): the changes it made are recorded, a setup's are put back. What
/// it did, for the person; `None`: there was nothing.
pub fn settle(world: &World, bases: &Bases) -> Result<Option<String>, JournalError> {
    let path = bases.journal();
    if !path.exists() {
        return Ok(None);
    }
    let _lock = lock(path)?;
    let Some(journal) = read(path)? else { return Ok(None) };
    let _signals = Finish::start(world);
    let said = match journal {
        Journal::Changes(changes) => settle_changes(*changes, bases)?,
        Journal::Setup { title, files } => put_back(&title, &files, bases)?,
    };
    std::fs::remove_file(path).map_err(JournalError::io(path))?;
    Ok(Some(said))
}

/// Records the changes that were made: those whose file is no longer as it was before them.
fn settle_changes(changes: Changes, bases: &Bases) -> Result<String, JournalError> {
    let unreadable = |problems: Vec<String>| JournalError::Unreadable {
        path: bases.journal().to_owned(),
        message: problems.join("; "),
    };
    let refused = |e: PathError| unreadable(vec![e.to_string()]);
    let mut ops = changes.settle.read(bases).map_err(unreadable)?;
    let mut made: Vec<String> = Vec::new();
    let half_written = |path: &ArtifactPath| {
        if let Some(dir) = bases.led_to(path).ok().as_deref().and_then(Path::parent) {
            remove_half_written(dir);
        }
    };
    half_written(&bases.shared_record_path());
    for step in changes.steps {
        let path = ArtifactPath::parse_recorded(&step.path, bases.level()).map_err(refused)?;
        let abs = bases.abs(&path);
        half_written(&path);
        let record = step.record.read(bases).map_err(unreadable)?;
        let is_made = if record.iter().any(|op| matches!(op.recorded(), Recorded::Runtime { .. })) {
            !abs.exists()
        } else {
            let now = read_optional(&abs).map_err(|e| JournalError::io(&abs)(e.source))?;
            now.map(|bytes| Sha256Hex::of_bytes(&bytes)) != step.before
        };
        if is_made {
            ops.extend(record);
            made.push(step.path);
        }
    }
    let meta = changes.meta.map(|wire| meta_of(wire, bases)).transpose().map_err(unreadable)?.flatten();
    let record = Record::read(bases)?;
    write_records(bases, &record, meta.as_ref(), &ops).map_err(Box::new)?;
    let what =
        if made.is_empty() { "it had changed nothing".to_owned() } else { format!("recorded {}", made.join(", ")) };
    Ok(format!("an earlier apply or remove was stopped before it was done: {what}"))
}

/// Puts a setup's files back; one holding neither what it held nor what the setup's edits wrote is kept first, as what
/// is in it may be the person's.
fn put_back(title: &str, files: &Snapshot, bases: &Bases) -> Result<String, JournalError> {
    let changed = files.changed(bases);
    let dir = bases.journal().with_file_name("kept");
    let mut kept = Vec::new();
    for (path, bytes) in files.not_forges(bases) {
        let at = dir.join(&Sha256Hex::of_bytes(&bytes).as_str()[..16]).join(path.name());
        private_dir(&dir).map_err(|e| JournalError::io(&dir)(e.source))?;
        write_atomic(&at, &bytes, Mode::Private).map_err(|e| JournalError::io(&at)(e.source))?;
        kept.push(format!("{path} as it was found is kept at {}", at.display()));
    }
    let left = files.put_back(bases);
    let names: Vec<String> = changed.iter().map(ToString::to_string).collect();
    let mut said = format!("{title}: an earlier apply was stopped before it was done; put back {}", names.join(", "));
    if changed.is_empty() {
        said = format!("{title}: an earlier apply was stopped before it was done; it had changed nothing");
    }
    for more in kept {
        said.push_str(&format!("; {more}"));
    }
    if !left.is_empty() {
        said.push_str(&format!("; not put back: {}", left.join(", ")));
    }
    Ok(said)
}

/// Whether `c` leaves a text, and its hash: how a setup's file is known as the setup's own edit.
pub(crate) fn written_hash(c: &Change) -> Option<Sha256Hex> {
    match &c.after {
        After::Text { text, .. } => Some(Sha256Hex::of_bytes(text.as_bytes())),
        After::Deleted | After::DirDeleted => None,
    }
}
