//! Hook managers' blocks.

use forge_core::hash::Sha256Hex;

use super::shared::Refused;
use super::{DiffError, Differ, replacing, runs};
use crate::artifact::{Audience, Block, Consent, FileMode, Ownership, Proposal};
use crate::change::{After, BlockState, Change, Drift, Edit, Notice, RecordOp};
use crate::edit::block;
use crate::place::ArtifactPath;
use crate::record::Recorded;

impl Differ<'_> {
    pub(super) fn blocks(&mut self, want: &[Block]) -> Result<(), DiffError> {
        for b in want {
            self.block(b)?;
        }
        let stale = |r: &Recorded| matches!(r, Recorded::Block { file, .. } if !want.iter().any(|b| b.file == *file));
        for file in self.files_of(std::iter::empty(), stale) {
            self.stale_block(&file)?;
        }
        Ok(())
    }

    /// The block recorded in `file`, both sides' after a merge in conflict (10.92).
    fn recorded_block(&self, file: &ArtifactPath) -> Vec<(Audience, Recorded)> {
        self.recorded_where(|r| matches!(r, Recorded::Block { file: f, .. } if f == file))
    }

    fn block(&mut self, b: &Block) -> Result<(), DiffError> {
        let mut rec = self.recorded_block(&b.file);
        let text = self.actual.text(&b.file)?;
        if text.is_none() {
            // nothing of it is left: proposed as the first time
            self.settle.extend(rec.drain(..).map(|(a, r)| RecordOp::Remove(a, r)));
        }
        let found = text.as_deref().and_then(block::find);
        let want_hash = block::written_hash(&b.form, &b.lines);
        let new = Recorded::Block { file: b.file.clone(), manager: b.manager.clone(), hash: want_hash.clone() };
        let settled = matches!(rec.as_slice(), [(Audience::Shared, r)] if *r == new);
        let ops = replacing(&rec, Audience::Shared, new);
        let by_hand = || Notice::ByHand {
            file: b.file.clone(),
            what: "add the check of commits".to_owned(),
            line: block::by_hand(&b.form, &b.lines),
        };
        let replaced = |f| block::replace(text.as_deref().unwrap_or_default(), f, &b.form, &b.lines);
        let proposed = Consent::proposed(Proposal::Block);
        let gone = |state| Drift::BlockModified { file: b.file.clone(), state };
        let (stuck, consent, after) = match (rec.is_empty(), &found) {
            (false, Some(f)) => {
                let modified = !recorded_as(&rec, &f.hash);
                self.drift.extend(modified.then(|| gone(BlockState::Changed)));
                if f.hash == want_hash {
                    self.settle.extend(if settled { Vec::new() } else { ops });
                    return Ok(());
                }
                (modified, Consent::None, Some(replaced(f)))
            }
            (false, None) => {
                self.drift.push(gone(BlockState::MarkersGone));
                return Ok(());
            }
            (true, Some(f)) if f.hash == want_hash => {
                self.settle.extend(ops);
                return Ok(());
            }
            (true, Some(f)) => (false, proposed, Some(replaced(f))),
            // A manager's file that already runs the check gets no block (10.43).
            (true, None) if text.as_deref().is_some_and(|t| runs(t, "check")) => return Ok(()),
            (true, None) if b.unread => (false, proposed, None),
            (true, None) => (false, proposed, block::insert(text.as_deref(), &b.form, &b.lines)),
        };
        let edit = after.map(|after| Change {
            path: b.file.clone(),
            ownership: Ownership::Block,
            audience: Audience::Shared,
            consent,
            stuck,
            before: text.clone(),
            after: After::Text { text: after, mode: FileMode::Plain },
            edits: vec![Edit::AddBlock { manager: b.manager.clone() }],
            record: ops,
        });
        // a file with no place for it (10.43), or that it would break
        if edit.map(|edit| self.change_shared(edit)) != Some(Ok(())) {
            self.notices.push(by_hand());
        }
        Ok(())
    }

    /// A recorded block no longer wanted: taken out (stuck when modified), left with a notice when its markers are gone,
    /// or settled when its file is.
    fn stale_block(&mut self, file: &ArtifactPath) -> Result<(), DiffError> {
        let rec = self.recorded_block(file);
        let text = self.actual.text(file)?;
        let ops: Vec<RecordOp> = rec.iter().map(|(a, r)| RecordOp::Remove(*a, r.clone())).collect();
        let Some(text) = text else {
            self.settle.extend(ops);
            return Ok(());
        };
        let Some(found) = block::find(&text) else {
            self.drift.push(Drift::BlockModified { file: file.clone(), state: BlockState::MarkersGone });
            self.notices.push(Notice::BlockLeft(file.clone()));
            self.settle.extend(ops);
            return Ok(());
        };
        let modified = !recorded_as(&rec, &found.hash);
        self.drift.extend(modified.then(|| Drift::BlockModified { file: file.clone(), state: BlockState::Changed }));
        let managers = rec.iter().filter_map(|(_, r)| match r {
            Recorded::Block { manager, .. } => Some(Edit::RemoveBlock { manager: manager.clone() }),
            _ => None,
        });
        let edit = Change {
            path: file.clone(),
            ownership: Ownership::Block,
            audience: Audience::Shared,
            consent: Consent::Confirm,
            stuck: modified,
            before: Some(text.clone()),
            after: After::Text { text, mode: FileMode::Plain },
            edits: managers.take(1).collect(),
            record: ops,
        };
        if self.change_shared(edit) == Err(Refused) {
            let (what, line) =
                ("take the check of commits out".to_owned(), "the lines between forge's markers".to_owned());
            self.notices.push(Notice::ByHand { file: file.clone(), what, line });
        }
        Ok(())
    }
}

/// Whether a block hashing to `now` is as `recorded` says Forge wrote it.
fn recorded_as(recorded: &[(Audience, Recorded)], now: &Sha256Hex) -> bool {
    recorded.iter().any(|(_, r)| matches!(r, Recorded::Block { hash, .. } if hash == now))
}
