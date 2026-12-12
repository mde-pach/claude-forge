//! Recording decisions in `forge.yaml` and the personal file (07.26, 07.27, 05.77): entries are added to the
//! block-style `decisions` mapping in place, the rest of the file as written; a flow-style mapping cannot be edited,
//! so its entries are given back for the person to add.

use std::path::Path;

use crate::exit::AppError;
use crate::project::read_optional;

/// The decisions key.
const DECISIONS: &str = "decisions";
/// A declined setup's reason when the person types none (05.77).
pub(crate) const DECLINED: &str = "declined at forge apply";

/// One decision to record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Entry {
    /// `<id>: project`.
    Project(String),
    /// `<id>: personal`.
    Personal(String),
    /// `<id>: {off: <reason>}`.
    Off(String, String),
}

impl Entry {
    /// The id it decides.
    fn id(&self) -> &str {
        match self {
            Entry::Project(id) | Entry::Personal(id) | Entry::Off(id, _) => id,
        }
    }

    /// The entry as one line of a block mapping (no indent).
    pub(crate) fn line(&self) -> String {
        match self {
            Entry::Project(id) => format!("{id}: project"),
            Entry::Personal(id) => format!("{id}: personal"),
            Entry::Off(id, reason) => format!("{id}: {{off: {}}}", serde_json::to_string(reason).unwrap_or_default()),
        }
    }
}

/// What recording did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Recorded {
    /// Written.
    Written,
    /// The mapping is flow-style: these lines are for the person to add (07.27).
    ByHand(Vec<String>),
}

/// Adds `entries` to `text`'s `decisions` (a new file when `None`).
fn edit(text: Option<&str>, entries: &[Entry]) -> Result<String, Vec<String>> {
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
        let key = format!("{}:", entry.id());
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

/// Records `entries` in the file at `path`.
pub(crate) fn record(path: &Path, entries: &[Entry]) -> Result<Recorded, AppError> {
    if entries.is_empty() {
        return Ok(Recorded::Written);
    }
    let before =
        read_optional(path).map_err(|e| AppError::io(path, e))?.map(|b| String::from_utf8_lossy(&b).into_owned());
    match edit(before.as_deref(), entries) {
        Ok(text) => {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(|e| AppError::io(dir, e))?;
            }
            std::fs::write(path, text).map_err(|e| AppError::io(path, e))?;
            Ok(Recorded::Written)
        }
        Err(lines) => Ok(Recorded::ByHand(lines)),
    }
}
