//! Settings entries, by settings file.

use std::collections::BTreeSet;

use forge_core::json_edit::{JsonDoc, JsonEditError};
use forge_core::keypath::Segments;
use serde_json::Value;

use super::shared::Refused;
use super::{DiffError, Differ, Pending, replacing};
use crate::artifact::{Audience, Entry, EntryForm, FileMode, Ownership};
use crate::change::{After, Change, Drift, Edit, Notice, RecordOp};
use crate::place::ArtifactPath;
use crate::record::{RecValue, Recorded};

/// The settings entries of one file, as they are and as recorded.
struct Settings<'a> {
    file: &'a ArtifactPath,
    doc: JsonDoc,
    recs: Vec<(Audience, Recorded)>,
    /// The keys whose value was there with no record to say whose it is (10.93).
    unclaimed: BTreeSet<Segments>,
}

impl Settings<'_> {
    /// `e` as the record holds it.
    fn recorded(&self, e: &Entry) -> Recorded {
        Recorded::Entry { file: self.file.clone(), key: e.key.clone(), value: RecValue::of(&e.value) }
    }

    fn err(&self) -> impl Fn(JsonEditError) -> DiffError + '_ {
        |source| DiffError::Settings { file: self.file.clone(), source }
    }
}

impl Differ<'_> {
    pub(super) fn entries(&mut self, want: &[Entry]) -> Result<(), DiffError> {
        for file in self.files_of(want.iter().map(|e| &e.file), |r| matches!(r, Recorded::Entry { .. })) {
            let mine: Vec<&Entry> = want.iter().filter(|e| e.file == file).collect();
            self.entries_of(&file, &mine)?;
        }
        Ok(())
    }

    fn entries_of(&mut self, file: &ArtifactPath, want: &[&Entry]) -> Result<(), DiffError> {
        let recs = self.recorded_where(|r| matches!(r, Recorded::Entry { file: f, .. } if f == file));
        let text = self.actual.text(file)?;
        let doc =
            JsonDoc::parse(text.as_deref()).map_err(|source| DiffError::Settings { file: file.clone(), source })?;
        let audience =
            want.first().map(|e| e.audience).or_else(|| recs.first().map(|(a, _)| *a)).unwrap_or(Audience::Shared);
        let mut s = Settings { file, doc, recs, unclaimed: BTreeSet::new() };
        let mut out = Pending::default();
        // a value where a list is wanted now, or a list's item where a value is, first makes place
        let (first, recs) = std::mem::take(&mut s.recs).into_iter().partition(|(_, r)| in_the_way(&s.doc, r, want));
        s.recs = recs;
        self.remove_entries(&mut s, first, &mut out)?;
        for e in want {
            match e.form {
                EntryForm::Append => self.append_entry(&mut s, e, &mut out)?,
                EntryForm::SetIfAbsent => self.set_entry(&mut s, e, &mut out)?,
            }
        }
        let wanted = |r: &Recorded| {
            let Recorded::Entry { key, value, .. } = r else { return true };
            want.iter().any(|e| e.key == *key && (e.form == EntryForm::SetIfAbsent || RecValue::of(&e.value) == *value))
        };
        let stale = s.recs.iter().filter(|(_, r)| !wanted(r)).cloned().collect();
        self.remove_entries(&mut s, stale, &mut out)?;
        if !s.unclaimed.is_empty() {
            let keys = s.unclaimed.into_iter().collect();
            self.notices.push(Notice::AlreadyThere { file: file.clone(), keys });
        }
        if out.edits.is_empty() {
            self.settle.extend(out.ops);
            return Ok(());
        }
        let shown = |edit: &Edit| match edit {
            Edit::AddEntry { key, value } | Edit::ReplaceEntry { key, value } | Edit::RemoveEntry { key, value } => {
                Some(format!("{key} {value}"))
            }
            _ => None,
        };
        let line = out.edits.iter().filter_map(shown).collect::<Vec<_>>().join(", ");
        let what = if want.is_empty() { "take forge's entries out" } else { "add forge's entries" };
        let edit = Change {
            path: file.clone(),
            ownership: Ownership::Entry,
            audience,
            consent: self.consent_for(audience),
            stuck: false,
            before: text,
            after: After::Text { text: self.written(file, audience, s.doc.text().to_owned()), mode: FileMode::Plain },
            edits: out.edits,
            record: out.ops,
        };
        if self.change_shared(edit) == Err(Refused) {
            self.notices.push(Notice::ByHand { file: file.clone(), what: what.to_owned(), line });
        }
        Ok(())
    }

    /// `e`, an item of a list, added unless it is there; one recorded for another audience moves in the record.
    fn append_entry(&mut self, s: &mut Settings<'_>, e: &Entry, out: &mut Pending) -> Result<(), DiffError> {
        let new = s.recorded(e);
        let rec: Vec<_> = s.recs.iter().filter(|(_, r)| *r == new).cloned().collect();
        if s.doc.has_item(&e.key, &e.value) {
            self.present(s, e, &rec);
            return Ok(());
        }
        if !rec.is_empty() {
            self.drift.push(Drift::EntryMissing { file: s.file.clone(), key: e.key.clone(), value: e.value.clone() });
        }
        s.doc.append(&e.key, &e.value).map_err(s.err())?;
        out.edits.push(Edit::AddEntry { key: e.key.clone(), value: e.value.clone() });
        out.ops.extend(replacing(&rec, e.audience, new));
        Ok(())
    }

    /// `e`, the one value of its key, set where there is none or where it still is as Forge wrote it (10.94); one
    /// someone else wrote stays theirs, and is drift where Forge had written it (10.11).
    fn set_entry(&mut self, s: &mut Settings<'_>, e: &Entry, out: &mut Pending) -> Result<(), DiffError> {
        let rec: Vec<_> =
            s.recs.iter().filter(|(_, r)| matches!(r, Recorded::Entry { key, .. } if *key == e.key)).cloned().collect();
        let wrote = |(_, r): &(Audience, Recorded)| match r {
            Recorded::Entry { value, .. } => value.value(),
            _ => Value::Null,
        };
        let (file, key) = (s.file.clone(), e.key.clone());
        let edit = match s.doc.get(&key) {
            Some(actual) if actual == e.value => {
                self.present(s, e, &rec);
                return Ok(());
            }
            Some(actual) if rec.iter().any(|r| wrote(r) == actual) => {
                Edit::ReplaceEntry { key, value: e.value.clone() }
            }
            Some(actual) => {
                if let [first, others @ ..] = rec.as_slice() {
                    self.drift.push(Drift::EntryOverridden { file, key, recorded: wrote(first), actual });
                    self.settle.extend(others.iter().map(|(a, r)| RecordOp::Remove(*a, r.clone())));
                }
                return Ok(());
            }
            None => {
                let gone = |r| Drift::EntryMissing { file, key: key.clone(), value: wrote(r) };
                self.drift.extend(rec.first().map(gone));
                Edit::AddEntry { key, value: e.value.clone() }
            }
        };
        s.doc.set(&e.key, &e.value).map_err(s.err())?;
        out.edits.push(edit);
        out.ops.extend(replacing(&rec, e.audience, s.recorded(e)));
        Ok(())
    }

    /// The record of `e`, which is there: Forge's when `rec` says it wrote it, whatever it was then.
    fn present(&mut self, s: &mut Settings<'_>, e: &Entry, rec: &[(Audience, Recorded)]) {
        if rec.is_empty() {
            if self.record.lacks(self.level, e.audience) {
                s.unclaimed.insert(e.key.clone());
            }
        } else if *rec != [(e.audience, s.recorded(e))] {
            self.settle.extend(replacing(rec, e.audience, s.recorded(e)));
        }
    }

    /// Recorded entries no longer wanted: each taken out of the file, or settled when it is not there.
    fn remove_entries(
        &mut self,
        s: &mut Settings<'_>,
        stale: Vec<(Audience, Recorded)>,
        out: &mut Pending,
    ) -> Result<(), DiffError> {
        for (a, r) in stale {
            let Recorded::Entry { key, value, .. } = &r else { continue };
            let v = value.value();
            let removed =
                if s.doc.has_item(key, &v) { s.doc.remove_item(key, &v) } else { s.doc.remove_value(key, &v) }
                    .map_err(s.err())?;
            if removed {
                out.edits.push(Edit::RemoveEntry { key: key.clone(), value: v });
                out.ops.push(RecordOp::Remove(a, r));
            } else {
                self.settle.push(RecordOp::Remove(a, r));
            }
        }
        Ok(())
    }
}

/// Whether the recorded `r` is in `doc` in another form than its key is wanted in now.
fn in_the_way(doc: &JsonDoc, r: &Recorded, want: &[&Entry]) -> bool {
    let Recorded::Entry { key, value, .. } = r else { return false };
    let value = value.value();
    want.iter().any(|e| {
        e.key == *key
            && match e.form {
                EntryForm::Append => doc.get(key).as_ref() == Some(&value),
                EntryForm::SetIfAbsent => doc.has_item(key, &value),
            }
    })
}
