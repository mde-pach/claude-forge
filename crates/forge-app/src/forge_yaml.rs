//! Recording decisions in `forge.yaml` and the personal file (07.26, 07.27, 05.77): entries are added to the
//! `decisions` mapping in place, the rest of the file as written; a flow-style one holding entries cannot be edited, so
//! the new ones are given back for the person to add.

use forge_core::ids::SetupId;
use forge_core::yaml::parse_strict;
use forge_core::yaml_edit;
use forge_project::packs::model::project::Decision;

/// The decisions key.
const DECISIONS: &str = "decisions";
/// A declined setup's reason when the person types none (05.77).
pub(crate) const DECLINED: &str = "declined at forge apply";
/// An off answer's reason when the person types none (10.80).
pub(crate) const OFF: &str = "off at forge apply";

/// One decision to record: who the item or pack `id` binds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    /// The id it decides.
    pub(crate) id: String,
    /// What is decided.
    pub(crate) says: Decision,
}

impl Entry {
    /// A setup declined for `reason` (05.77).
    pub(crate) fn declined(setup: &SetupId, reason: String) -> Entry {
        Entry { id: setup.to_string(), says: Decision::Off(reason) }
    }

    /// The entry as one line of a block mapping (no indent).
    pub(crate) fn line(&self) -> String {
        let id = &self.id;
        match &self.says {
            Decision::Project => format!("{id}: project"),
            Decision::Personal => format!("{id}: personal"),
            Decision::Off(reason) => format!("{id}: {{off: {}}}", serde_json::Value::String(reason.clone())),
        }
    }
}

/// `text` (a new file when `None`) with `entries` in its `decisions`, an entry whose id the mapping holds replacing it
/// (10.82); the rest as written. A flow-style mapping holding entries cannot be edited: the lines are given back, for
/// the person to add (07.27).
pub(crate) fn record(text: Option<&str>, entries: &[Entry]) -> Result<String, Vec<String>> {
    let edited = entries.iter().try_fold(text.unwrap_or_default().to_owned(), |text, entry| {
        let doc = parse_strict(&text).unwrap_or_default();
        if doc.get(DECISIONS).and_then(|d| d.get(&entry.id)).is_some() {
            yaml_edit::replace(&text, &path(&entry.id), &entry.line())
        } else {
            yaml_edit::append(&text, &[DECISIONS.to_owned()], &[entry.line()])
        }
    });
    edited.ok_or_else(|| entries.iter().map(Entry::line).collect())
}

/// `text` without the decision of `id`; `None` when the mapping is flow-style.
pub(crate) fn forget(text: &str, id: &str) -> Option<String> {
    yaml_edit::remove(text, &path(id))
}

/// Where the decision of `id` is.
fn path(id: &str) -> [String; 2] {
    [DECISIONS.to_owned(), id.to_owned()]
}
