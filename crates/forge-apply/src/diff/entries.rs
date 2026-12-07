//! Settings entries, by settings file.

use forge_core::json_edit::{JsonDoc, JsonEditError};

use super::{DiffError, Differ, Pending};
use crate::artifact::{Audience, Entry, EntryForm, FileMode, Ownership};
use crate::change::{After, Change, Drift, Edit, RecordOp};
use crate::place::ArtifactPath;
use crate::record::{RecValue, Recorded};

/// The settings entries of one file, as they are and as recorded.
struct Settings<'a> {
    file: &'a ArtifactPath,
    doc: JsonDoc,
    recs: Vec<(Audience, Recorded)>,
    /// Whether Forge created the file.
    created: bool,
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
        let created =
            text.is_none() || recs.iter().any(|(_, r)| matches!(r, Recorded::Entry { file_created: true, .. }));
        let audience =
            want.first().map(|e| e.audience).or_else(|| recs.first().map(|(a, _)| *a)).unwrap_or(Audience::Shared);
        let mut s = Settings { file, doc, recs, created };
        let mut out = Pending::default();
        for e in want {
            self.add_entry(&mut s, e, &mut out)?;
        }
        for (a, r) in s.recs.clone() {
            self.remove_entry(&mut s, want, (a, r), &mut out)?;
        }
        let emptied = created && s.doc.is_empty();
        if out.edits.is_empty() || (emptied && text.is_none()) {
            self.settle.extend(out.ops);
            return Ok(());
        }
        let after = if emptied {
            After::Deleted
        } else {
            After::Text { text: self.written(file, audience, s.doc.text().to_owned()), mode: FileMode::Plain }
        };
        self.changes.push(Change {
            path: file.clone(),
            ownership: Ownership::Entry,
            audience,
            consent: self.consent_for(audience),
            edits: out.edits,
            before: text,
            after,
            stuck: false,
            record: out.ops,
        });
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
        let present = match (e.form, s.doc.get(e.key.segments())) {
            (EntryForm::Append, _) => s.doc.has_item(e.key.segments(), &e.value),
            (EntryForm::SetIfAbsent, Some(v)) if v == e.value => true,
            (EntryForm::SetIfAbsent, Some(actual)) => {
                let (file, key, recorded) = (s.file.clone(), e.key.clone(), e.value.clone());
                self.drift.extend(rec.map(|_| Drift::EntryOverridden { file, key, recorded, actual }));
                return Ok(());
            }
            (EntryForm::SetIfAbsent, None) => false,
        };
        if present {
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
            EntryForm::Append => s.doc.append(e.key.segments(), &e.value),
            EntryForm::SetIfAbsent => s.doc.set_absent(e.key.segments(), &e.value),
        }
        .map_err(s.err())?;
        out.edits.push(Edit::AddEntry { key: e.key.clone(), value: e.value.clone() });
        let added = Recorded::Entry { file: s.file.clone(), key: e.key.clone(), value, file_created: s.created };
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
        let removed = if s.doc.has_item(key.segments(), &v) {
            s.doc.remove_item(key.segments(), &v)
        } else {
            s.doc.remove_value(key.segments(), &v)
        }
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
