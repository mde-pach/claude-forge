//! The change set (spec 10 "Change set"): the changes one diff found, the drift, and the record that results.
//! Apply, diff, status and remove read only this; nothing re-derives drift (10.45).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use forge_core::hash::Sha256Hex;
use forge_core::ids::ToolId;
use forge_packs::model::items::Level;
use serde_json::Value;

use crate::artifact::{Audience, Consent, FileMode, Meta, Ownership, Proposal};
use crate::place::ArtifactPath;
use crate::record::{Record, Recorded};
use forge_core::keypath::Segments;

/// What one change does to its file, typed (what reports name).
#[derive(Debug, Clone, PartialEq)]
pub enum Edit {
    /// An owned file written whole.
    WriteFile,
    /// An owned file deleted.
    DeleteFile,
    /// A settings entry added.
    AddEntry {
        /// Its path.
        key: Segments,
        /// Its value.
        value: Value,
    },
    /// A settings entry given the value Forge wants now (10.94).
    ReplaceEntry {
        /// Its path.
        key: Segments,
        /// Its value.
        value: Value,
    },
    /// A settings entry removed.
    RemoveEntry {
        /// Its path.
        key: Segments,
        /// Its value.
        value: Value,
    },
    /// The commit-time check's block added (or written again).
    AddBlock {
        /// The manager.
        manager: String,
    },
    /// The block taken out.
    RemoveBlock {
        /// The manager.
        manager: String,
    },
    /// An include line or owned key added (or created with its config).
    AddInclude {
        /// The tool.
        tool: ToolId,
        /// The keys.
        keys: Vec<(Segments, Value)>,
    },
    /// An include line or owned key taken out.
    RemoveInclude {
        /// The tool.
        tool: String,
        /// The key.
        key: Segments,
        /// Its value.
        value: Value,
    },
    /// A runtime directory deleted.
    DeleteRuntime,
}

/// What a change leaves at its path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum After {
    /// This text, with these permissions.
    Text {
        /// The bytes.
        text: String,
        /// The permissions.
        mode: FileMode,
    },
    /// No file.
    Deleted,
    /// No directory (a runtime directory).
    DirDeleted,
}

impl After {
    /// The text left, if any.
    pub fn text(&self) -> Option<&str> {
        match self {
            After::Text { text, .. } => Some(text),
            After::Deleted | After::DirDeleted => None,
        }
    }
}

impl fmt::Display for Edit {
    /// What the change does, as reports name it (`add <key>`, `remove <tool> include`).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Edit::WriteFile => f.write_str("write"),
            Edit::DeleteFile => f.write_str("delete"),
            Edit::AddEntry { key, .. } => write!(f, "add {}", key),
            Edit::ReplaceEntry { key, .. } => write!(f, "change {}", key),
            Edit::RemoveEntry { key, .. } => write!(f, "remove {}", key),
            Edit::AddBlock { manager } => write!(f, "add {manager} block"),
            Edit::RemoveBlock { manager } => write!(f, "remove {manager} block"),
            Edit::AddInclude { tool, .. } => write!(f, "add {tool} include"),
            Edit::RemoveInclude { tool, .. } => write!(f, "remove {tool} include"),
            Edit::DeleteRuntime => f.write_str("delete runtime directory"),
        }
    }
}

/// A record change that comes with a change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RecordOp {
    Add(Audience, Recorded),
    Remove(Audience, Recorded),
}

impl RecordOp {
    /// The store it changes.
    pub(crate) fn audience(&self) -> Audience {
        match self {
            RecordOp::Add(audience, _) | RecordOp::Remove(audience, _) => *audience,
        }
    }

    /// What it records or takes out of the record.
    pub(crate) fn recorded(&self) -> &Recorded {
        match self {
            RecordOp::Add(_, r) | RecordOp::Remove(_, r) => r,
        }
    }
}

/// One difference between the desired and the actual state, for one file (spec 10 "Artifact change").
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    /// The file (or runtime directory).
    pub path: ArtifactPath,
    /// What Forge may do there.
    pub ownership: Ownership,
    /// Whom it is for.
    pub audience: Audience,
    /// The consent it needs.
    pub consent: Consent,
    /// What it does.
    pub edits: Vec<Edit>,
    /// The file as it is; `None` when absent.
    pub before: Option<String>,
    /// The file as it will be.
    pub after: After,
    /// The drift it overwrites (modified, not Forge's, block modified): it is written only with `--force` (10.5).
    pub stuck: bool,
    pub(crate) record: Vec<RecordOp>,
}

/// Why a block counts as modified.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockState {
    /// Its lines no longer hash to the record.
    Changed,
    /// Its markers are gone: it is never overwritten (10.6).
    MarkersGone,
}

/// A difference between the actual state and the record (spec 10 "Drift").
#[derive(Debug, Clone, PartialEq)]
pub enum Drift {
    /// An owned file's content differs from its recorded hash.
    Modified(ArtifactPath),
    /// A recorded owned file is gone.
    Missing(ArtifactPath),
    /// A file exists where Forge would create an owned file, and the record does not list it.
    NotForges(ArtifactPath),
    /// A recorded entry is gone.
    EntryMissing {
        /// The settings file.
        file: ArtifactPath,
        /// The entry's path.
        key: Segments,
        /// Its value.
        value: Value,
    },
    /// A recorded scalar entry holds another value.
    EntryOverridden {
        /// The settings file.
        file: ArtifactPath,
        /// The entry's path.
        key: Segments,
        /// What Forge wrote.
        recorded: Value,
        /// What it holds.
        actual: Value,
    },
    /// A recorded block changed, or its markers are gone.
    BlockModified {
        /// The manager's file.
        file: ArtifactPath,
        /// How.
        state: BlockState,
    },
    /// A recorded include (or owned key) is gone or changed, per key (10.50).
    IncludeMissing {
        /// The project's config.
        file: ArtifactPath,
        /// The tool.
        tool: String,
        /// The key.
        key: Segments,
        /// What Forge wrote.
        recorded: Value,
        /// What it holds; `None`: absent.
        actual: Option<Value>,
    },
}

impl Drift {
    /// The file it is in.
    pub fn file(&self) -> &ArtifactPath {
        match self {
            Drift::Modified(p) | Drift::Missing(p) | Drift::NotForges(p) => p,
            Drift::EntryMissing { file, .. }
            | Drift::EntryOverridden { file, .. }
            | Drift::BlockModified { file, .. }
            | Drift::IncludeMissing { file, .. } => file,
        }
    }
}

impl fmt::Display for Drift {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Drift::Modified(p) => write!(f, "{p}: modified since forge wrote it"),
            Drift::Missing(p) => write!(f, "{p}: missing"),
            Drift::NotForges(p) => write!(f, "{p}: not forge's (forge would create it)"),
            Drift::EntryMissing { file, key, value } => {
                write!(f, "{file}: {key} {value} is missing")
            }
            Drift::EntryOverridden { file, key, recorded, actual } => {
                write!(f, "{file}: {key} is {actual} (forge wrote {recorded})")
            }
            Drift::BlockModified { file, state: BlockState::Changed } => {
                write!(f, "{file}: forge's block was modified")
            }
            Drift::BlockModified { file, state: BlockState::MarkersGone } => {
                write!(f, "{file}: forge's block markers are gone; remove its lines by hand")
            }
            Drift::IncludeMissing { file, key, recorded, actual, .. } => match actual {
                Some(a) => write!(f, "{file}: {key} is {a} (forge wrote {recorded})"),
                None => write!(f, "{file}: {key} is absent (forge wrote {recorded})"),
            },
        }
    }
}

/// What a change set says besides changes and drift.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// An edit Forge cannot make in the file, or whose result would change something else in it (05.88, 06.62, 10.43,
    /// 10.87): the change to make by hand.
    ByHand {
        /// The file.
        file: ArtifactPath,
        /// What the edit is for (`add ruff's include`).
        what: String,
        /// What to write or take out.
        line: String,
    },
    /// What Forge would write was there already, and no record says whose it is (10.93): it is taken for the person's.
    AlreadyThere {
        /// The file.
        file: ArtifactPath,
        /// Each key.
        keys: Vec<Segments>,
    },
    /// A recorded block whose markers are gone is left in place (10.64): remove exits 1.
    BlockLeft(ArtifactPath),
}

/// The changes, the drift and the resulting record of one diff.
#[derive(Debug, Clone)]
pub struct ChangeSet {
    pub(crate) level: Level,
    pub(crate) changes: Vec<Change>,
    pub(crate) drift: Vec<Drift>,
    pub(crate) notices: Vec<Notice>,
    pub(crate) before: Record,
    /// The files it was computed from, as they were ([`crate::Actual`]).
    pub(crate) read: Vec<(ArtifactPath, Option<Sha256Hex>)>,
    pub(crate) meta: Option<Meta>,
    /// Record changes that need no file change (an artifact found already in place, a recorded one gone).
    pub(crate) settle: Vec<RecordOp>,
}

/// Whether every change of a write was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ended {
    Whole,
    Partly,
}

pub(crate) fn apply_ops<'a>(items: &mut BTreeSet<(Audience, Recorded)>, ops: impl IntoIterator<Item = &'a RecordOp>) {
    for op in ops {
        match op {
            RecordOp::Add(a, r) => {
                items.insert((*a, r.clone()));
            }
            RecordOp::Remove(a, r) => {
                items.remove(&(*a, r.clone()));
            }
        }
    }
}

impl ChangeSet {
    /// The level.
    pub fn level(&self) -> Level {
        self.level
    }

    /// The changes, by path.
    pub fn changes(&self) -> &[Change] {
        &self.changes
    }

    /// The drift.
    pub fn drift(&self) -> &[Drift] {
        &self.drift
    }

    /// What else it says.
    pub fn notices(&self) -> &[Notice] {
        &self.notices
    }

    /// The record before.
    pub fn record_before(&self) -> &Record {
        &self.before
    }

    /// The record once every change is written.
    pub fn record(&self) -> Record {
        let ops = self.settle.iter().chain(self.changes.iter().flat_map(|c| &c.record));
        self.before.after(ops, self.meta.as_ref(), Ended::Whole)
    }

    /// Whether the record's bytes change.
    pub fn record_changes(&self) -> bool {
        self.before.in_conflict() || self.record().render(self.level) != self.before.render(self.level)
    }

    /// Nothing to write: no change and the record as it is (10.2).
    pub fn is_up_to_date(&self) -> bool {
        self.changes.is_empty() && !self.record_changes()
    }

    /// The stuck changes (10.5).
    pub fn stuck(&self) -> impl Iterator<Item = &Change> {
        self.changes.iter().filter(|c| c.stuck)
    }

    /// The proposals, each with every file it changes.
    pub fn proposals(&self) -> BTreeMap<Proposal, Vec<ArtifactPath>> {
        let mut out: BTreeMap<Proposal, Vec<ArtifactPath>> = BTreeMap::new();
        for c in &self.changes {
            if let Consent::Proposed(proposals) = &c.consent {
                for p in proposals {
                    out.entry(p.clone()).or_default().push(c.path.clone());
                }
            }
        }
        out
    }

    /// The changes kept by `keep`: what is written once the person has answered. The record follows.
    pub fn retain(mut self, keep: impl Fn(&Change) -> bool) -> ChangeSet {
        self.changes.retain(|c| keep(c));
        self
    }

    /// The changes `release` picks are not made, but their record entries go: what another record
    /// keeps (the shared reviewer) stays on disk and leaves this record; a record left empty is deleted.
    pub fn release(mut self, release: impl Fn(&Change) -> bool) -> ChangeSet {
        let (released, kept): (Vec<Change>, Vec<Change>) = self.changes.into_iter().partition(|c| release(c));
        self.changes = kept;
        self.settle.extend(released.into_iter().flat_map(|c| c.record));
        self
    }

    /// Whether `forge remove` must exit 1 for what it leaves in place (10.64).
    pub fn leaves_blocks(&self) -> bool {
        self.notices.iter().any(|n| matches!(n, Notice::BlockLeft(_)))
    }
}
