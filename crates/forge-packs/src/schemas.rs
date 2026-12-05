//! The JSON Schemas of every file kind (02.50), generated from the wire types the loader reads.

use serde_json::Value;

use crate::wire::Kind;

/// Every file kind's schema, by name (`schemas/<name>.schema.json`): `pack`, `ecosystem`, `rule`, `policy`,
/// `capability`, `role`, `tool`, `command`, `setup`, `forge` (forge.yaml), `personal`.
pub fn schemas() -> Vec<(String, Value)> {
    Kind::ALL.iter().map(|k| (k.name().to_owned(), k.schema())).collect()
}
