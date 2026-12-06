//! Lenient readers of the project's own files: YAML as people write it (anchors, aliases, several documents),
//! JSON with comments, TOML. Pack files are read strictly by forge-packs; these read what the project wrote.

use serde_json::Value;

/// The documents of a YAML text, anchors and aliases resolved, as JSON values; `None` when it does not parse.
pub(crate) fn yaml_documents(text: &str) -> Option<Vec<Value>> {
    use saphyr::{LoadableYamlNode, YamlOwned};
    YamlOwned::load_from_str(text).ok().map(|docs| docs.into_iter().map(yaml_to_json).collect())
}

/// The first document of a YAML text (`null` for an empty one); `None` when it does not parse.
pub(crate) fn yaml(text: &str) -> Option<Value> {
    yaml_documents(text).map(|docs| docs.into_iter().next().unwrap_or(Value::Null))
}

fn yaml_to_json(y: saphyr::YamlOwned) -> Value {
    use saphyr::{ScalarOwned, YamlOwned};
    match y {
        YamlOwned::Value(s) => match s {
            ScalarOwned::Null => Value::Null,
            ScalarOwned::Boolean(b) => Value::Bool(b),
            ScalarOwned::Integer(i) => Value::from(i),
            ScalarOwned::FloatingPoint(f) => {
                serde_json::Number::from_f64(f.into_inner()).map_or(Value::Null, Value::Number)
            }
            ScalarOwned::String(s) => Value::String(s),
        },
        YamlOwned::Sequence(s) => Value::Array(s.into_iter().map(yaml_to_json).collect()),
        YamlOwned::Mapping(m) => Value::Object(
            m.into_iter()
                .map(|(k, v)| {
                    let key = match yaml_to_json(k) {
                        Value::String(s) => s,
                        other => other.to_string(),
                    };
                    (key, yaml_to_json(v))
                })
                .collect(),
        ),
        YamlOwned::Tagged(_, inner) => yaml_to_json(*inner),
        YamlOwned::Representation(s, _, _) => Value::String(s),
        _ => Value::Null,
    }
}

/// JSON with comments and trailing commas; `None` when it does not parse.
pub(crate) fn jsonc(text: &str) -> Option<Value> {
    forge_core::jsonc::parse(text).ok()
}

/// A TOML text as JSON; `None` when it does not parse.
pub(crate) fn toml(text: &str) -> Option<Value> {
    forge_core::toml_doc::parse(text).ok()
}
