//! A file the project also writes, compared by what it says: whether an edit changed only what is Forge's, and the
//! project's own text of it, whatever else the file holds by now.

use forge_core::json_edit::JsonDoc;
use forge_core::keypath::Segments;
use forge_core::undo::undone;
use forge_core::{jsonc, toml_doc, yaml};
use forge_packs::model::tool_config::DialectKind;
use forge_tools::config::{HasDialect, Removal, syntax_errors};
use serde_json::Value;

use super::block;
use crate::place::ArtifactPath;
use crate::record::Recorded;

/// What a file's text says, as far as its format can be read.
#[derive(Debug, PartialEq)]
enum Said {
    /// Its value, what holds nothing left out.
    Values(Value),
    /// A module's or a script's text, its spaces left out.
    Text(String),
}

/// What `text` says as `file`'s format; `None` when it does not read.
fn said(file: &ArtifactPath, text: &str) -> Option<Said> {
    let value = match DialectKind::of_config(file.name()) {
        _ if text.trim().is_empty() => Value::Null,
        Some(DialectKind::Json) => jsonc::parse(text).ok()?,
        Some(DialectKind::Toml) => toml_doc::parse(text).ok()?,
        Some(DialectKind::Yaml) => match yaml::parse_lenient(text).ok()?.as_mut_slice() {
            [] => Value::Null,
            [one] => one.take(),
            several => several.iter_mut().map(Value::take).collect(),
        },
        Some(DialectKind::EslintFlat) | None => return Some(Said::Text(text.split_whitespace().collect())),
    };
    Some(Said::Values(value))
}

/// `value` without the members that hold nothing: a file with `repos: []` says what one without `repos` does.
fn held(value: Value) -> Value {
    match value {
        Value::Object(members) => {
            let members = members.into_iter().map(|(k, v)| (k, held(v))).filter(|(_, v)| !v.is_null());
            let members: serde_json::Map<_, _> = members.collect();
            if members.is_empty() { Value::Null } else { Value::Object(members) }
        }
        Value::Array(items) if items.is_empty() => Value::Null,
        other => other,
    }
}

/// `doc` without what is at `key` when `whole`, else without the item `value` of the list there; a list left with one
/// string is that string.
fn without(doc: &mut Value, key: &Segments, value: &Value, whole: bool) {
    let Some((last, table)) = key.split_last() else { return };
    let Some(at) = table.segments().iter().try_fold(doc, |at, k| at.get_mut(k)) else { return };
    let Some(members) = at.as_object_mut() else { return };
    if whole {
        members.remove(last);
    } else if let Some(Value::Array(items)) = members.get_mut(last) {
        items.retain(|i| i != value);
        if let [Value::String(one)] = items.as_slice() {
            members[last] = Value::String(one.clone());
        }
    }
}

/// Whether `after` is `before` but for `touched`, the keys Forge's edit is about and their values, and still reads.
pub(crate) fn changes_only(file: &ArtifactPath, before: &str, after: &str, touched: &[(Segments, Value)]) -> bool {
    let (Some(before_says), Some(after_says)) = (said(file, before), said(file, after)) else { return false };
    let (Said::Values(mut was), Said::Values(mut is)) = (before_says, after_says) else {
        return DialectKind::of_config(file.name()).is_none() || syntax_errors(after) <= syntax_errors(before);
    };
    for (key, value) in touched {
        let whole = [&was, &is].iter().any(|doc| key.get(doc) == Some(value));
        for doc in [&mut was, &mut is] {
            without(doc, key, value, whole);
        }
    }
    held(was) == held(is)
}

/// Whether nothing is said in `text`.
pub(crate) fn says_nothing(file: &ArtifactPath, text: &str) -> bool {
    match said(file, text) {
        Some(Said::Values(value)) => held(value).is_null(),
        Some(Said::Text(text)) => text.is_empty(),
        None => false,
    }
}

/// `text` without the recorded `parts` of Forge's, taken out by what they are; `None` when one cannot be.
pub(crate) fn stripped<'r>(
    file: &ArtifactPath,
    text: &str,
    parts: impl IntoIterator<Item = &'r Recorded>,
) -> Option<String> {
    let mut text = text.to_owned();
    for part in parts {
        match part {
            Recorded::Entry { key, value, .. } => {
                let mut doc = JsonDoc::parse(Some(&text)).ok()?;
                let value = value.value();
                let taken = if doc.has_item(key, &value) {
                    doc.remove_item(key, &value).ok()?
                } else {
                    doc.remove_value(key, &value).ok()?
                };
                if taken {
                    text = doc.text().to_owned();
                }
            }
            Recorded::Block { .. } => {
                if let Some(found) = block::find(&text) {
                    text = block::remove(&text, &found, DialectKind::of_config(file.name()) == Some(DialectKind::Yaml));
                }
            }
            Recorded::Include { key, value, .. } => {
                let dialect = DialectKind::of_config(file.name())?.dialect();
                match dialect.remove_include(&text, key, &value.value(), false) {
                    Removal::Text(t) => text = t,
                    Removal::Absent => {}
                    Removal::Delete | Removal::Manual(_) => return None,
                }
            }
            Recorded::File { .. } | Recorded::Edited { .. } | Recorded::Runtime { .. } => {}
        }
    }
    Some(text)
}

/// The project's own text of a file holding `text` now: what Forge's writes changed put back where it still is as Forge
/// wrote it (`edited`), else its `parts` taken out ([`stripped`]). `None` when that cannot be told.
pub(crate) fn projects_own(
    file: &ArtifactPath,
    text: &str,
    parts: &[&Recorded],
    edited: &[&Recorded],
) -> Option<String> {
    let backs = || {
        edited.iter().filter_map(|r| match r {
            Recorded::Edited { hash, undo, .. } => Some((hash, undone(text, undo)?)),
            _ => None,
        })
    };
    // as Forge left it: what it was is known, whatever it says
    let now = forge_core::hash::Sha256Hex::of_bytes(text.as_bytes());
    if let Some((_, was)) = backs().find(|(hash, _)| **hash == now) {
        return Some(was);
    }
    let stripped = stripped(file, text, parts.iter().copied())?;
    let says = |text: &str| {
        said(file, text).map(|s| match s {
            Said::Values(value) => Said::Values(held(value)),
            text @ Said::Text(_) => text,
        })
    };
    let expected = says(&stripped);
    Some(backs().map(|(_, was)| was).find(|was| says(was) == expected).unwrap_or(stripped))
}
