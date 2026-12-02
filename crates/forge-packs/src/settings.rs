//! forge.yaml's sections that packs declare (§5.1): a pack's `settings: {<section>: <shape>}`,
//! the shape a small JSON Schema (`type`, `description`, `enum`, `properties`, `items`,
//! `minLength`; an object, one with `properties`, takes no other key). forge.yaml's own keys are
//! the model's (`forge`, `packs`, `disable`, `files`, `accept`); a section is any pack's, active
//! or not, as the model's keys were: the published schema (`schemas/forge.schema.json`) holds the
//! built-in packs' sections, indexed at build time, and a local pack's section is checked when
//! forge.yaml loads, against its shape.

use std::path::Path;
use std::sync::LazyLock;

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::tree::{Disk, Tree, join};

/// A section's (or a key's) shape.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<SettingType>,
    /// The values it takes.
    #[serde(rename = "enum", default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<String>,
    /// An object's keys (it takes no other).
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub properties: IndexMap<String, Setting>,
    /// An array's items.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items: Option<Box<Setting>>,
    #[serde(rename = "minLength", default, skip_serializing_if = "Option::is_none")]
    pub min_length: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SettingType {
    Object,
    Array,
    String,
    Boolean,
    Integer,
}

impl Setting {
    /// Its JSON Schema.
    pub fn schema(&self) -> Value {
        let mut out = Map::new();
        let kind = match self.kind {
            Some(k) => Some(k),
            None if !self.properties.is_empty() => Some(SettingType::Object),
            None => None,
        };
        if let Some(k) = kind {
            out.insert("type".into(), serde_json::to_value(k).expect("a type"));
        }
        if kind == Some(SettingType::Object) {
            out.insert("additionalProperties".into(), Value::Bool(false));
            out.insert(
                "properties".into(),
                Value::Object(
                    self.properties
                        .iter()
                        .map(|(k, v)| (k.clone(), v.schema()))
                        .collect(),
                ),
            );
        }
        if let Some(i) = &self.items {
            out.insert("items".into(), i.schema());
        }
        if let Some(n) = self.min_length {
            out.insert("minLength".into(), json!(n));
        }
        if let Some(d) = &self.description {
            out.insert("description".into(), Value::String(d.clone()));
        }
        if !self.values.is_empty() {
            out.insert("enum".into(), json!(self.values));
        }
        Value::Object(out)
    }
}

include!(concat!(env!("OUT_DIR"), "/settings.rs"));

/// forge.yaml's own keys: no pack's section takes one.
pub const OWN_KEYS: &[&str] = &["forge", "packs", "disable", "files", "accept"];

/// The built-in packs' sections: (section, pack, shape).
pub fn builtin() -> &'static [(&'static str, &'static str, Setting)] {
    static ALL: LazyLock<Vec<(&'static str, &'static str, Setting)>> = LazyLock::new(|| {
        BUILTIN_SETTINGS
            .iter()
            .map(|(section, pack, json)| {
                let s: Setting = serde_json::from_str(json).expect("a built-in section's shape");
                (*section, *pack, s)
            })
            .collect()
    });
    &ALL
}

/// Whether `key` is a built-in pack's section (no parsing: the build's names).
pub fn is_builtin(key: &str) -> bool {
    BUILTIN_SETTINGS.iter().any(|(s, _, _)| *s == key)
}

/// The local packs' sections of `repo`: (section, pack, shape), read from their pack.yaml.
pub fn local(repo: &Path) -> Vec<(String, String, Setting)> {
    let tree = Disk(repo.join(crate::LOCAL_PACKS_DIR));
    let mut out = Vec::new();
    fn visit(tree: &dyn Tree, dir: &str, out: &mut Vec<(String, String, Setting)>) {
        if let Ok(Some(bytes)) = tree.read(&join(dir, "pack.yaml"))
            && let Ok(text) = std::str::from_utf8(&bytes)
            && let Ok(doc) = crate::yaml::parse_strict(text)
            && let Some(m) = doc.value.get("settings").and_then(Value::as_object)
        {
            for (section, shape) in m {
                if let Ok(s) = serde_json::from_value::<Setting>(shape.clone()) {
                    out.push((section.clone(), dir.to_string(), s));
                }
            }
        }
        for (name, is_dir) in tree.list(dir).unwrap_or_default() {
            let sub = join(dir, &name);
            if is_dir
                && !crate::loader::RESERVED.contains(&name.as_str())
                && matches!(tree.read(&join(&sub, "pack.yaml")), Ok(Some(_)))
            {
                visit(tree, &sub, out);
            }
        }
    }
    for (name, is_dir) in tree.list("").unwrap_or_default() {
        if is_dir && matches!(tree.read(&join(&name, "pack.yaml")), Ok(Some(_))) {
            visit(&tree, &name, &mut out);
        }
    }
    out
}

/// Why a pack cannot declare `section`: one of forge.yaml's own keys, or a built-in pack's
/// section (for a local pack).
pub fn refused(section: &str, local: bool) -> Option<String> {
    if OWN_KEYS.contains(&section) {
        return Some(format!(
            "settings: {section} is one of forge.yaml's own keys"
        ));
    }
    if local && let Some((_, pack, _)) = builtin().iter().find(|(s, _, _)| *s == section) {
        return Some(format!("settings: {section} is the {pack} pack's section"));
    }
    None
}

/// Takes out of forge.yaml's `value` the sections a local pack of `repo` declares, each checked
/// against its shape, so the rest is checked against the published schema. Read only when the
/// file has a key that is neither its own nor a built-in pack's section.
pub fn take_local(repo: &Path, value: &mut Value) -> Result<Vec<(String, Value)>, String> {
    let Some(obj) = value.as_object_mut() else {
        return Ok(Vec::new());
    };
    let others: Vec<String> = obj
        .keys()
        .filter(|k| !OWN_KEYS.contains(&k.as_str()) && !is_builtin(k))
        .cloned()
        .collect();
    if others.is_empty() {
        return Ok(Vec::new());
    }
    let declared = local(repo);
    let mut out = Vec::new();
    for key in others {
        let Some((_, _, shape)) = declared
            .iter()
            .find(|(s, _, _)| *s == key && refused(s, true).is_none())
        else {
            continue;
        };
        let v = obj.remove(&key).expect("a key of the file");
        let validator = jsonschema::draft202012::options()
            .should_validate_formats(false)
            .build(&shape.schema())
            .map_err(|e| format!("invalid project: /{key}: its pack's settings: {e}"))?;
        let mut msgs: Vec<String> = Vec::new();
        for e in validator.iter_errors(&v) {
            let m = format!("/{key}{} {e}", e.instance_path());
            if !msgs.contains(&m) {
                msgs.push(m);
            }
        }
        if !msgs.is_empty() {
            return Err(format!("invalid project: {}", msgs.join("; ")));
        }
        out.push((key, v));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_are_schemas() {
        let s: Setting = serde_json::from_value(json!({
            "properties": {"a": {"type": "string", "enum": ["x", "y"]},
                           "b": {"type": "array", "items": {"type": "string", "minLength": 1}}}
        }))
        .unwrap();
        assert_eq!(
            s.schema(),
            json!({"type": "object", "additionalProperties": false, "properties": {
                "a": {"type": "string", "enum": ["x", "y"]},
                "b": {"type": "array", "items": {"type": "string", "minLength": 1}}}})
        );
    }

    #[test]
    fn built_in_sections_are_the_packs() {
        let names: Vec<&str> = builtin().iter().map(|(s, _, _)| *s).collect();
        assert!(
            names.contains(&"python") && names.contains(&"docker"),
            "{names:?}"
        );
        for (s, _, _) in builtin() {
            assert!(refused(s, false).is_none(), "{s}");
        }
    }
}
