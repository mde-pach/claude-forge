//! Hook managers' blocks.

use super::{DiffError, Differ, replacing};
use crate::artifact::{Audience, Block, Consent, FileMode, Ownership, Proposal};
use crate::change::{After, BlockState, Change, Drift, Edit, Notice, RecordOp};
use crate::edit::block;
use crate::record::Recorded;

/// Whether a line of a manager's file, a comment left out, runs `forge check`, under either name and by any path.
fn runs_check(text: &str) -> bool {
    let between = |c: char| c.is_whitespace() || "\"'`,;&|()[]{}".contains(c);
    text.lines().filter(|l| !l.trim_start().starts_with('#')).any(|l| {
        let words: Vec<&str> = l.split(between).filter(|w| !w.is_empty()).collect();
        let name = |word: &str| word.rsplit('/').next().is_some_and(forge_core::is_forge);
        words.windows(2).any(|w| name(w[0]) && w[1] == "check")
    })
}

impl Differ<'_> {
    pub(super) fn blocks(&mut self, want: &[Block]) -> Result<(), DiffError> {
        for b in want {
            self.block(b)?;
        }
        let stale =
            self.recorded_where(|r| matches!(r, Recorded::Block { file, .. } if !want.iter().any(|b| b.file == *file)));
        for (a, r) in stale {
            self.stale_block(a, r)?;
        }
        Ok(())
    }

    fn block(&mut self, b: &Block) -> Result<(), DiffError> {
        let rec = self.recorded().find_map(|(a, r)| match r {
            Recorded::Block { file, hash, created, .. } if *file == b.file => {
                Some((a, r.clone(), hash.clone(), *created))
            }
            _ => None,
        });
        let text = self.actual.text(&b.file)?;
        let found = text.as_deref().and_then(block::find);
        let want_hash = block::written_hash(&b.form, &b.lines);
        let created = rec.as_ref().map_or(text.is_none(), |r| r.3);
        let new =
            Recorded::Block { file: b.file.clone(), manager: b.manager.clone(), created, hash: want_hash.clone() };
        let ops = replacing(rec.as_ref().map(|(a, r, ..)| (*a, r.clone())), Audience::Shared, new);
        let change = |stuck: bool, consent: Consent, after: String, ops: Vec<RecordOp>| Change {
            path: b.file.clone(),
            ownership: Ownership::Block,
            audience: Audience::Shared,
            consent,
            edits: vec![Edit::AddBlock { manager: b.manager.clone() }],
            before: text.clone(),
            after: After::Text { text: after, mode: FileMode::Plain },
            stuck,
            record: ops,
        };
        let replaced = |f| block::replace(text.as_deref().unwrap_or_default(), f, &b.form, &b.lines);
        let proposed = Consent::Proposal(Proposal::Block);
        let gone = |state| Drift::BlockModified { file: b.file.clone(), state };
        match (&rec, &found) {
            (Some((_, _, hash, _)), Some(f)) => {
                let modified = f.hash != *hash;
                self.drift.extend(modified.then(|| gone(BlockState::Changed)));
                if f.hash != want_hash {
                    self.changes.push(change(modified, Consent::None, replaced(f), ops));
                } else if *hash != want_hash {
                    self.settle.extend(ops);
                }
            }
            (Some(_), None) => self.drift.push(gone(BlockState::MarkersGone)),
            (None, Some(f)) if f.hash == want_hash => self.settle.extend(ops),
            (None, Some(f)) => self.changes.push(change(false, proposed, replaced(f), ops)),
            // A manager's file that already runs the check gets no block (10.43).
            (None, None) if text.as_deref().is_some_and(runs_check) => {}
            // Nor does one with no place for it.
            (None, None) => {
                let with = block::insert(text.as_deref(), &b.form, &b.lines);
                self.changes.extend(with.map(|t| change(false, proposed, t, ops)));
            }
        }
        Ok(())
    }

    /// A recorded block no longer wanted: taken out (stuck when modified), or left with a notice when its markers
    /// are gone.
    fn stale_block(&mut self, a: Audience, r: Recorded) -> Result<(), DiffError> {
        let Recorded::Block { file, manager, created, hash } = &r else {
            return Ok(());
        };
        let text = self.actual.text(file)?;
        let Some(found) = text.as_deref().and_then(block::find) else {
            self.drift.push(Drift::BlockModified { file: file.clone(), state: BlockState::MarkersGone });
            self.notices.push(Notice::BlockLeft(file.clone()));
            self.settle.push(RecordOp::Remove(a, r.clone()));
            return Ok(());
        };
        let modified = found.hash != *hash;
        self.drift.extend(modified.then(|| Drift::BlockModified { file: file.clone(), state: BlockState::Changed }));
        let after = match block::remove(text.as_deref().unwrap_or_default(), &found, *created) {
            Some(t) => After::Text { text: t, mode: FileMode::Plain },
            None => After::Deleted,
        };
        self.changes.push(Change {
            path: file.clone(),
            ownership: Ownership::Block,
            audience: a,
            consent: Consent::Confirm,
            edits: vec![Edit::RemoveBlock { manager: manager.clone() }],
            before: text,
            after,
            stuck: modified,
            record: vec![RecordOp::Remove(a, r.clone())],
        });
        Ok(())
    }
}
