//! The JSON Schemas of every file kind (02.50), generated from the wire types the loader reads.

use serde_json::Value;

use strum::VariantArray;

use crate::wire::Kind;

/// Every file kind's schema, by name (`schemas/<name>.schema.json`): `pack`, `ecosystem`, `rule`, `policy`,
/// `capability`, `role`, `tool`, `command`, `setup`, `forge` (forge.yaml), `personal`; then each engine data
/// name's, as `data/<name>` (`schemas/data/<name>.schema.json`).
pub fn schemas() -> Vec<(String, Value)> {
    let kinds = Kind::VARIANTS.iter().filter_map(|k| Some((<&str>::from(*k).to_owned(), k.schema()?)));
    kinds
        .chain(
            crate::model::data::EngineData::schemas()
                .into_iter()
                .map(|(name, schema)| (format!("data/{name}"), schema)),
        )
        .collect()
}
