//! The one diff (spec 10.45): a desired state against the actual state and the record gives the change set.
//! `forge apply` diffs the plan's desired state, `forge remove` the empty one ([`Desired::empty`]); status and
//! `forge diff` read the same change set. Each kind of artifact is diffed in its own module.

mod blocks;
mod entries;
mod files;
mod includes;

use forge_core::hash::Sha256Hex;
use forge_core::json_edit::JsonEditError;
use forge_packs::model::items::Level;
use forge_tools::format::Format;

use crate::actual::{Actual, ReadError};
use crate::artifact::{Audience, Consent, Desired};
use crate::change::{Change, ChangeSet, Drift, Edit, Notice, RecordOp};
use crate::place::{ArtifactPath, Root};
use crate::record::{Record, Recorded};

/// A diff that cannot be computed.
#[derive(Debug, thiserror::Error)]
pub enum DiffError {
    /// A file could not be read.
    #[error(transparent)]
    Read(#[from] ReadError),
    /// A settings file is not a JSON(C) object (10.16).
    #[error("{file}: {source}")]
    Settings {
        /// The settings file.
        file: ArtifactPath,
        /// Why.
        #[source]
        source: JsonEditError,
    },
}

fn sha(text: &str) -> String {
    Sha256Hex::of_bytes(text.as_bytes()).to_string()
}

struct Differ<'a> {
    actual: &'a Actual,
    format: &'a dyn Format,
    record: &'a Record,
    level: Level,
    changes: Vec<Change>,
    drift: Vec<Drift>,
    notices: Vec<Notice>,
    settle: Vec<RecordOp>,
}

/// The edits one change makes to a file and what they change in the record.
#[derive(Default)]
struct Pending {
    edits: Vec<Edit>,
    ops: Vec<RecordOp>,
}

/// The record's ops replacing `old` (if recorded) with `new` for `audience`.
fn replacing(old: Option<(Audience, Recorded)>, audience: Audience, new: Recorded) -> Vec<RecordOp> {
    old.map(|(a, r)| RecordOp::Remove(a, r)).into_iter().chain([RecordOp::Add(audience, new)]).collect()
}

/// Computes the change set of `desired` against the files on disk and the record. The shared JSON it writes and
/// the include lines (a setup's edit) are written as `format` leaves them (10.13): `forge remove` and the user level
/// pass [`forge_tools::format::Unformatted`].
pub fn diff(desired: &Desired, actual: &Actual, record: &Record, format: &dyn Format) -> Result<ChangeSet, DiffError> {
    let mut d = Differ {
        actual,
        format,
        record,
        level: desired.level,
        changes: Vec::new(),
        drift: Vec::new(),
        notices: Vec::new(),
        settle: Vec::new(),
    };
    d.files(&desired.files)?;
    d.entries(&desired.entries)?;
    d.blocks(&desired.blocks)?;
    d.includes(&desired.includes)?;
    d.runtime(&desired.runtime);
    d.changes.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(ChangeSet {
        level: desired.level,
        changes: d.changes,
        drift: d.drift,
        notices: d.notices,
        before: record.clone(),
        meta: desired.meta.clone(),
        settle: d.settle,
    })
}

impl Differ<'_> {
    /// `text` as the project's formatter leaves it at `path` (10.13): a project file only.
    fn formatted(&self, path: &ArtifactPath, text: String) -> String {
        if path.root() != Root::Base {
            return text;
        }
        String::from_utf8(self.format.format(text.as_bytes(), path.rel())).unwrap_or(text)
    }

    /// `text` as it is written at `path` for `audience`: formatted when it is shared JSON (10.13).
    fn written(&self, path: &ArtifactPath, audience: Audience, text: String) -> String {
        let json = matches!(path.name().rsplit_once('.'), Some((_, "json" | "jsonc")));
        if audience == Audience::Shared && json { self.formatted(path, text) } else { text }
    }

    fn recorded(&self) -> impl Iterator<Item = (Audience, &Recorded)> {
        self.record.items.iter().map(|(a, r)| (*a, r))
    }

    /// The recorded artifacts `keep` keeps.
    fn recorded_where(&self, keep: impl Fn(&Recorded) -> bool) -> Vec<(Audience, Recorded)> {
        self.recorded().filter(|(_, r)| keep(r)).map(|(a, r)| (a, r.clone())).collect()
    }

    /// The files of `wanted` and of the recorded artifacts `kind` keeps, each once, in path order.
    fn files_of<'w>(
        &self,
        wanted: impl Iterator<Item = &'w ArtifactPath>,
        kind: impl Fn(&Recorded) -> bool,
    ) -> std::collections::BTreeSet<ArtifactPath> {
        let recorded = self.recorded().filter(|(_, r)| kind(r)).map(|(_, r)| r.path().clone());
        wanted.cloned().chain(recorded).collect()
    }

    /// The consent a change to a file others also write needs at this level (10.7, 10.9).
    fn consent_for(&self, audience: Audience) -> Consent {
        match (self.level, audience) {
            (Level::Project, Audience::Machine) => Consent::None,
            _ => Consent::Confirm,
        }
    }
}
