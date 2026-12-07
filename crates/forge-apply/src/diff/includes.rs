//! Include lines and owned keys in the project's tool configs, by config file.

use forge_tools::config::{DialectKind, HasDialect, IncludeEdit, Removal};

use super::{DiffError, Differ, Pending};
use crate::artifact::{Audience, Consent, FileMode, Include, Ownership, Proposal};
use crate::change::{After, Change, Drift, Edit, Notice, RecordOp};
use crate::place::{ArtifactPath, KeyPath};
use crate::record::{RecValue, Recorded};

/// One config file: as it is, as recorded, and as the change leaves it.
struct Config<'a> {
    file: &'a ArtifactPath,
    text: Option<String>,
    recs: Vec<(Audience, Recorded)>,
    /// Its text with the edits so far.
    working: Option<String>,
    /// Whether a removal deletes it.
    deleted: bool,
    consent: Consent,
    out: Pending,
}

impl Differ<'_> {
    pub(super) fn includes(&mut self, want: &[Include]) -> Result<(), DiffError> {
        for file in self.files_of(want.iter().map(|i| &i.file), |r| matches!(r, Recorded::Include { .. })) {
            let mine: Vec<&Include> = want.iter().filter(|i| i.file == file).collect();
            self.includes_of(&file, &mine)?;
        }
        Ok(())
    }

    fn includes_of(&mut self, file: &ArtifactPath, want: &[&Include]) -> Result<(), DiffError> {
        let recs = self.recorded_where(|r| matches!(r, Recorded::Include { file: f, .. } if f == file));
        let text = self.actual.text(file)?;
        let working = text.clone();
        let mut c =
            Config { file, text, recs, working, deleted: false, consent: Consent::Confirm, out: Pending::default() };
        for inc in want {
            self.add_include(&mut c, inc);
        }
        let wanted = |tool: &str, key: &KeyPath| {
            want.iter().any(|i| i.tool.as_str() == tool && i.keys.iter().any(|(k, _)| k == key))
        };
        for (a, r) in c.recs.clone() {
            if !matches!(&r, Recorded::Include { tool, key, .. } if wanted(tool, key)) {
                self.remove_include(&mut c, a, r);
            }
        }
        let after = match (c.deleted, c.working) {
            _ if c.out.edits.is_empty() => return Ok(()),
            (true, _) | (false, None) => After::Deleted,
            (false, Some(t)) if Some(&t) == c.text.as_ref() => return Ok(()),
            (false, Some(t)) => After::Text { text: t, mode: FileMode::Plain },
        };
        self.changes.push(Change {
            path: file.clone(),
            ownership: Ownership::Included,
            audience: Audience::Shared,
            consent: c.consent,
            edits: c.out.edits,
            before: c.text,
            after,
            stuck: false,
            record: c.out.ops,
        });
        Ok(())
    }

    /// Whether each of `inc`'s keys holds in the config; a recorded one that does not is drift.
    fn include_holds(&mut self, c: &Config<'_>, inc: &Include) -> bool {
        let mut holds = true;
        for (key, value) in &inc.keys {
            let dialect = || DialectKind::of_config(c.file.rel()).map(|k| k.dialect());
            let found = c.text.as_deref().and_then(|t| dialect()?.get(t, key.segments()));
            let here = forge_tools::config::holds(found.as_ref(), value);
            let recorded = c.recs.iter().find_map(|(_, r)| match r {
                Recorded::Include { tool, key: k, value, .. } if *tool == inc.tool.as_str() && k == key => Some(value),
                _ => None,
            });
            if let Some(rv) = recorded.filter(|_| !here) {
                let (file, tool, key, recorded) = (c.file.clone(), inc.tool.to_string(), key.clone(), rv.value());
                self.drift.push(Drift::IncludeMissing { file, tool, key, recorded, actual: found });
            }
            holds &= here;
        }
        holds
    }

    /// `inc` written where one of its keys does not hold, as its setup proposes (a manual one is a notice).
    fn add_include(&mut self, c: &mut Config<'_>, inc: &Include) {
        if self.include_holds(c, inc) {
            return;
        }
        let new_text = match &inc.edit {
            IncludeEdit::AlreadyIncluded => return,
            IncludeEdit::Edited(t) | IncludeEdit::Created(t) => t.clone(),
            IncludeEdit::Manual(line) => {
                let (file, tool, line) = (c.file.clone(), inc.tool.clone(), line.clone());
                return self.notices.push(Notice::ManualInclude { file, tool, line });
            }
        };
        let created =
            c.text.is_none() || c.recs.iter().any(|(_, r)| matches!(r, Recorded::Include { created: true, .. }));
        let mine =
            c.recs.iter().filter(|(_, r)| matches!(r, Recorded::Include { tool, .. } if *tool == inc.tool.as_str()));
        c.out.ops.extend(mine.map(|(a, r)| RecordOp::Remove(*a, r.clone())));
        c.out.ops.extend(inc.keys.iter().map(|(key, value)| {
            let (file, tool, key, value) = (c.file.clone(), inc.tool.to_string(), key.clone(), RecValue::of(value));
            RecordOp::Add(Audience::Shared, Recorded::Include { file, tool, key, value, created })
        }));
        c.out.edits.push(Edit::AddInclude { tool: inc.tool.clone(), keys: inc.keys.clone() });
        c.consent = Consent::Proposal(Proposal::Include(inc.setup.clone()));
        // an include line is a setup's edit (10.13)
        c.working = Some(self.formatted(c.file, new_text));
    }

    /// A recorded key no longer wanted: taken out of the config as its dialect can, else settled (with a notice when
    /// it is the person's to take out).
    fn remove_include(&mut self, c: &mut Config<'_>, a: Audience, r: Recorded) {
        let Recorded::Include { tool, key, value, created, .. } = &r else {
            return;
        };
        let name = c.file.rel();
        let removal = match (c.working.as_deref(), DialectKind::of_config(name)) {
            (None, _) => Removal::Absent,
            (Some(current), Some(kind)) => {
                kind.dialect().remove_include(current, key.segments(), &value.value(), *created)
            }
            (Some(_), None) => Removal::Manual(format!("take {key} = {} out of {name}", value.value())),
        };
        match removal {
            Removal::Text(t) => c.working = Some(t),
            Removal::Delete => c.deleted = true,
            Removal::Absent => return self.settle.push(RecordOp::Remove(a, r)),
            Removal::Manual(line) => {
                self.notices.push(Notice::ManualRemoval { file: c.file.clone(), line });
                return self.settle.push(RecordOp::Remove(a, r));
            }
        }
        c.out.edits.push(Edit::RemoveInclude { tool: tool.clone(), key: key.clone() });
        c.out.ops.push(RecordOp::Remove(a, r));
    }
}
