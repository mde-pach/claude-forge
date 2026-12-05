//! Configuration files read as data (spec 03 `key`, roles' config sources, workspace declarations, manifests): one
//! parser per format, all into JSON values, and the one key-path walk.

use forge_core::ini::{Ini, KeyCase};
use forge_packs::model::condition::ValueKind;
use forge_packs::model::values::DataFormat;
use serde_json::{Map, Value};

/// Parses `text` as `format`; the error says why it is not that format.
pub(crate) fn parse(format: DataFormat, text: &str) -> Result<Value, String> {
    match format {
        DataFormat::Toml => forge_core::toml_doc::parse(text).map_err(|e| e.to_string()),
        DataFormat::Json => serde_json::from_str(text).map_err(|e| e.to_string()),
        DataFormat::Jsonc => forge_core::jsonc::parse(text).map_err(|e| e.to_string()),
        DataFormat::Yaml => forge_core::yaml::parse_strict(text)
            .map(|p| p.value)
            .map_err(|e| e.to_string()),
        DataFormat::Ini => Ini::parse(text, KeyCase::Lower)
            .map(|i| i.to_json())
            .map_err(|e| e.to_string()),
        DataFormat::KvLines => Ok(kv_lines(text)),
        DataFormat::Text => Ok(Value::String(text.to_owned())),
    }
}

/// `key=value` lines (blank lines and `#` comments skipped) as an object.
fn kv_lines(text: &str) -> Value {
    let mut out = Map::new();
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = t.split_once('=') {
            out.insert(k.trim().to_owned(), Value::String(v.trim().to_owned()));
        }
    }
    Value::Object(out)
}

/// The value at a dotted key: `*` is every entry (the result is then the list of what it reached), `a|b` the first
/// of them present. The empty key is the document.
pub(crate) fn navigate(doc: &Value, key: &str) -> Option<Value> {
    if key.is_empty() {
        return Some(doc.clone());
    }
    let mut at: Vec<&Value> = vec![doc];
    let mut many = false;
    for seg in key.split('.') {
        let mut next = Vec::new();
        for v in &at {
            if seg == "*" {
                match v {
                    Value::Object(m) => next.extend(m.values()),
                    Value::Array(a) => next.extend(a.iter()),
                    _ => {}
                }
            } else if let Some(x) = seg.split('|').find_map(|k| v.get(k)) {
                next.push(x);
            }
        }
        many |= seg == "*";
        at = next;
    }
    if many {
        Some(Value::Array(at.into_iter().cloned().collect()))
    } else {
        at.into_iter().next().cloned()
    }
}

/// Whether a value is of a kind (`is`).
pub(crate) fn is_kind(v: &Value, kind: ValueKind) -> bool {
    match kind {
        ValueKind::String => v.is_string(),
        ValueKind::List => v.is_array(),
        ValueKind::Table => v.is_object(),
        ValueKind::Bool => v.is_boolean(),
        ValueKind::Number => v.is_number(),
        ValueKind::Null => v.is_null(),
    }
}

/// Whether a value is not empty (`nonempty`): a non-empty string, list or table, or any other scalar.
pub(crate) fn is_nonempty(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(m) => !m.is_empty(),
        Value::Bool(_) | Value::Number(_) => true,
    }
}
