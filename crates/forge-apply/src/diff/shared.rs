//! A change of a file the project also writes: judged by what it says before it is one (10.87), and the way back to the
//! project's own text recorded with it (10.62).

use std::collections::BTreeSet;

use forge_core::keypath::Segments;
use forge_core::undo::back;
use serde_json::Value;

use super::{Differ, Pending, sha};
use crate::artifact::{Audience, Consent, FileMode, Ownership};
use crate::change::{After, Change, RecordOp, apply_ops};
use crate::edit::shared::{changes_only, projects_own, says_nothing, stripped};
use crate::place::ArtifactPath;
use crate::record::Recorded;

/// An edit of a shared file, before it is judged.
pub(super) struct SharedEdit<'f> {
    pub(super) file: &'f ArtifactPath,
    pub(super) ownership: Ownership,
    pub(super) audience: Audience,
    pub(super) consent: Consent,
    /// It overwrites drift (10.5).
    pub(super) stuck: bool,
    pub(super) before: Option<String>,
    /// The file with what stays of Forge's in it.
    pub(super) after: String,
    pub(super) out: Pending,
}

/// An edit that would change what is not Forge's, or leave a file that does not read: it is not made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Refused;

/// The keys and values record changes are about.
fn touched(ops: &[RecordOp]) -> Vec<(Segments, Value)> {
    ops.iter()
        .filter_map(|op| match op.recorded() {
            Recorded::Entry { key, value, .. } | Recorded::Include { key, value, .. } => {
                Some((key.clone(), value.value()))
            }
            _ => None,
        })
        .collect()
}

impl Differ<'_> {
    /// What the record holds of `file` once the settled changes and `ops` are made: Forge's parts of it.
    pub(super) fn parts_left(&self, file: &ArtifactPath, ops: &[RecordOp]) -> BTreeSet<(Audience, Recorded)> {
        let mut parts = self.record.items.clone();
        apply_ops(&mut parts, self.settle.iter().chain(ops));
        parts.retain(|(_, r)| r.is_part() && r.path() == file);
        parts
    }

    /// The project's own text of `file` as `text` holds it, and whether Forge created the file.
    fn own(&self, file: &ArtifactPath, text: Option<&str>) -> Option<(String, bool)> {
        let Some(text) = text else { return Some((String::new(), true)) };
        let recorded = self.recorded_where(|r| r.path() == file);
        let (parts, edited): (Vec<&Recorded>, Vec<&Recorded>) =
            recorded.iter().map(|(_, r)| r).partition(|r| r.is_part());
        let own = projects_own(file, text, &parts, &edited)?;
        // without a record, a file holding nothing but what can only be Forge's is one Forge made (10.93)
        let created = edited.iter().any(|r| matches!(r, Recorded::Edited { created: true, .. }))
            || edited.is_empty() && !parts.is_empty() && says_nothing(file, &own);
        Some((own, created))
    }

    /// The record's note of the edits of `file`, written as `after`, over the project's own text ([`Differ::own`]).
    fn note_edits(
        &self,
        file: &ArtifactPath,
        audience: Audience,
        (own, created): (&str, bool),
        after: &str,
    ) -> Vec<RecordOp> {
        let noted = Recorded::Edited { file: file.clone(), created, hash: sha(after), undo: back(own, after) };
        let mut ops = self.forget_edits(file);
        ops.push(RecordOp::Add(audience, noted));
        ops
    }

    /// The record changes taking out what it holds of the edits of `file`.
    fn forget_edits(&self, file: &ArtifactPath) -> Vec<RecordOp> {
        let edits = self.recorded_where(|r| matches!(r, Recorded::Edited { file: f, .. } if f == file));
        edits.into_iter().map(|(a, r)| RecordOp::Remove(a, r)).collect()
    }

    /// The change `e` makes. A file nothing of Forge's is left in is the project's own again: back as it was where it
    /// still is as Forge wrote it, deleted when Forge created it and nothing else is in it (10.62).
    pub(super) fn change_shared(&mut self, e: SharedEdit<'_>) -> Result<(), Refused> {
        let SharedEdit { file, ownership, audience, consent, stuck, before, after, mut out } = e;
        let (own, created) = self.own(file, before.as_deref()).ok_or(Refused)?;
        let stays = !self.parts_left(file, &out.ops).is_empty();
        let after = if stays { after } else { own.clone() };
        let was = before.as_deref().unwrap_or_default();
        let blocks = |text: &str| {
            let block = out.ops.iter().map(RecordOp::recorded).find(|r| matches!(r, Recorded::Block { .. }));
            stripped(file, text, block)
        };
        let (Some(was_own), Some(is_own)) = (blocks(was), blocks(&after)) else { return Err(Refused) };
        if !changes_only(file, &was_own, &is_own, &touched(&out.ops)) || !changes_only(file, &after, &after, &[]) {
            return Err(Refused);
        }
        if stays {
            out.ops.extend(self.note_edits(file, audience, (&own, created), &after));
        } else {
            out.ops.extend(self.forget_edits(file));
        }
        let after = match () {
            () if !stays && created && says_nothing(file, &after) => After::Deleted,
            () if before.as_ref() == Some(&after) => {
                self.settle.extend(out.ops);
                return Ok(());
            }
            () => After::Text { text: after, mode: FileMode::Plain },
        };
        self.changes.push(Change {
            path: file.clone(),
            ownership,
            audience,
            consent,
            edits: out.edits,
            before,
            after,
            stuck,
            record: out.ops,
        });
        Ok(())
    }

    /// Settles what the record holds of the edits of files no change is made to: none where nothing of Forge's is left,
    /// one where two sides of a merge each had theirs.
    pub(super) fn settle_edits(&mut self) {
        let edited = self.files_of(std::iter::empty(), |r| matches!(r, Recorded::Edited { .. }));
        for file in edited {
            if self.changes.iter().any(|c| c.path == file) {
                continue;
            }
            let forget = self.forget_edits(&file);
            let parts = self.parts_left(&file, &[]);
            let Some((audience, _)) = parts.first() else {
                self.settle.extend(forget);
                continue;
            };
            if forget.len() < 2 {
                continue;
            }
            let Ok(text) = self.actual.text(&file) else { continue };
            let own = self.own(&file, text.as_deref());
            let ops = match own.zip(text) {
                Some(((own, created), text)) => self.note_edits(&file, *audience, (&own, created), &text),
                None => forget,
            };
            self.settle.extend(ops);
        }
    }
}
