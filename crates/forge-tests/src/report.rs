//! Reading `--json` reports (11.26, 11 "Report sections"): notes, findings and sections, with assertions that show
//! the whole run when they fail.

use serde_json::Value;

use crate::run::Run;

/// The texts of a report's notes of `kind`.
#[track_caller]
pub fn note_texts(run: &Run, kind: &str) -> Vec<String> {
    run.notes()
        .iter()
        .filter(|n| n["kind"] == kind)
        .map(|n| n["text"].as_str().unwrap_or_default().to_string())
        .collect()
}

/// Asserts exactly one note about `rule` whose text is `text`, of `kind` (notes are per rule: another rule may carry
/// the same text).
#[track_caller]
pub fn assert_one_note(run: &Run, kind: &str, rule: &str, text: &str) {
    let notes: Vec<Value> = run.notes().into_iter().filter(|n| n["text"] == text && n["about"] == rule).collect();
    assert_eq!(notes.len(), 1, "one note {text:?} about {rule}\n{run:?}");
    assert_eq!(notes[0]["kind"], kind, "{run:?}");
}

/// Asserts a note of `kind` whose text starts with `prefix`.
#[track_caller]
pub fn assert_note_starts(run: &Run, kind: &str, prefix: &str) {
    assert!(note_texts(run, kind).iter().any(|t| t.starts_with(prefix)), "no {kind} note starting {prefix:?}\n{run:?}");
}

/// The findings of `rule` as `(path, line, message)`, in report order (`path` and `line` empty/0 when absent).
#[track_caller]
pub fn finding_tuples(run: &Run, rule: &str) -> Vec<(String, u64, String)> {
    run.findings_of(rule)
        .iter()
        .map(|f| {
            (
                f["path"].as_str().unwrap_or_default().to_string(),
                f["line"].as_u64().unwrap_or(0),
                f["message"].as_str().unwrap_or_default().to_string(),
            )
        })
        .collect()
}

/// Asserts `value[key]`, rendered as JSON, contains `text`.
#[track_caller]
pub fn section_has(value: &Value, key: &str, text: &str) {
    let section = value[key].to_string();
    assert!(section.contains(text), "{key} lacks {text:?}: {section}");
}

/// Asserts `value[key]`, rendered as JSON, does not contain `text`.
#[track_caller]
pub fn section_lacks(value: &Value, key: &str, text: &str) {
    let section = value[key].to_string();
    assert!(!section.contains(text), "{key} has {text:?}: {section}");
}

/// The entry of `id` in a report section: an array of objects with `id` (or of ids), or a map keyed by id.
pub fn entry<'a>(section: &'a Value, id: &str) -> Option<&'a Value> {
    match section {
        Value::Array(items) => items.iter().find(|e| e["id"] == id || e.as_str() == Some(id)),
        Value::Object(map) => map.get(id),
        _ => None,
    }
}

/// The first object whose `id` is `id` anywhere below `value` (an entry of a status section).
pub fn find_id<'a>(value: &'a Value, id: &str) -> Option<&'a Value> {
    match value {
        Value::Object(map) => {
            if map.get("id").and_then(Value::as_str) == Some(id) {
                return Some(value);
            }
            map.values().find_map(|v| find_id(v, id))
        }
        Value::Array(items) => items.iter().find_map(|v| find_id(v, id)),
        _ => None,
    }
}
