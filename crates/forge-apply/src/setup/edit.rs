//! What a file-editing setup step (`toml`, `json`, `yaml`, `ini`) adds to a file: only what it lacks (05.81).

use forge_core::json_edit::JsonDoc;
use forge_packs::model::items::SetupStep;
use forge_packs::model::setup::IniEdit;
use serde_json::{Map, Value};
use toml_edit::{DocumentMut, Item, Table};

use crate::place::KeyPath;

/// Adds to a TOML table the keys it lacks, deeply (05.81).
fn toml_add(t: &mut Table, keys: &Map<String, Value>) {
    for (k, v) in keys {
        match (t.get_mut(k), v) {
            (Some(Item::Table(child)), Value::Object(m)) => toml_add(child, m),
            (Some(_), _) => {}
            (None, Value::Object(m)) => {
                let mut child = Table::new();
                toml_add(&mut child, m);
                t.insert(k, Item::Table(child));
            }
            (None, v) => {
                if let Some(x) = forge_core::toml_doc::value_of(v) {
                    t.insert(k, Item::Value(x));
                }
            }
        }
    }
}

fn toml_edit_text(text: Option<&str>, table: &[&str], keys: &Map<String, Value>) -> Option<String> {
    let mut doc = text.unwrap_or_default().parse::<DocumentMut>().ok()?;
    toml_add(forge_core::toml_doc::table_mut(doc.as_table_mut(), table.iter().copied())?, keys);
    Some(doc.to_string())
}

fn pointer_path(pointer: &str) -> KeyPath {
    KeyPath::new(pointer.split('/').skip(1).map(|p| p.replace("~1", "/").replace("~0", "~")))
}

/// A file-editing step's edit of `before` (absent: an empty file), adding only what it lacks (05.81); `None` for a
/// step that edits no file.
pub(super) fn file_edit(step: &SetupStep, before: Option<&str>) -> Option<Result<String, String>> {
    let edited = match step {
        SetupStep::Toml(e) => {
            toml_edit_text(before, &e.table_path(), &e.keys).ok_or_else(|| "it is not TOML".to_owned())
        }
        SetupStep::Json(e) => JsonDoc::parse(before)
            .and_then(|mut doc| {
                doc.set_absent(pointer_path(&e.pointer).segments(), &e.value)?;
                Ok(doc.text().to_owned())
            })
            .map_err(|e| e.to_string()),
        SetupStep::Yaml(e) => {
            yaml_add(before, e.list.as_deref(), &e.key, &e.value.to_string()).ok_or_else(|| "it is not YAML".to_owned())
        }
        SetupStep::Ini(e) => Ok(ini_add(before, e)),
        _ => return None,
    };
    Some(edited)
}

/// A YAML file's value (`null` for a blank one), `None` when it is not YAML.
fn yaml_doc(text: &str) -> Option<Value> {
    if text.trim().is_empty() { Some(Value::Null) } else { forge_core::yaml::parse_strict(text).ok() }
}

/// The lines of the items of the top-level `list` starting at `start`, up to the next top-level key.
fn item_lines(lines: &[String], start: usize) -> Vec<usize> {
    let in_list = |l: &String| {
        let t = l.trim_start();
        t.is_empty() || l.starts_with(' ') || t.starts_with("- ") || t.starts_with('#')
    };
    let items = lines.iter().enumerate().skip(start + 1).take_while(|(_, l)| in_list(l));
    items.filter(|(_, l)| l.trim_start().starts_with("- ")).map(|(i, _)| i).collect()
}

/// Adds `key: value` at the top level when absent, or to each item of the top-level `list` lacking it (05.92).
fn yaml_add(text: Option<&str>, list: Option<&str>, key: &str, value: &str) -> Option<String> {
    let text = text.unwrap_or_default();
    let doc = yaml_doc(text)?;
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let Some(list) = list else {
        if doc.get(key).is_some() {
            return Some(text.to_owned());
        }
        lines.push(format!("{key}: {value}"));
        return Some(lines.join("\n") + "\n");
    };
    let items = doc.get(list).and_then(Value::as_array)?;
    let start = lines.iter().position(|l| l.trim_end() == format!("{list}:"))?;
    for (n, at) in item_lines(&lines, start).into_iter().enumerate().rev() {
        if items.get(n).is_some_and(|it| it.get(key).is_none()) {
            let indent = lines[at].len() - lines[at].trim_start().len() + 2;
            lines.insert(at + 1, format!("{}{key}: {value}", " ".repeat(indent)));
        }
    }
    Some(lines.join("\n") + "\n")
}

/// Adds the keys a section lacks (`""`: the keys before the first header), at its end (05 `ini`).
fn ini_add(text: Option<&str>, edit: &IniEdit) -> String {
    let section = edit.section.as_str();
    let text = text.unwrap_or_default();
    let ini = forge_core::ini::Ini::parse(text).ok();
    let missing: Vec<String> = edit
        .keys
        .iter()
        .filter(|(k, _)| ini.as_ref().and_then(|i| i.get(section, &k.to_lowercase())).is_none())
        .map(|(k, v)| format!("{k} = {v}"))
        .collect();
    if missing.is_empty() {
        return text.to_owned();
    }
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let header = |l: &str| l.trim_start().starts_with('[');
    let at = if section.is_empty() {
        lines.iter().position(|l| header(l)).unwrap_or(lines.len())
    } else {
        match lines.iter().position(|l| l.trim() == format!("[{section}]")) {
            Some(h) => lines[h + 1..].iter().position(|l| header(l)).map_or(lines.len(), |n| h + 1 + n),
            None => {
                lines.push(format!("[{section}]"));
                lines.len()
            }
        }
    };
    let mut at = at;
    while at > 0 && lines[at - 1].trim().is_empty() && at < lines.len() {
        at -= 1;
    }
    for (i, m) in missing.into_iter().enumerate() {
        lines.insert(at + i, m);
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

fn shown(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// The keys of a file-editing step that `before` lacks, with the step's values.
pub(super) fn lacking(step: &SetupStep, before: Option<&str>) -> Vec<(String, String)> {
    match step {
        SetupStep::Toml(e) => {
            let doc = before.unwrap_or_default().parse::<DocumentMut>().ok();
            let mut table = doc.as_ref().map(DocumentMut::as_table);
            for seg in e.table_path() {
                table = table.and_then(|t| t.get(seg)).and_then(Item::as_table);
            }
            e.keys
                .iter()
                .filter(|(k, _)| !table.is_some_and(|t| t.contains_key(k)))
                .map(|(k, x)| (k.clone(), shown(x)))
                .collect()
        }
        SetupStep::Ini(e) => {
            let ini = forge_core::ini::Ini::parse(before.unwrap_or_default()).ok();
            e.keys
                .iter()
                .filter(|(k, _)| ini.as_ref().and_then(|i| i.get(&e.section, &k.to_lowercase())).is_none())
                .map(|(k, x)| (k.clone(), x.clone()))
                .collect()
        }
        SetupStep::Json(e) => {
            let has = JsonDoc::parse(before).ok().and_then(|d| d.get(pointer_path(&e.pointer).segments())).is_some();
            if has {
                return Vec::new();
            }
            vec![(e.key(), shown(&e.value))]
        }
        SetupStep::Yaml(e) => {
            let key = e.key.as_str();
            let doc = yaml_doc(before.unwrap_or_default()).unwrap_or(Value::Null);
            let lacks = match &e.list {
                None => doc.get(key).is_none(),
                Some(list) => doc
                    .get(list)
                    .and_then(Value::as_array)
                    .is_some_and(|items| items.iter().any(|i| i.get(key).is_none())),
            };
            if lacks { vec![(key.to_owned(), shown(&e.value))] } else { Vec::new() }
        }
        _ => Vec::new(),
    }
}
