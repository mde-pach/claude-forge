//! What a file-editing setup step (`toml`, `json`, `yaml`, `ini`) adds to a file: only what it lacks (05.81).

use forge_core::json_edit::JsonDoc;
use forge_core::keypath::{Segments, text as shown};
use forge_core::{ini, toml_doc, yaml, yaml_edit};
use forge_packs::model::items::SetupStep;
use forge_packs::model::setup::{IniEdit, JsonEdit, TomlEdit, YamlEdit};
use serde_json::Value;
use toml_edit::DocumentMut;

/// A file with a step's edit made.
pub(super) struct Edited {
    /// Its text.
    pub text: String,
    /// Each key added, by its path under the step's table, section or list, and its value as text.
    pub added: Vec<(String, String)>,
}

/// A file-editing step's edit of `before` (absent: an empty file); `None` when the file has everything the step adds,
/// or the step edits no file.
pub(super) fn file_edit(step: &SetupStep, before: Option<&str>) -> Result<Option<Edited>, String> {
    let edited = match step {
        SetupStep::Toml(e) => toml(before.unwrap_or_default(), e)?,
        SetupStep::Json(e) => json(before, e)?,
        SetupStep::Yaml(e) => yaml(before.unwrap_or_default(), e)?,
        SetupStep::Ini(e) => ini(before.unwrap_or_default(), e)?,
        _ => return Ok(None),
    };
    Ok(Some(edited).filter(|e| !e.added.is_empty()))
}

fn toml(before: &str, e: &TomlEdit) -> Result<Edited, String> {
    let mut doc = before.parse::<DocumentMut>().map_err(|e| format!("it is not TOML: {}", e.message()))?;
    let table =
        toml_doc::table_mut(doc.as_table_mut(), &e.table).ok_or_else(|| format!("{} is not a table", e.table))?;
    let added = toml_doc::add_missing(table, &e.keys);
    let added = added.into_iter().map(|(k, v)| (k.to_string(), shown(&v))).collect();
    Ok(Edited { text: toml_doc::rendered(&doc, before), added })
}

fn json(before: Option<&str>, e: &JsonEdit) -> Result<Edited, String> {
    let mut doc = JsonDoc::parse(before).map_err(|e| e.to_string())?;
    let mut added = Vec::new();
    if doc.get(&e.pointer).is_none() {
        doc.set_absent(&e.pointer, &e.value).map_err(|e| e.to_string())?;
        added.push((e.pointer.to_string(), shown(&e.value)));
    }
    Ok(Edited { text: doc.text().to_owned(), added })
}

/// `key: value` at the top level, or in each item of the top-level `list` (05.92).
fn yaml(before: &str, e: &YamlEdit) -> Result<Edited, String> {
    let not = |e: &dyn std::fmt::Display| format!("it is not YAML: {e}");
    let doc = if before.trim().is_empty() { Value::Null } else { yaml::parse_strict(before).map_err(|e| not(&e))? };
    let has = match &e.list {
        None => doc.get(&e.key).is_some(),
        Some(list) => {
            (doc.get(list).and_then(Value::as_array)).is_some_and(|items| items.iter().all(|i| i.get(&e.key).is_some()))
        }
    };
    if has {
        return Ok(Edited { text: before.to_owned(), added: Vec::new() });
    }
    let line = format!("{}: {}", e.key, e.value);
    let text = match &e.list {
        None => yaml_edit::append(before, &[], &[&line]).ok_or_else(|| format!("it has no place for {line}")),
        Some(list) => yaml_edit::add_to_items(before, list, &e.key, &line)
            .ok_or_else(|| format!("it has no list {list} to add {line} to")),
    }?;
    Ok(Edited { text, added: vec![(Segments::new([&e.key]).to_string(), shown(&e.value))] })
}

/// The keys a section lacks (`""`: the keys before the first header), at its end (05 `ini`).
fn ini(before: &str, e: &IniEdit) -> Result<Edited, String> {
    let (text, added) = ini::add_missing(before, &e.section, &e.keys).map_err(|e| format!("it is not INI: {e}"))?;
    Ok(Edited { text, added })
}
