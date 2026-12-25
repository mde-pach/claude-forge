//! Configuration files read as data (spec 03 `key`, roles' config sources, workspace declarations, manifests),
//! walked by the one key-path language (`forge_core::keypath`).

use forge_packs::model::condition::ValueKind;
use serde_json::Value;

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
