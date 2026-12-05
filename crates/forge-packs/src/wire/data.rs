//! The engine data (spec 03.56, 03 Formats "Engine data"): the data names the engine itself reads. Each file of one
//! of these names is validated against its type here (02.38), and the type's schema is published as
//! `schemas/data/<name>.schema.json` (02 Formats).

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use super::OneOrMany;

/// `locks.<manager>`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[allow(dead_code, reason = "read through the schema; the consumers read the merged data")]
pub(crate) struct Lock {
    files: Vec<String>,
    default: String,
    manifest: String,
    command: String,
    rank: Option<u32>,
    install: Option<String>,
    exec: Option<String>,
    kept_by: Option<String>,
}

/// `comments.<key>`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[allow(dead_code, reason = "read through the schema; the consumers read the merged data")]
pub(crate) struct Comments {
    files: Vec<String>,
    prefixes: Vec<String>,
}

/// `config-formats.<file name | *.<extension>>`: a `keys` format (04.49).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum ConfigFormat {
    Jsonc,
    Json,
    Yaml,
    Toml,
    Ini,
    KvLines,
    Text,
}

/// `hook-managers.<manager>`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[allow(dead_code, reason = "read through the schema; the consumers read the merged data")]
pub(crate) struct HookManager {
    rank: u32,
    detect: Vec<String>,
    installed: Installed,
    install: String,
    name: Option<String>,
    file: Option<String>,
    block: Block,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
#[allow(dead_code, reason = "read through the schema; the consumers read the merged data")]
enum Installed {
    Hook(Hook),
    HooksPath(HooksPath),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[allow(dead_code, reason = "read through the schema; the consumers read the merged data")]
struct Hook {
    hook: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[allow(dead_code, reason = "read through the schema; the consumers read the merged data")]
struct HooksPath {
    hooks_path: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
#[allow(dead_code, reason = "read through the schema; the consumers read the merged data")]
enum Block {
    Shell(Shell),
    Yaml(Yaml),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[allow(dead_code, reason = "read through the schema; the consumers read the merged data")]
struct Yaml {
    yaml: YamlBlock,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum Shell {
    Shell,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[allow(dead_code, reason = "read through the schema; the consumers read the merged data")]
struct YamlBlock {
    map: Option<OneOrMany<String>>,
    list: Option<String>,
    key: Option<String>,
    entry: Option<String>,
    item: Option<String>,
    unless: Option<OneOrMany<String>>,
}

/// One rule of `test-blocks.<language>` (03.63).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[allow(dead_code, reason = "read through the schema; the consumers read the merged data")]
pub(crate) struct TestBlock {
    id: TestBlockId,
    rule: Value,
    constraints: Option<Value>,
    utils: Option<Value>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
enum TestBlockId {
    #[serde(rename = "forge-test")]
    Test,
    #[serde(rename = "forge-test-scope")]
    Scope,
    #[serde(rename = "forge-test-support")]
    Support,
}

/// The engine data names, each with the schema of one of its files (a map from key to entry).
pub(crate) fn engine_data() -> [(&'static str, Value); 5] {
    fn of<T: JsonSchema>() -> Value {
        schemars::schema_for!(BTreeMap<String, T>).to_value()
    }
    [
        ("locks", of::<Lock>()),
        ("comments", of::<Comments>()),
        ("config-formats", of::<ConfigFormat>()),
        ("hook-managers", of::<HookManager>()),
        ("test-blocks", of::<Vec<TestBlock>>()),
    ]
}
