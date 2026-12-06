//! The one diff (spec 10.45): a desired state against the actual state and the record gives the change set.
//! `forge apply` diffs the plan's desired state, `forge remove` the empty one ([`Desired::empty`]); status and
//! `forge diff` read the same change set.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::hash::Sha256Hex;
use forge_packs::model::items::Level;

use crate::actual::{Actual, ReadError};
use crate::artifact::{
    Audience, Block, Consent, Desired, Entry, EntryForm, FileMode, Include, IncludeText, OwnedFile,
    Ownership, Proposal,
};
use crate::change::{After, BlockState, Change, ChangeSet, Drift, Edit, Notice, RecordOp};
use crate::edit::block;
use forge_tools::config::{JsonDoc, JsonEditError, Removal};
use forge_tools::format::Format;

use crate::edit::config;
use crate::place::{ArtifactPath, KeyPath, Root};
use crate::record::{RecValue, Record, Recorded};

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

/// The command the commit-time check runs: a manager's file that already runs it gets no block (10.43).
const CHECK_COMMAND: &str = "claude-forge check";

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

/// Computes the change set of `desired` against the files on disk and the record. The shared JSON it writes and
/// the include lines (a setup's edit) are written as `format` leaves them (10.13): `forge remove` and the user level
/// pass [`forge_tools::format::Unformatted`].
pub fn diff(
    desired: &Desired,
    actual: &Actual,
    record: &Record,
    format: &dyn Format,
) -> Result<ChangeSet, DiffError> {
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

    /// Whether a file of `audience` at `path` is shared JSON (10.13).
    fn shared_json(path: &ArtifactPath, audience: Audience) -> bool {
        audience == Audience::Shared
            && matches!(path.name().rsplit_once('.'), Some((_, "json" | "jsonc")))
    }

    fn recorded(&self) -> impl Iterator<Item = (Audience, &Recorded)> {
        self.record.items.iter().map(|(a, r)| (*a, r))
    }

    /// The consent a change to a file others also write needs at this level (10.7, 10.9).
    fn consent_for(&self, audience: Audience) -> Consent {
        match (self.level, audience) {
            (Level::Project, Audience::Machine) => Consent::None,
            _ => Consent::Confirm,
        }
    }

    // -- owned files --------------------------------------------------------------------------------------------

    fn files(&mut self, want: &[OwnedFile]) -> Result<(), DiffError> {
        let wanted: BTreeSet<&ArtifactPath> = want.iter().map(|f| &f.path).collect();
        for f in want {
            let content = if Self::shared_json(&f.path, f.audience) {
                self.formatted(&f.path, f.content.clone())
            } else {
                f.content.clone()
            };
            let rec = self.recorded().find_map(|(a, r)| match r {
                Recorded::File { path, hash } if *path == f.path => {
                    Some((a, r.clone(), hash.clone()))
                }
                _ => None,
            });
            let text = self.actual.text(&f.path)?;
            let new = Recorded::File {
                path: f.path.clone(),
                hash: sha(&content),
            };
            let mut ops = Vec::new();
            if let Some((a, r, _)) = &rec {
                ops.push(RecordOp::Remove(*a, r.clone()));
            }
            ops.push(RecordOp::Add(f.audience, new.clone()));
            let unchanged_record = rec
                .as_ref()
                .is_some_and(|(a, r, _)| *a == f.audience && *r == new);
            let write = |stuck: bool,
                         consent: Consent,
                         before: Option<String>,
                         ops: Vec<RecordOp>| Change {
                path: f.path.clone(),
                ownership: Ownership::Owned,
                audience: f.audience,
                consent,
                edits: vec![Edit::WriteFile],
                before,
                after: After::Text {
                    text: content.clone(),
                    mode: f.mode,
                },
                stuck,
                record: ops,
            };
            match (&rec, text) {
                (Some(_), None) => {
                    self.drift.push(Drift::Missing(f.path.clone()));
                    self.changes.push(write(false, Consent::None, None, ops));
                }
                (Some((_, _, hash)), Some(t)) => {
                    let modified = sha(&t) != *hash;
                    if modified {
                        self.drift.push(Drift::Modified(f.path.clone()));
                    }
                    if t == content {
                        if !unchanged_record {
                            self.settle.extend(ops);
                        }
                    } else {
                        self.changes
                            .push(write(modified, Consent::None, Some(t), ops));
                    }
                }
                (None, None) => self
                    .changes
                    .push(write(false, f.consent.clone(), None, ops)),
                (None, Some(t)) if t == content => self.settle.extend(ops),
                (None, Some(_)) if f.consent == Consent::Proposal(Proposal::GitHook) => {
                    // Git's hook is created only when absent (10.41): someone else's hook stays, unproposed.
                }
                (None, Some(t)) => {
                    self.drift.push(Drift::NotForges(f.path.clone()));
                    self.changes.push(write(true, Consent::None, Some(t), ops));
                }
            }
        }
        let stale: Vec<(Audience, Recorded)> = self
            .recorded()
            .filter(|(_, r)| matches!(r, Recorded::File { path, .. } if !wanted.contains(path)))
            .map(|(a, r)| (a, r.clone()))
            .collect();
        for (a, r) in stale {
            let Recorded::File { path, hash } = &r else {
                continue;
            };
            match self.actual.text(path)? {
                None => self.settle.push(RecordOp::Remove(a, r.clone())),
                Some(t) => {
                    let modified = sha(&t) != *hash;
                    if modified {
                        self.drift.push(Drift::Modified(path.clone()));
                    }
                    self.changes.push(Change {
                        path: path.clone(),
                        ownership: Ownership::Owned,
                        audience: a,
                        consent: Consent::None,
                        edits: vec![Edit::DeleteFile],
                        before: Some(t),
                        after: After::Deleted,
                        stuck: modified,
                        record: vec![RecordOp::Remove(a, r.clone())],
                    });
                }
            }
        }
        Ok(())
    }

    // -- settings entries ---------------------------------------------------------------------------------------

    fn entries(&mut self, want: &[Entry]) -> Result<(), DiffError> {
        let mut files: BTreeSet<ArtifactPath> = want.iter().map(|e| e.file.clone()).collect();
        files.extend(self.recorded().filter_map(|(_, r)| match r {
            Recorded::Entry { file, .. } => Some(file.clone()),
            _ => None,
        }));
        for file in files {
            let mine: Vec<&Entry> = want.iter().filter(|e| e.file == file).collect();
            self.entries_of(&file, &mine)?;
        }
        Ok(())
    }

    fn entries_of(&mut self, file: &ArtifactPath, want: &[&Entry]) -> Result<(), DiffError> {
        let recs: Vec<(Audience, Recorded)> = self
            .recorded()
            .filter(|(_, r)| matches!(r, Recorded::Entry { file: f, .. } if f == file))
            .map(|(a, r)| (a, r.clone()))
            .collect();
        let text = self.actual.text(file)?;
        let err = |source| DiffError::Settings {
            file: file.clone(),
            source,
        };
        let mut doc = JsonDoc::parse(text.as_deref()).map_err(err)?;
        let created = text.is_none()
            || recs.iter().any(|(_, r)| {
                matches!(
                    r,
                    Recorded::Entry {
                        file_created: true,
                        ..
                    }
                )
            });
        let mut edits = Vec::new();
        let mut ops = Vec::new();
        let audience = want
            .first()
            .map(|e| e.audience)
            .or_else(|| recs.first().map(|(a, _)| *a))
            .unwrap_or(Audience::Shared);
        let rec_of = |key: &KeyPath, value: &RecValue| {
            recs.iter().find(|(_, r)| matches!(r, Recorded::Entry { key: k, value: v, .. } if k == key && v == value))
        };
        for e in want {
            let value = RecValue::of(&e.value);
            let rec = rec_of(&e.key, &value);
            let present = match e.form {
                EntryForm::Append => doc.has_item(e.key.segments(), &e.value),
                EntryForm::SetIfAbsent => match doc.get(e.key.segments()) {
                    Some(v) if v == e.value => true,
                    Some(other) => {
                        if rec.is_some() {
                            self.drift.push(Drift::EntryOverridden {
                                file: file.clone(),
                                key: e.key.clone(),
                                recorded: e.value.clone(),
                                actual: other,
                            });
                        }
                        continue;
                    }
                    None => false,
                },
            };
            if present {
                if let Some((a, r)) = rec
                    && *a != e.audience
                {
                    self.settle.push(RecordOp::Remove(*a, r.clone()));
                    self.settle.push(RecordOp::Add(e.audience, r.clone()));
                }
                continue;
            }
            if let Some((a, r)) = rec {
                self.drift.push(Drift::EntryMissing {
                    file: file.clone(),
                    key: e.key.clone(),
                    value: e.value.clone(),
                });
                ops.push(RecordOp::Remove(*a, r.clone()));
            }
            match e.form {
                EntryForm::Append => doc.append(e.key.segments(), &e.value).map_err(err)?,
                EntryForm::SetIfAbsent => {
                    doc.set_absent(e.key.segments(), &e.value).map_err(err)?
                }
            }
            edits.push(Edit::AddEntry {
                key: e.key.clone(),
                value: e.value.clone(),
            });
            ops.push(RecordOp::Add(
                e.audience,
                Recorded::Entry {
                    file: file.clone(),
                    key: e.key.clone(),
                    value,
                    file_created: created,
                },
            ));
        }
        for (a, r) in &recs {
            let Recorded::Entry { key, value, .. } = r else {
                continue;
            };
            if want
                .iter()
                .any(|e| e.key == *key && RecValue::of(&e.value) == *value)
            {
                continue;
            }
            let v = value.value();
            let removed = if doc.has_item(key.segments(), &v) {
                doc.remove_item(key.segments(), &v).map_err(err)?
            } else {
                doc.remove_value(key.segments(), &v).map_err(err)?
            };
            if removed {
                edits.push(Edit::RemoveEntry {
                    key: key.clone(),
                    value: v,
                });
                ops.push(RecordOp::Remove(*a, r.clone()));
            } else {
                self.settle.push(RecordOp::Remove(*a, r.clone()));
            }
        }
        if edits.is_empty() {
            return Ok(());
        }
        let after = if created && doc.is_empty() {
            if text.is_none() {
                self.settle.extend(ops);
                return Ok(());
            }
            After::Deleted
        } else {
            let text = doc.text().to_owned();
            let text = if Self::shared_json(file, audience) {
                self.formatted(file, text)
            } else {
                text
            };
            After::Text {
                text,
                mode: FileMode::Plain,
            }
        };
        self.changes.push(Change {
            path: file.clone(),
            ownership: Ownership::Entry,
            audience,
            consent: self.consent_for(audience),
            edits,
            before: text,
            after,
            stuck: false,
            record: ops,
        });
        Ok(())
    }

    // -- blocks -------------------------------------------------------------------------------------------------

    fn blocks(&mut self, want: &[Block]) -> Result<(), DiffError> {
        for b in want {
            let rec = self.recorded().find_map(|(a, r)| match r {
                Recorded::Block {
                    file,
                    hash,
                    created,
                    ..
                } if *file == b.file => Some((a, r.clone(), hash.clone(), *created)),
                _ => None,
            });
            let text = self.actual.text(&b.file)?;
            let found = text.as_deref().and_then(block::find);
            let want_hash = block::written_hash(&b.form, &b.lines);
            let created = rec.as_ref().map_or(text.is_none(), |r| r.3);
            let new = Recorded::Block {
                file: b.file.clone(),
                manager: b.manager.clone(),
                created,
                hash: want_hash.clone(),
            };
            let mut ops = Vec::new();
            if let Some((a, r, _, _)) = &rec {
                ops.push(RecordOp::Remove(*a, r.clone()));
            }
            ops.push(RecordOp::Add(Audience::Shared, new));
            let change =
                |stuck: bool, consent: Consent, after: String, ops: Vec<RecordOp>| Change {
                    path: b.file.clone(),
                    ownership: Ownership::Block,
                    audience: Audience::Shared,
                    consent,
                    edits: vec![Edit::AddBlock {
                        manager: b.manager.clone(),
                    }],
                    before: text.clone(),
                    after: After::Text {
                        text: after,
                        mode: FileMode::Plain,
                    },
                    stuck,
                    record: ops,
                };
            match (&rec, &found) {
                (Some((_, _, hash, _)), Some(f)) => {
                    let modified = f.hash != *hash;
                    if modified {
                        self.drift.push(Drift::BlockModified {
                            file: b.file.clone(),
                            state: BlockState::Changed,
                        });
                    }
                    if f.hash == want_hash {
                        if *hash != want_hash {
                            self.settle.extend(ops);
                        }
                    } else {
                        let t = block::replace(
                            text.as_deref().unwrap_or_default(),
                            f,
                            &b.form,
                            &b.lines,
                        );
                        self.changes.push(change(modified, Consent::None, t, ops));
                    }
                }
                (Some(_), None) => {
                    self.drift.push(Drift::BlockModified {
                        file: b.file.clone(),
                        state: BlockState::MarkersGone,
                    });
                }
                (None, Some(f)) if f.hash == want_hash => self.settle.extend(ops),
                (None, Some(f)) => {
                    let t =
                        block::replace(text.as_deref().unwrap_or_default(), f, &b.form, &b.lines);
                    self.changes
                        .push(change(false, Consent::Proposal(Proposal::Block), t, ops));
                }
                (None, None) => {
                    if text.as_deref().is_some_and(|t| t.contains(CHECK_COMMAND)) {
                        continue;
                    }
                    let t = block::insert(text.as_deref(), &b.form, &b.lines);
                    self.changes
                        .push(change(false, Consent::Proposal(Proposal::Block), t, ops));
                }
            }
        }
        let stale: Vec<(Audience, Recorded)> = self
            .recorded()
            .filter(|(_, r)| matches!(r, Recorded::Block { file, .. } if !want.iter().any(|b| b.file == *file)))
            .map(|(a, r)| (a, r.clone()))
            .collect();
        for (a, r) in stale {
            let Recorded::Block {
                file,
                manager,
                created,
                hash,
            } = &r
            else {
                continue;
            };
            let text = self.actual.text(file)?;
            let Some(found) = text.as_deref().and_then(block::find) else {
                self.drift.push(Drift::BlockModified {
                    file: file.clone(),
                    state: BlockState::MarkersGone,
                });
                self.notices.push(Notice::BlockLeft(file.clone()));
                self.settle.push(RecordOp::Remove(a, r.clone()));
                continue;
            };
            let modified = found.hash != *hash;
            if modified {
                self.drift.push(Drift::BlockModified {
                    file: file.clone(),
                    state: BlockState::Changed,
                });
            }
            let after = match block::remove(text.as_deref().unwrap_or_default(), &found, *created) {
                Some(t) => After::Text {
                    text: t,
                    mode: FileMode::Plain,
                },
                None => After::Deleted,
            };
            self.changes.push(Change {
                path: file.clone(),
                ownership: Ownership::Block,
                audience: a,
                consent: Consent::Confirm,
                edits: vec![Edit::RemoveBlock {
                    manager: manager.clone(),
                }],
                before: text,
                after,
                stuck: modified,
                record: vec![RecordOp::Remove(a, r.clone())],
            });
        }
        Ok(())
    }

    // -- includes -----------------------------------------------------------------------------------------------

    fn includes(&mut self, want: &[Include]) -> Result<(), DiffError> {
        let mut files: BTreeSet<ArtifactPath> = want.iter().map(|i| i.file.clone()).collect();
        files.extend(self.recorded().filter_map(|(_, r)| match r {
            Recorded::Include { file, .. } => Some(file.clone()),
            _ => None,
        }));
        for file in files {
            let mine: Vec<&Include> = want.iter().filter(|i| i.file == file).collect();
            self.includes_of(&file, &mine)?;
        }
        Ok(())
    }

    fn includes_of(&mut self, file: &ArtifactPath, want: &[&Include]) -> Result<(), DiffError> {
        let recs: Vec<(Audience, Recorded)> = self
            .recorded()
            .filter(|(_, r)| matches!(r, Recorded::Include { file: f, .. } if f == file))
            .map(|(a, r)| (a, r.clone()))
            .collect();
        let text = self.actual.text(file)?;
        let name = file.rel().to_owned();
        let mut working: Option<String> = text.clone();
        let mut edits = Vec::new();
        let mut ops = Vec::new();
        let mut consent = Consent::Confirm;
        let mut deleted = false;
        let mut wanted_keys: Vec<(String, KeyPath)> = Vec::new();
        for inc in want {
            let created_before = recs
                .iter()
                .any(|(_, r)| matches!(r, Recorded::Include { created: true, .. }));
            let mut missing = false;
            for (key, value) in &inc.keys {
                wanted_keys.push((inc.tool.to_string(), key.clone()));
                let found = text
                    .as_deref()
                    .and_then(|t| config::value_at(&name, t, key));
                let holds = config::holds(found.as_ref(), value);
                let rec = recs.iter().find(
                    |(_, r)| matches!(r, Recorded::Include { tool, key: k, .. } if *tool == inc.tool.as_str() && k == key),
                );
                if let Some((_, Recorded::Include { value: rv, .. })) = rec
                    && !holds
                {
                    self.drift.push(Drift::IncludeMissing {
                        file: file.clone(),
                        tool: inc.tool.to_string(),
                        key: key.clone(),
                        recorded: rv.value(),
                        actual: found.clone(),
                    });
                }
                missing |= !holds;
            }
            if !missing {
                continue;
            }
            let new_text = match &inc.edit {
                IncludeText::Already => continue,
                IncludeText::Edited(t) | IncludeText::Created(t) => t.clone(),
                IncludeText::Manual(line) => {
                    self.notices.push(Notice::ManualInclude {
                        file: file.clone(),
                        tool: inc.tool.clone(),
                        line: line.clone(),
                    });
                    continue;
                }
            };
            let created = created_before || text.is_none();
            for (a, r) in &recs {
                if matches!(r, Recorded::Include { tool, .. } if *tool == inc.tool.as_str()) {
                    ops.push(RecordOp::Remove(*a, r.clone()));
                }
            }
            for (key, value) in &inc.keys {
                ops.push(RecordOp::Add(
                    Audience::Shared,
                    Recorded::Include {
                        file: file.clone(),
                        tool: inc.tool.to_string(),
                        key: key.clone(),
                        value: RecValue::of(value),
                        created,
                    },
                ));
            }
            edits.push(Edit::AddInclude {
                tool: inc.tool.clone(),
                keys: inc.keys.clone(),
            });
            consent = Consent::Proposal(Proposal::Include(inc.setup.clone()));
            // an include line is a setup's edit (10.13)
            working = Some(self.formatted(file, new_text));
        }
        for (a, r) in &recs {
            let Recorded::Include {
                tool,
                key,
                value,
                created,
                ..
            } = r
            else {
                continue;
            };
            if wanted_keys.iter().any(|(t, k)| t == tool && k == key) {
                continue;
            }
            let Some(current) = working.as_deref() else {
                self.settle.push(RecordOp::Remove(*a, r.clone()));
                continue;
            };
            match config::take_out(&name, current, key, &value.value(), *created) {
                Removal::Text(t) => {
                    working = Some(t);
                    edits.push(Edit::RemoveInclude {
                        tool: tool.clone(),
                        key: key.clone(),
                    });
                    ops.push(RecordOp::Remove(*a, r.clone()));
                }
                Removal::Delete => {
                    deleted = true;
                    edits.push(Edit::RemoveInclude {
                        tool: tool.clone(),
                        key: key.clone(),
                    });
                    ops.push(RecordOp::Remove(*a, r.clone()));
                }
                Removal::Absent => self.settle.push(RecordOp::Remove(*a, r.clone())),
                Removal::Manual(line) => {
                    self.notices.push(Notice::ManualRemoval {
                        file: file.clone(),
                        line,
                    });
                    self.settle.push(RecordOp::Remove(*a, r.clone()));
                }
            }
        }
        if edits.is_empty() {
            return Ok(());
        }
        let after = match (deleted, working) {
            (true, _) | (false, None) => After::Deleted,
            (false, Some(t)) if Some(&t) == text.as_ref() => return Ok(()),
            (false, Some(t)) => After::Text {
                text: t,
                mode: FileMode::Plain,
            },
        };
        self.changes.push(Change {
            path: file.clone(),
            ownership: Ownership::Included,
            audience: Audience::Shared,
            consent,
            edits,
            before: text,
            after,
            stuck: false,
            record: ops,
        });
        Ok(())
    }

    // -- runtime directories ------------------------------------------------------------------------------------

    fn runtime(&mut self, want: &[crate::artifact::Runtime]) {
        let recorded: BTreeMap<ArtifactPath, Audience> = self
            .recorded()
            .filter_map(|(a, r)| match r {
                Recorded::Runtime { path } => Some((path.clone(), a)),
                _ => None,
            })
            .collect();
        for w in want {
            if !recorded.contains_key(&w.path) {
                self.settle.push(RecordOp::Add(
                    Audience::Machine,
                    Recorded::Runtime {
                        path: w.path.clone(),
                    },
                ));
            }
        }
        for (path, a) in recorded {
            if want.iter().any(|w| w.path == path) {
                continue;
            }
            let r = Recorded::Runtime { path: path.clone() };
            if self.actual.is_dir(&path) {
                self.changes.push(Change {
                    path,
                    ownership: Ownership::Runtime,
                    audience: a,
                    consent: Consent::None,
                    edits: vec![Edit::DeleteRuntime],
                    before: None,
                    after: After::DirDeleted,
                    stuck: false,
                    record: vec![RecordOp::Remove(a, r)],
                });
            } else {
                self.settle.push(RecordOp::Remove(a, r));
            }
        }
    }
}
