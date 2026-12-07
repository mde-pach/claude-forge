//! Configuration files read as data (spec 03 `key`, roles' config sources, workspace declarations, manifests),
//! walked by the one key-path language (`forge_core::keypath`).

use forge_core::keypath::KeyPath;
use forge_packs::model::condition::ValueKind;
use serde_json::Value;

/// The value at a key path: a wildcard path gives the list of what it reached. A key that is not a key path reaches
/// nothing.
pub(crate) fn navigate(doc: &Value, key: &str) -> Option<Value> {
    KeyPath::parse(key).ok()?.value(doc)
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
