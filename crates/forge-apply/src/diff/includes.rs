//! Include lines and owned keys in the project's tool configs, by config file.

use std::collections::BTreeSet;

use forge_core::undo::{back, undone};
use forge_tools::config::{DialectKind, IncludeEdit, dialect};
use serde_json::Value;

use super::shared::Refused;
use super::{DiffError, Differ, Pending};
use crate::artifact::{Audience, Consent, FileMode, Include, Ownership, Proposal};
use crate::change::{After, Change, Drift, Edit, Notice, RecordOp};
use crate::edit::shared::stripped;
use crate::place::ArtifactPath;
use crate::record::{RecValue, Recorded};
use forge_core::keypath::Segments;

/// One config file: as it is, as recorded, and as the change leaves it.
struct Config<'a> {
    file: &'a ArtifactPath,
    text: Option<String>,
    recs: Vec<(Audience, Recorded)>,
    /// Its text with the edits so far.
    working: Option<String>,
    /// The setups proposing the edits so far; none where Forge's own are only taken out.
    proposals: BTreeSet<Proposal>,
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
        let mut c = Config { file, text, recs, working, proposals: BTreeSet::new(), out: Pending::default() };
        for inc in want {
            self.add_include(&mut c, inc);
        }
        let wanted = |tool: &str, key: &Segments| {
            want.iter().any(|i| i.tool.as_str() == tool && i.keys.iter().any(|(k, _)| k == key))
        };
        for (a, r) in c.recs.clone() {
            if !matches!(&r, Recorded::Include { tool, key, .. } if wanted(tool, key)) {
                self.remove_include(&mut c, a, r);
            }
        }
        if c.out.edits.is_empty() {
            self.settle.extend(c.out.ops);
            return Ok(());
        }
        let by_hand: Vec<Notice> = c.out.edits.iter().filter_map(|edit| by_hand(file, edit)).collect();
        let edit = Change {
            path: file.clone(),
            ownership: Ownership::Included,
            audience: Audience::Shared,
            consent: if c.proposals.is_empty() { Consent::Confirm } else { Consent::Proposed(c.proposals) },
            stuck: false,
            before: c.text,
            after: After::Text { text: c.working.unwrap_or_default(), mode: FileMode::Plain },
            edits: c.out.edits,
            record: c.out.ops,
        };
        if self.change_shared(edit) == Err(Refused) {
            self.notices.extend(by_hand);
        }
        Ok(())
    }

    /// Whether each of `inc`'s keys holds in the config; a recorded one that does not is drift.
    fn include_holds(&mut self, c: &Config<'_>, inc: &Include) -> bool {
        let mut holds = true;
        for (key, value) in &inc.keys {
            let read = |text: &str| dialect(DialectKind::of_config(c.file.rel())?).get(text, key);
            let found = c.text.as_deref().and_then(read);
            let here = forge_tools::config::holds(found.as_ref(), value);
            let recorded = c.recs.iter().find_map(|(_, r)| match r {
                Recorded::Include { tool, key: k, value, .. } if *tool == inc.tool.as_str() && k == key => Some(value),
                _ => None,
            });
            if let Some(rv) = recorded.filter(|_| !here) {
                let (file, key, recorded) = (c.file.clone(), key.clone(), rv.value());
                self.drift.push(Drift::IncludeMissing { file, key, recorded, actual: found });
            }
            holds &= here;
        }
        holds
    }

    /// `inc` written where one of its keys does not hold, as its setup proposes (a manual one is a notice).
    fn add_include(&mut self, c: &mut Config<'_>, inc: &Include) {
        // 05.90: declined, it is neither proposed nor written
        if self.include_holds(c, inc) || inc.declined {
            return;
        }
        let new_text = match &inc.edit {
            IncludeEdit::AlreadyIncluded => return,
            IncludeEdit::Edited(t) | IncludeEdit::Created(t) => t.clone(),
            IncludeEdit::Manual(line) => {
                let what = format!("add {}'s include", inc.tool);
                return self.notices.push(Notice::ByHand { file: c.file.clone(), what, line: line.clone() });
            }
        };
        // an include line is a setup's edit (10.13); one of another tool made here before it stays
        let written = self.formatted(c.file, new_text);
        let text = c.text.clone().unwrap_or_default();
        let working = match c.working.as_ref().filter(|w| **w != text) {
            None => Some(written.clone()),
            Some(working) => undone(working, &back(&written, &text)),
        };
        let Some(working) = working else {
            let edit = Edit::AddInclude { tool: inc.tool.clone(), keys: inc.keys.clone() };
            return self.notices.extend(by_hand(c.file, &edit));
        };
        c.working = Some(working);
        let mine =
            c.recs.iter().filter(|(_, r)| matches!(r, Recorded::Include { tool, .. } if *tool == inc.tool.as_str()));
        c.out.ops.extend(mine.map(|(a, r)| RecordOp::Remove(*a, r.clone())));
        c.out.ops.extend(inc.keys.iter().map(|(key, value)| {
            let (file, tool, key, value) = (c.file.clone(), inc.tool.to_string(), key.clone(), RecValue::of(value));
            RecordOp::Add(Audience::Shared, Recorded::Include { file, tool, key, value })
        }));
        c.out.edits.push(Edit::AddInclude { tool: inc.tool.clone(), keys: inc.keys.clone() });
        c.proposals.insert(Proposal::Include(inc.setup.clone()));
    }

    /// A recorded key no longer wanted: taken out of the config as its dialect can, else settled (with a notice when
    /// it is the person's to take out).
    fn remove_include(&mut self, c: &mut Config<'_>, a: Audience, r: Recorded) {
        let Recorded::Include { tool, key, value, .. } = &r else {
            return;
        };
        let here = DialectKind::of_config(c.file.rel()).zip(c.working.as_deref()).is_some_and(|(kind, text)| {
            forge_tools::config::holds(dialect(kind).get(text, key).as_ref(), &value.value())
        });
        if !here {
            return self.settle.push(RecordOp::Remove(a, r));
        }
        let edit = Edit::RemoveInclude { tool: tool.clone(), key: key.clone(), value: value.value() };
        // the last part of Forge's there gives the project's own text back (10.62), whatever the dialect can take out
        let last = !self.parts_left(c.file, &c.out.ops).iter().any(|(_, other)| *other != r);
        match stripped(c.file, c.working.as_deref().unwrap_or_default(), [&r]) {
            Some(text) => c.working = Some(text),
            None if last => {}
            None => {
                self.notices.extend(by_hand(c.file, &edit));
                return self.settle.push(RecordOp::Remove(a, r));
            }
        }
        c.out.edits.push(edit);
        c.out.ops.push(RecordOp::Remove(a, r));
    }
}

/// What to do by hand where Forge does not make `edit` of an include.
fn by_hand(file: &ArtifactPath, edit: &Edit) -> Option<Notice> {
    let named = |key: &Segments, value: &Value| {
        if key.is_empty() { value.to_string() } else { format!("{key} = {value}") }
    };
    let (what, line) = match edit {
        Edit::AddInclude { tool, keys } => {
            let lines: Vec<String> = keys.iter().map(|(key, value)| named(key, value)).collect();
            (format!("add {tool}'s include"), lines.join(", "))
        }
        Edit::RemoveInclude { tool, key, value } => (format!("take {tool}'s include out"), named(key, value)),
        _ => return None,
    };
    Some(Notice::ByHand { file: file.clone(), what, line })
}
