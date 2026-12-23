//! Recording decisions in `forge.yaml` and the personal file (07.26, 07.27, 05.77): entries are added to the
//! block-style `decisions` mapping in place, the rest of the file as written; a flow-style mapping cannot be edited,
//! so its entries are given back for the person to add.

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

/// `text` (a new file when `None`) with `entries` in its block-style `decisions`, an entry whose id the mapping holds
/// replacing it (10.82); the rest as written. A flow-style mapping cannot be edited: its lines are given back, for the
/// person to add (07.27).
pub(crate) fn record(text: Option<&str>, entries: &[Entry]) -> Result<String, Vec<String>> {
    let lines: Vec<String> = entries.iter().map(Entry::line).collect();
    let Some(text) = text else {
        return Ok(format!("{DECISIONS}:\n{}", lines.iter().map(|l| format!("  {l}\n")).collect::<String>()));
    };
    let all: Vec<&str> = text.lines().collect();
    let head = format!("{DECISIONS}:");
    let Some(at) = all.iter().position(|l| l.starts_with(&head)) else {
        let mut out = text.to_owned();
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(&head);
        out.push('\n');
        for l in &lines {
            out.push_str(&format!("  {l}\n"));
        }
        return Ok(out);
    };
    let rest = all[at][head.len()..].trim();
    if !rest.is_empty() && !rest.starts_with('#') {
        return Err(lines);
    }
    let mut end = at + 1;
    let mut indent = None;
    while end < all.len() {
        let l = all[end];
        if l.trim().is_empty() || l.trim_start().starts_with('#') {
            end += 1;
            continue;
        }
        let width = l.len() - l.trim_start().len();
        if width == 0 {
            break;
        }
        indent.get_or_insert(width);
        end += 1;
    }
    while end > at + 1 && all[end - 1].trim().is_empty() {
        end -= 1;
    }
    let pad = " ".repeat(indent.unwrap_or(2));
    let mut out: Vec<String> = all[..end].iter().map(|s| (*s).to_owned()).collect();
    // 10.82: an entry whose id the mapping holds replaces it.
    let mut added = Vec::new();
    for (entry, line) in entries.iter().zip(&lines) {
        let key = format!("{}:", entry.id);
        let held = out[at + 1..]
            .iter()
            .position(|l| l.len() - l.trim_start().len() == pad.len() && l.trim_start().starts_with(&key));
        match held {
            Some(i) => {
                let first = at + 1 + i;
                out[first] = format!("{pad}{line}");
                // A held entry written over several lines loses its deeper ones.
                while out
                    .get(first + 1)
                    .is_some_and(|l| !l.trim().is_empty() && l.len() - l.trim_start().len() > pad.len())
                {
                    out.remove(first + 1);
                }
            }
            None => added.push(format!("{pad}{line}")),
        }
    }
    out.extend(added);
    out.extend(all[end..].iter().map(|s| (*s).to_owned()));
    let mut joined = out.join("\n");
    joined.push('\n');
    Ok(joined)
}
