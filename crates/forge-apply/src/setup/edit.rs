//! What `set` adds to a config file: only what it lacks (05.81); and the keys a rule test's manifest declares a package
//! with (04.83).

use forge_core::json_edit::JsonDoc;
use forge_core::keypath::{Segments, text as shown};
use forge_core::template::Template;
use forge_core::{ini, properties, toml_doc, yaml_edit};
use forge_packs::model::ecosystem::{Added, AddedKeys, PackageHole, TestDeclaration, TestManifest};
use forge_packs::model::setup::{SetValues, ValuePath};
use forge_packs::model::values::DataFormat;
use serde_json::{Map, Value};
use toml_edit::DocumentMut;

/// A file with a step's values set.
pub(super) struct Edited {
    /// Its text.
    pub text: String,
    /// Each path set, as the setup writes it, and its value as text.
    pub added: Vec<(String, String)>,
}

/// `before` (absent: an empty file) with the values of `set` it lacks; `None` when it has something at each path.
pub(super) fn with_values(set: &SetValues, before: Option<&str>) -> Result<Option<Edited>, String> {
    let mut text = before.map(str::to_owned);
    let mut added = Vec::new();
    for (at, value) in &set.values {
        if let Some(with) = with_value(set.format, text.as_deref(), at, value)? {
            text = Some(with);
            added.push((at.to_string(), shown(value)));
        }
    }
    Ok(text.filter(|_| !added.is_empty()).map(|text| Edited { text, added }))
}

/// `before` with `value` at the path `at`; `None` when something is there.
fn with_value(
    format: DataFormat,
    before: Option<&str>,
    at: &ValuePath,
    value: &Value,
) -> Result<Option<String>, String> {
    let text = before.unwrap_or_default();
    let key = match at {
        ValuePath::Key(key) => key,
        // read only for a YAML file (05.92)
        ValuePath::Each { list, key } => return yaml_items(text, (list.as_str(), key.as_str()), value),
    };
    with_key(format, before, key, value)
}

/// `text`, a rule test's manifest `to`, declaring the package `name` at `version`.
pub fn with_package(to: &TestManifest, text: &str, package: (&str, &str)) -> Result<String, String> {
    match &to.add {
        TestDeclaration::Line(line) => {
            let end = if text.is_empty() || text.ends_with('\n') { "" } else { "\n" };
            Ok(format!("{text}{end}{}\n", filled(line, package)))
        }
        TestDeclaration::Keys(keys) => with_keys(to.format, text.to_owned(), (&Segments::default(), keys), package),
    }
}

/// `text` with `keys`, each under the key `at`.
fn with_keys(
    format: DataFormat,
    mut text: String,
    (at, keys): (&Segments, &AddedKeys),
    package: (&str, &str),
) -> Result<String, String> {
    let value = |v: &Template<PackageHole>| Value::String(filled(v, package));
    for (key, added) in &keys.0 {
        let key = at.child(&filled(key, package));
        text = match added {
            Added::Keys(keys) => with_keys(format, text, (&key, keys), package)?,
            Added::Value(v) => with_key(format, Some(&text), &key, &value(v))?.unwrap_or(text),
            Added::Item([item]) => with_item(format, &text, &key, &value(item))?,
        };
    }
    Ok(text)
}

fn filled(text: &Template<PackageHole>, (name, version): (&str, &str)) -> String {
    text.fill(|hole| match hole {
        PackageHole::Name => name.into(),
        PackageHole::Version => version.into(),
    })
}

/// `before` with `item` at the end of the list at `key`, made where there is none.
fn with_item(format: DataFormat, before: &str, key: &Segments, item: &Value) -> Result<String, String> {
    match format {
        DataFormat::Toml => {
            let mut doc = before.parse::<DocumentMut>().map_err(|e| format!("it is not TOML: {}", e.message()))?;
            let (last, table) = key.split_last().ok_or("the path names no key")?;
            let at =
                toml_doc::table_mut(doc.as_table_mut(), &table).ok_or_else(|| format!("{table} is not a table"))?;
            let list = at.entry(last).or_insert(toml_edit::value(toml_edit::Array::new())).as_array_mut();
            list.ok_or_else(|| format!("{key} is not a list"))?.extend(toml_doc::value_of(item));
            Ok(toml_doc::rendered(&doc, before))
        }
        DataFormat::Json | DataFormat::Jsonc => {
            let mut doc = JsonDoc::parse(Some(before)).map_err(|e| e.to_string())?;
            doc.append(key, item).map_err(|e| e.to_string())?;
            Ok(doc.text().to_owned())
        }
        _ => Err("only a TOML or a JSON file is given items of a list".to_owned()),
    }
}

/// `before` with `value` at `key`; `None` when something is there.
fn with_key(format: DataFormat, before: Option<&str>, key: &Segments, value: &Value) -> Result<Option<String>, String> {
    let text = before.unwrap_or_default();
    let (last, table) = key.split_last().ok_or("the path names no key")?;
    match format {
        DataFormat::Toml => toml(text, (&table, last), value),
        DataFormat::Json | DataFormat::Jsonc => json(before, key, value),
        DataFormat::Yaml | DataFormat::DottedYaml => {
            // an empty file's document is null
            let there = format.parse(text).map_err(|e| format!("it is not YAML: {e}"))?;
            if key.get(&there).is_some() { Ok(None) } else { yaml(text, key, (&table, last), value) }
        }
        DataFormat::Properties => Ok(properties::add(text, key, &shown(value))),
        DataFormat::Ini => ini(text, table.segments().first().map_or("", String::as_str), last, value),
        DataFormat::KvLines => ini(text, "", last, value),
        DataFormat::Text => Err("a text file has no keys".to_owned()),
        DataFormat::Xml => Err("an XML file is read, never written".to_owned()),
    }
}

fn toml(before: &str, (table, last): (&Segments, &str), value: &Value) -> Result<Option<String>, String> {
    let mut doc = before.parse::<DocumentMut>().map_err(|e| format!("it is not TOML: {}", e.message()))?;
    let at = toml_doc::table_mut(doc.as_table_mut(), table).ok_or_else(|| format!("{table} is not a table"))?;
    if at.contains_key(last) {
        return Ok(None);
    }
    toml_doc::add_missing(at, &Map::from_iter([(last.to_owned(), value.clone())]));
    Ok(Some(toml_doc::rendered(&doc, before)))
}

fn json(before: Option<&str>, key: &Segments, value: &Value) -> Result<Option<String>, String> {
    let mut doc = JsonDoc::parse(before).map_err(|e| e.to_string())?;
    if doc.get(key).is_some() {
        return Ok(None);
    }
    doc.set_absent(key, value).map_err(|e| e.to_string())?;
    Ok(Some(doc.text().to_owned()))
}

fn yaml(
    before: &str,
    key: &Segments,
    (table, last): (&Segments, &str),
    value: &Value,
) -> Result<Option<String>, String> {
    let line = format!("{last}: {value}");
    let with = yaml_edit::append(before, table.segments(), &[&line]);
    with.map(Some).ok_or_else(|| format!("it has no place for {key}: {value}"))
}

/// `key: value` in each item of the top-level `list` that lacks the key (05.92).
fn yaml_items(before: &str, (list, key): (&str, &str), value: &Value) -> Result<Option<String>, String> {
    let doc = DataFormat::Yaml.parse(before).map_err(|e| format!("it is not YAML: {e}"))?;
    let items = doc.get(list).and_then(Value::as_array);
    if items.is_some_and(|items| items.iter().all(|i| i.get(key).is_some())) {
        return Ok(None);
    }
    let line = format!("{key}: {value}");
    let with = yaml_edit::add_to_items(before, list, key, &line);
    with.map(Some).ok_or_else(|| format!("it has no list {list} to add {line} to"))
}

/// `key` in a section of an INI file, or among its `key=value` lines (`""`), at the end.
fn ini(before: &str, section: &str, key: &str, value: &Value) -> Result<Option<String>, String> {
    let keys = [(key.to_owned(), shown(value))];
    let keys = keys.iter().map(|(k, v)| (k, v));
    let (text, added) = ini::add_missing(before, section, keys).map_err(|e| format!("it is not INI: {e}"))?;
    Ok((!added.is_empty()).then_some(text))
}
