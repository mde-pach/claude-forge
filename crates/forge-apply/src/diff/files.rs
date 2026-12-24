//! Owned files and runtime directories.

use std::collections::BTreeMap;

use super::{DiffError, Differ, replacing, sha};
use crate::artifact::{Audience, Consent, OwnedFile, Ownership, Proposal, Runtime};
use crate::change::{After, Change, Drift, Edit, RecordOp};
use crate::place::ArtifactPath;
use crate::record::Recorded;

/// Whether `text` is as Forge wrote it, by a hash of `recorded`; one git left in conflict is when both its sides are
/// (10.92).
fn as_written(text: &str, recorded: &[(Audience, Recorded)]) -> bool {
    let written = |text: &str| {
        let now = sha(text);
        recorded.iter().any(|(_, r)| matches!(r, Recorded::File { hash, .. } if *hash == now))
    };
    written(text) || forge_core::lines::sides(text).is_some_and(|sides| sides.iter().all(|side| written(side)))
}

impl Differ<'_> {
    pub(super) fn files(&mut self, want: &[OwnedFile]) -> Result<(), DiffError> {
        for f in want {
            self.file(f)?;
        }
        let stale = |r: &Recorded| matches!(r, Recorded::File { path, .. } if !want.iter().any(|f| f.path == *path));
        for path in self.files_of(std::iter::empty(), stale) {
            self.stale_file(&path)?;
        }
        Ok(())
    }

    fn file(&mut self, f: &OwnedFile) -> Result<(), DiffError> {
        let content = self.written(&f.path, f.audience, f.content.clone());
        let rec = self.recorded_where(|r| matches!(r, Recorded::File { path, .. } if *path == f.path));
        let new = Recorded::File { path: f.path.clone(), hash: sha(&content) };
        let settled = matches!(rec.as_slice(), [(a, r)] if *a == f.audience && *r == new);
        let ops = replacing(&rec, f.audience, new);
        let write = |stuck: bool, consent: Consent, before: Option<String>, ops: Vec<RecordOp>| Change {
            path: f.path.clone(),
            ownership: Ownership::Owned,
            audience: f.audience,
            consent,
            edits: vec![Edit::WriteFile],
            before,
            after: After::Text { text: content.clone(), mode: f.mode },
            stuck,
            record: ops,
        };
        match (!rec.is_empty(), self.actual.text(&f.path)?) {
            (true, None) => {
                self.drift.push(Drift::Missing(f.path.clone()));
                self.changes.push(write(false, Consent::None, None, ops));
            }
            (true, Some(t)) => {
                // what the person wrote that Forge would write too is no drift
                let modified = t != content && !as_written(&t, &rec);
                self.drift.extend(modified.then(|| Drift::Modified(f.path.clone())));
                if t != content {
                    self.changes.push(write(modified, Consent::None, Some(t), ops));
                } else if !settled {
                    self.settle.extend(ops);
                }
            }
            (false, None) => self.changes.push(write(false, f.consent.clone(), None, ops)),
            (false, Some(t)) if t == content => self.settle.extend(ops),
            // Git's hook is created only when absent (10.41): someone else's hook stays, unproposed.
            (false, Some(_)) if f.consent == Consent::Proposal(Proposal::GitHook) => {}
            (false, Some(t)) => {
                self.drift.push(Drift::NotForges(f.path.clone()));
                self.changes.push(write(true, Consent::None, Some(t), ops));
            }
        }
        Ok(())
    }

    /// A recorded file no longer wanted: deleted (stuck when modified), or settled when it is gone.
    fn stale_file(&mut self, path: &ArtifactPath) -> Result<(), DiffError> {
        let rec = self.recorded_where(|r| matches!(r, Recorded::File { path: p, .. } if p == path));
        let record: Vec<RecordOp> = rec.iter().map(|(a, r)| RecordOp::Remove(*a, r.clone())).collect();
        let (Some((audience, _)), Some(t)) = (rec.first(), self.actual.text(path)?) else {
            self.settle.extend(record);
            return Ok(());
        };
        let modified = !as_written(&t, &rec);
        self.drift.extend(modified.then(|| Drift::Modified(path.clone())));
        self.changes.push(Change {
            path: path.clone(),
            ownership: Ownership::Owned,
            audience: *audience,
            consent: Consent::None,
            edits: vec![Edit::DeleteFile],
            before: Some(t),
            after: After::Deleted,
            stuck: modified,
            record,
        });
        Ok(())
    }

    pub(super) fn runtime(&mut self, want: &[Runtime]) {
        let recorded: BTreeMap<ArtifactPath, Audience> = self
            .recorded()
            .filter_map(|(a, r)| match r {
                Recorded::Runtime { path } => Some((path.clone(), a)),
                _ => None,
            })
            .collect();
        for w in want.iter().filter(|w| !recorded.contains_key(&w.path)) {
            self.settle.push(RecordOp::Add(Audience::Machine, Recorded::Runtime { path: w.path.clone() }));
        }
        for (path, a) in recorded.into_iter().filter(|(path, _)| !want.iter().any(|w| w.path == *path)) {
            let remove = RecordOp::Remove(a, Recorded::Runtime { path: path.clone() });
            if !self.actual.is_dir(&path) {
                self.settle.push(remove);
                continue;
            }
            self.changes.push(Change {
                path,
                ownership: Ownership::Runtime,
                audience: a,
                consent: Consent::None,
                edits: vec![Edit::DeleteRuntime],
                before: None,
                after: After::DirDeleted,
                stuck: false,
                record: vec![remove],
            });
        }
    }
}
