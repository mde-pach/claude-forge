//! Settings entries, by settings file.

use forge_core::json_edit::{JsonDoc, JsonEditError};
use forge_core::keypath::Segments;

use super::shared::{Refused, SharedEdit};
use super::{DiffError, Differ, Pending};
use crate::artifact::{Audience, Entry, EntryForm, Ownership};
use crate::change::{Drift, Edit, Notice, RecordOp};
use crate::place::ArtifactPath;
use crate::record::{RecValue, Recorded};

/// The settings entries of one file, as they are and as recorded.
struct Settings<'a> {
    file: &'a ArtifactPath,
    doc: JsonDoc,
    recs: Vec<(Audience, Recorded)>,
    /// The keys whose value was there with no record to say whose it is (10.93).
    unclaimed: Vec<Segments>,
}

impl Settings<'_> {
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
        let mut s = Settings { file, doc, recs, unclaimed: Vec::new() };
        let mut out = Pending::default();
        for e in want {
            self.add_entry(&mut s, e, &mut out)?;
        }
        for (a, r) in s.recs.clone() {
            self.remove_entry(&mut s, want, (a, r), &mut out)?;
        }
        if !s.unclaimed.is_empty() {
            s.unclaimed.dedup();
            self.notices.push(Notice::AlreadyThere { file: file.clone(), keys: s.unclaimed });
        }
        if out.edits.is_empty() {
            self.settle.extend(out.ops);
            return Ok(());
        }
        let shown = |edit: &Edit| match edit {
            Edit::AddEntry { key, value } | Edit::RemoveEntry { key, value } => Some(format!("{key} {value}")),
            _ => None,
        };
        let line = out.edits.iter().filter_map(shown).collect::<Vec<_>>().join(", ");
        let what = if want.is_empty() { "take forge's entries out" } else { "add forge's entries" };
        let edit = SharedEdit {
            file,
            ownership: Ownership::Entry,
            audience,
            consent: self.consent_for(audience),
            stuck: false,
            before: text,
            after: self.written(file, audience, s.doc.text().to_owned()),
            out,
        };
        if self.change_shared(edit) == Err(Refused) {
            self.notices.push(Notice::ByHand { file: file.clone(), what: what.to_owned(), line });
        }
        Ok(())
    }

    /// `e` added unless it is there. A recorded value someone else replaced stays theirs; a present entry recorded for
    /// another audience moves in the record.
    fn add_entry(&mut self, s: &mut Settings<'_>, e: &Entry, out: &mut Pending) -> Result<(), DiffError> {
        let value = RecValue::of(&e.value);
        let rec = s
            .recs
            .iter()
            .find(|(_, r)| matches!(r, Recorded::Entry { key, value: v, .. } if *key == e.key && *v == value));
        let present = match (e.form, s.doc.get(&e.key)) {
            (EntryForm::Append, _) => s.doc.has_item(&e.key, &e.value),
            (EntryForm::SetIfAbsent, Some(v)) if v == e.value => true,
            (EntryForm::SetIfAbsent, Some(actual)) => {
                let (file, key, recorded) = (s.file.clone(), e.key.clone(), e.value.clone());
                self.drift.extend(rec.map(|_| Drift::EntryOverridden { file, key, recorded, actual }));
                return Ok(());
            }
            (EntryForm::SetIfAbsent, None) => false,
        };
        if present {
            if rec.is_none() && self.record.lacks(self.level, e.audience) {
                s.unclaimed.push(e.key.clone());
            }
            if let Some((a, r)) = rec.filter(|(a, _)| *a != e.audience) {
                self.settle.extend([RecordOp::Remove(*a, r.clone()), RecordOp::Add(e.audience, r.clone())]);
            }
            return Ok(());
        }
        if let Some((a, r)) = rec {
            self.drift.push(Drift::EntryMissing { file: s.file.clone(), key: e.key.clone(), value: e.value.clone() });
            out.ops.push(RecordOp::Remove(*a, r.clone()));
        }
        match e.form {
            EntryForm::Append => s.doc.append(&e.key, &e.value),
            EntryForm::SetIfAbsent => s.doc.set_absent(&e.key, &e.value),
        }
        .map_err(s.err())?;
        out.edits.push(Edit::AddEntry { key: e.key.clone(), value: e.value.clone() });
        let added = Recorded::Entry { file: s.file.clone(), key: e.key.clone(), value };
        out.ops.push(RecordOp::Add(e.audience, added));
        Ok(())
    }

    /// A recorded entry no longer wanted: taken out of the file, or settled when it is not there.
    fn remove_entry(
        &mut self,
        s: &mut Settings<'_>,
        want: &[&Entry],
        (a, r): (Audience, Recorded),
        out: &mut Pending,
    ) -> Result<(), DiffError> {
        let Recorded::Entry { key, value, .. } = &r else {
            return Ok(());
        };
        if want.iter().any(|e| e.key == *key && RecValue::of(&e.value) == *value) {
            return Ok(());
        }
        let v = value.value();
        let removed = if s.doc.has_item(key, &v) { s.doc.remove_item(key, &v) } else { s.doc.remove_value(key, &v) }
            .map_err(s.err())?;
        if removed {
            out.edits.push(Edit::RemoveEntry { key: key.clone(), value: v });
            out.ops.push(RecordOp::Remove(a, r));
        } else {
            self.settle.push(RecordOp::Remove(a, r));
        }
        Ok(())
    }
}
