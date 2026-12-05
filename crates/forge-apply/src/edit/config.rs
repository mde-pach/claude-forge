//! Reading and taking out what Forge owns in a project's tool config (an include line, an owned key) from the
//! record alone (10.57): the format comes from the file's extension, the key and value from the record. Adding
//! an include is forge-tools' dialect's (06.61); taking it out has no dialect operation, so it is here, by the
//! same syntax trees (TOML: `toml_edit`; JSON: the positional JSONC parse; a JavaScript module: its import line
//! and spread, as the dialect writes them).

use forge_tools::config::{DialectKind, IncludeAt, IncludeEdit, ListForm, same_path};
use serde_json::Value;
use toml_edit::{DocumentMut, Item, TableLike};

use crate::edit::json::JsonDoc;
use crate::place::KeyPath;

/// The value at a key path of a parsed config, as JSON.
fn at<'v>(doc: &'v Value, key: &KeyPath) -> Option<&'v Value> {
    key.segments().iter().try_fold(doc, |at, k| at.get(k))
}

/// Whether `found` holds what Forge recorded at a key: the same value, or (an include path) a list or string naming it.
pub(crate) fn holds(found: Option<&Value>, recorded: &Value) -> bool {
    match (found, recorded) {
        (Some(Value::String(f)), Value::String(r)) => same_path(f, r),
        (Some(Value::Array(items)), Value::String(r)) => items.iter().any(|i| i.as_str().is_some_and(|s| same_path(s, r))),
        (Some(f), r) => f == r,
        (None, _) => false,
    }
}

/// What a config holds at a key (`None` when the key is absent, or the format cannot be read).
pub(crate) fn value_at(file: &str, text: &str, key: &KeyPath) -> Option<Value> {
    match kind_of(file)? {
        DialectKind::Toml => forge_core::toml_doc::parse(text).ok().and_then(|d| at(&d, key).cloned()),
        DialectKind::Json => forge_core::jsonc::parse(text).ok().and_then(|d| at(&d, key).cloned()),
        DialectKind::Yaml => forge_core::yaml::parse_strict(text).ok().and_then(|d| at(&d.value, key).cloned()),
        DialectKind::EslintFlat => {
            let paths = DialectKind::EslintFlat.dialect().included(text, &module_at()).ok()?;
            (!paths.is_empty()).then(|| Value::Array(paths.into_iter().map(Value::String).collect()))
        }
    }
}

/// A config's format from its name alone: a JavaScript module is ESLint's flat config, the one module dialect.
fn kind_of(file: &str) -> Option<DialectKind> {
    DialectKind::of_file(file).or_else(|| {
        let ext = file.rsplit_once('.').map(|(_, e)| e)?;
        matches!(ext, "js" | "mjs" | "cjs" | "ts" | "mts" | "cts").then_some(DialectKind::EslintFlat)
    })
}

fn module_at() -> IncludeAt<'static> {
    IncludeAt { table: None, key: None, list: ListForm::Single }
}

/// The result of taking an owned key or include out of a config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TakenOut {
    /// The new text.
    Text(String),
    /// The config holds nothing else and Forge created it: delete it.
    Delete,
    /// It is not there (or holds another value): nothing to take out.
    Absent,
    /// Forge cannot take it out structurally; what to do.
    Manual(String),
}

/// Takes `key` = `value` out of `text`. `created`: Forge created the file, which goes when left holding nothing.
pub(crate) fn take_out(file: &str, text: &str, key: &KeyPath, value: &Value, created: bool) -> TakenOut {
    let manual = || TakenOut::Manual(format!("take {key} = {value} out of {file}"));
    let kind = kind_of(file);
    let out = match kind {
        Some(DialectKind::Toml) => toml_take_out(text, key, value, created).unwrap_or_else(manual),
        Some(DialectKind::Json) => json_take_out(text, key, value, created).unwrap_or_else(manual),
        Some(DialectKind::EslintFlat) => module_take_out(text, value, created),
        Some(DialectKind::Yaml) | None => manual(),
    };
    match (out, kind, value) {
        (TakenOut::Text(t), Some(kind), Value::String(path)) => TakenOut::Text(as_before(kind, text, t, key, path)),
        (other, _, _) => other,
    }
}

/// The text before the include was added, when the dialect's own include turns one of the candidates back into
/// `text` exactly (an include that made a string a list, or reflowed a module's export); else the structural removal.
/// So `forge remove` leaves the file as it was (10.61) wherever the dialect's edit can be undone exactly.
fn as_before(kind: DialectKind, text: &str, removed: String, key: &KeyPath, path: &str) -> String {
    let segs = key.segments();
    let table = (segs.len() > 1).then(|| segs[..segs.len() - 1].join("."));
    let last = segs.last().map(String::as_str);
    let reproduces = |candidate: &str| {
        [ListForm::Single, ListForm::List].into_iter().any(|list| {
            let at = IncludeAt { table: table.as_deref(), key: last, list };
            kind.dialect().include(candidate, &at, path) == IncludeEdit::Edited(text.to_owned())
        })
    };
    // Undoing the dialect's reshaping first: when both forms reproduce the text, the reshaped one was the more
    // likely original (a one-item list is rarer than a string).
    let mut candidates = Vec::new();
    match kind {
        DialectKind::Json => {
            if let Some(c) = JsonDoc::parse(Some(&removed)).ok().and_then(|mut d| d.collapse(key).then(|| d.text().to_owned())) {
                candidates.push(c);
            }
        }
        DialectKind::Toml => {
            if let Some(c) = toml_collapse(&removed, segs) {
                candidates.push(c);
            }
        }
        DialectKind::EslintFlat => candidates.extend(module_candidates(text, path)),
        DialectKind::Yaml => {}
    }
    candidates.push(removed.clone());
    candidates.into_iter().find(|c| reproduces(c)).unwrap_or(removed)
}

/// The TOML text with the one-string list at `segs` made that string.
fn toml_collapse(text: &str, segs: &[String]) -> Option<String> {
    let mut doc = text.parse::<DocumentMut>().ok()?;
    let (last, tables) = segs.split_last()?;
    let mut t: &mut dyn TableLike = doc.as_table_mut();
    for seg in tables {
        t = t.get_mut(seg)?.as_table_like_mut()?;
    }
    let item = t.get_mut(last)?;
    let arr = item.as_array()?;
    let only = match arr.iter().collect::<Vec<_>>().as_slice() {
        [one] => one.as_str()?.to_owned(),
        _ => return None,
    };
    let decor = arr.decor().clone();
    let mut v = toml_edit::Value::from(only);
    *v.decor_mut() = decor;
    *item = Item::Value(v);
    Some(doc.to_string())
}

/// The texts a module may have been before the dialect added its import and spread: each way of taking the import
/// line out, each separator and each whitespace the spread's insertion may have trimmed.
fn module_candidates(text: &str, path: &str) -> Vec<String> {
    let names_path = |l: &str| {
        let t = l.trim();
        (t.starts_with("import ") || t.contains("require(")) && t.contains(path.trim_start_matches("./"))
    };
    let lines: Vec<&str> = text.lines().collect();
    let Some(i) = lines.iter().position(|l| names_path(l)) else { return Vec::new() };
    let mut imports = Vec::new();
    for skip_blank in [false, true] {
        let mut kept: Vec<&str> = lines.clone();
        kept.remove(i);
        if skip_blank {
            if kept.get(i).is_some_and(|l| l.trim().is_empty()) {
                kept.remove(i);
            } else {
                continue;
            }
        }
        let mut t = kept.join("\n");
        if text.ends_with('\n') {
            t.push('\n');
        }
        imports.push(t);
    }
    const SPREAD: &str = "\n  ...forge,\n";
    let mut out = Vec::new();
    for t in imports {
        let Some(at) = t.find(SPREAD) else { continue };
        let (before, after) = (&t[..at], &t[at + SPREAD.len()..]);
        let heads: Vec<&str> = match before.strip_suffix(',') {
            Some(h) => vec![h, before],
            None => vec![before],
        };
        for head in heads {
            for ws in ["", "\n", " ", "\n  ", "\n    ", "\n\t"] {
                out.push(format!("{head}{ws}{after}"));
            }
        }
    }
    out
}

fn toml_take_out(text: &str, key: &KeyPath, value: &Value, created: bool) -> Option<TakenOut> {
    let mut doc = text.parse::<DocumentMut>().ok()?;
    let found = forge_core::toml_doc::parse(text).ok().and_then(|d| at(&d, key).cloned());
    if !holds(found.as_ref(), value) {
        return Some(TakenOut::Absent);
    }
    if !toml_remove(doc.as_table_mut(), key.segments(), value) {
        return Some(TakenOut::Absent);
    }
    let out = doc.to_string();
    Some(if created && out.trim().is_empty() { TakenOut::Delete } else { TakenOut::Text(out) })
}

/// Removes the key (or the include path from its list) and the tables it leaves empty; whether it was there.
fn toml_remove(t: &mut dyn TableLike, segs: &[String], value: &Value) -> bool {
    match segs {
        [] => false,
        [last] => {
            let Some(item) = t.get_mut(last) else { return false };
            match (item.as_array_mut(), value) {
                (Some(arr), Value::String(path)) => {
                    arr.retain(|v| !v.as_str().is_some_and(|s| same_path(s, path)));
                    if arr.is_empty() {
                        t.remove(last);
                    }
                }
                _ => {
                    t.remove(last);
                }
            }
            true
        }
        [head, rest @ ..] => {
            let Some(child) = t.get_mut(head).and_then(Item::as_table_like_mut) else { return false };
            let removed = toml_remove(child, rest, value);
            let empty = child.is_empty();
            if removed && empty {
                t.remove(head);
            } else if removed && let Some(Item::Table(table)) = t.get_mut(head) {
                // A table left holding only tables is written as its tables alone, as it was before Forge's key.
                if table.iter().all(|(_, i)| i.is_table()) {
                    table.set_implicit(true);
                }
            }
            removed
        }
    }
}

fn json_take_out(text: &str, key: &KeyPath, value: &Value, created: bool) -> Option<TakenOut> {
    let mut doc = JsonDoc::parse(Some(text)).ok()?;
    let found = doc.get(key);
    if !holds(found.as_ref(), value) {
        return Some(TakenOut::Absent);
    }
    let removed = match (&found, value) {
        (Some(Value::Array(items)), Value::String(path)) => {
            let item = items.iter().find(|i| i.as_str().is_some_and(|s| same_path(s, path)))?.clone();
            doc.remove_item(key, &item).ok()?
        }
        (Some(f), _) => doc.remove_value(key, &f.clone()).ok()?,
        (None, _) => false,
    };
    if !removed {
        return Some(TakenOut::Absent);
    }
    Some(if created && doc.is_empty() { TakenOut::Delete } else { TakenOut::Text(doc.text().to_owned()) })
}

/// A module's include is its import (or require) line naming the path and the `...forge` spread the dialect
/// added; a module Forge created holding only them goes whole.
fn module_take_out(text: &str, value: &Value, created: bool) -> TakenOut {
    let Some(path) = value.as_str() else { return TakenOut::Absent };
    let names_path = |l: &str| {
        let t = l.trim();
        (t.starts_with("import ") || t.contains("require(")) && t.contains(path.trim_start_matches("./"))
    };
    if !text.lines().any(names_path) {
        return TakenOut::Absent;
    }
    if created && text == DialectKind::EslintFlat.dialect().create(&module_at(), path) {
        return TakenOut::Delete;
    }
    let kept: Vec<&str> = text.lines().filter(|l| !names_path(l) && l.trim() != "...forge,").collect();
    let mut out = kept.join("\n");
    if text.ends_with('\n') {
        out.push('\n');
    }
    TakenOut::Text(out)
}
