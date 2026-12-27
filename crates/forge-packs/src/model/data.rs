//! The engine data (spec 03.56, 03 Formats "Engine data"): the data names the engine itself reads, each read once
//! at load into its type. The type is also the schema each file of the name is validated against (02.38),
//! published as `schemas/data/<name>.schema.json` (02 Formats). Its entries stay in [`Catalog::data`] as JSON too,
//! for pack extensions.
//!
//! [`Catalog::data`]: crate::Catalog::data

use forge_core::keypath::Segments;
use forge_core::relpath::name_of;
use std::borrow::Cow;
use std::collections::BTreeMap;

use forge_core::template::Template;
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::fields::{OneOrMany, adding, one_or_many, part, refusal, schema_of, words};
use crate::ids::DataName;
use crate::issues::ptr;
use crate::model::ast::Search;
use crate::model::file_test::FileTest;
use crate::model::guard::Wild;
use crate::model::values::DataFormat;
use crate::wire::file_test::Held;
use forge_core::holes;

/// `hook-managers.<manager>` (10.44): a hook manager Forge adds its commit-time check to.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HookManager {
    /// The order managers are tried in.
    pub rank: u32,
    /// The files or folders at the root that say the project uses it.
    pub files: Vec<String>,
    /// The file the block goes in; left out, the one found.
    pub file: Option<String>,
    /// The block Forge adds.
    pub block: Block,
    /// A file that holds this is left alone: its manager would not read the block.
    #[serde(default, deserialize_with = "one_or_many")]
    #[schemars(with = "Option<OneOrMany<Held>>")]
    pub not: Vec<FileTest>,
}

/// The block a hook manager's file gets.
#[derive(Debug, Clone)]
pub enum Block {
    /// Lines of a shell hook (`shell`).
    Shell,
    /// An entry of a YAML file: where it goes, a key or a list written `repos+`, and what it is.
    Yaml(EntryPlace, Template<CheckHole>),
}

impl<'de> Deserialize<'de> for Block {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Block, D::Error> {
        // the schema has `shell` or one key
        let entries = match Value::deserialize(d)? {
            Value::Object(entries) => entries,
            _ => return Ok(Block::Shell),
        };
        let (at, text) = entries.iter().next().ok_or_else(|| serde::de::Error::custom("it names no key"))?;
        let place = EntryPlace::parse(at).map_err(serde::de::Error::custom)?;
        part(text, &ptr("", at)).map(|entry| Block::Yaml(place, entry)).map_err(serde::de::Error::custom)
    }
}

impl JsonSchema for Block {
    fn schema_name() -> Cow<'static, str> {
        "Block".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "What Forge adds: lines of a shell script (`shell`), or a key of a YAML file and its text; `repos+` adds to a list. `{check}` is Forge's command.",
            "oneOf": [
                {"const": "shell"},
                {"type": "object", "minProperties": 1, "maxProperties": 1, "additionalProperties": {"type": "string"}},
            ],
        })
    }
}

/// Where an entry goes: at a key of its own, or in a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryPlace {
    /// The entry's key path, or its list's.
    pub path: Segments,
    /// Whether it is an item of the list there.
    pub adds: bool,
}

impl EntryPlace {
    fn parse(written: &str) -> Result<EntryPlace, String> {
        let (path, adds) = adding(written);
        let path = Segments::parse(path)?;
        if path.is_empty() { Err("it names no key".to_owned()) } else { Ok(EntryPlace { path, adds }) }
    }
}

holes! {
    /// What the text of a hook manager's block holds.
    pub CheckHole in program {
        /// Forge's command, quoted.
        Check,
    }
}

/// The blocks of a language's test files (03.63): what each is, `$NAME` in it the name of the block.
pub type LanguageBlocks = BTreeMap<TestBlockId, Search>;

/// What a block of a test file is.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, strum::IntoStaticStr,
)]
#[serde(rename_all = "lowercase")]
#[strum(serialize_all = "lowercase")]
#[schemars(transform = words)]
pub enum TestBlockId {
    /// Code tests rely on: a fake, a fixture, a helper.
    Support,
    /// A test.
    Test,
    /// What groups tests: a class, a `describe`.
    Group,
}

/// The data name of the test blocks (03.63).
pub(crate) const TEST_BLOCKS: &str = "test-blocks";

macro_rules! engine_data {
    ($($(#[$doc:meta])* $field:ident: $name:expr => $ty:ty,)+) => {
        /// The engine data, each name's merged entries by key in its type.
        #[derive(Debug, Clone, Default)]
        pub struct EngineData {
            $($(#[$doc])* pub $field: BTreeMap<String, $ty>,)+
        }

        impl EngineData {
            /// The engine data names, each with the schema of one of its files (a map from key to entry).
            pub(crate) fn schemas() -> Vec<(&'static str, Value)> {
                vec![$(($name, schema_of::<BTreeMap<String, $ty>>()),)+]
            }

            /// Why a file of the data `name` does not read as its type, with where it does not; `None` when it
            /// does, or when `name` is not engine data.
            pub(crate) fn refusal(name: &str, file: &Value) -> Option<(String, String)> {
                $(if name == $name {
                    return refusal::<BTreeMap<String, $ty>>(file);
                })+
                None
            }

            /// The engine data of the merged data (entries that do not read were reported at load).
            pub(crate) fn read(data: &BTreeMap<DataName, BTreeMap<String, Value>>) -> EngineData {
                EngineData { $($field: entries(data, $name),)+ }
            }
        }
    };
}

engine_data! {
    /// `config-formats` (03.59): a file name, `*` standing for any text, to its format.
    config_formats: "config-formats" => DataFormat,
    /// `hook-managers` (10.44), by manager.
    hook_managers: "hook-managers" => HookManager,
    /// `test-blocks` (03.63), by language.
    test_blocks: TEST_BLOCKS => LanguageBlocks,
}

fn entries<T: for<'de> Deserialize<'de>>(
    data: &BTreeMap<DataName, BTreeMap<String, Value>>,
    name: &str,
) -> BTreeMap<String, T> {
    let Some(entries) = DataName::parse(name).ok().and_then(|n| data.get(&n)) else {
        return BTreeMap::new();
    };
    entries.iter().filter_map(|(k, v)| Some((k.clone(), T::deserialize(v).ok()?))).collect()
}

impl EngineData {
    /// Refuses the entry `glob` of files a key is read in, when the name it gives them has no format: Forge would read
    /// nothing in them.
    pub(crate) fn read_by_key(&self, glob: &str) -> Result<(), String> {
        let any = |name: &str| name.starts_with(['!', '@']) || name.contains(['{', '[', '?']) || name.ends_with('*');
        if any(glob) || any(name_of(glob)) { Ok(()) } else { self.format_of(glob).map(|_| ()) }
    }

    /// The format of the file at `path`: the `config-formats` entry of its name, else the longest that matches it
    /// (03.59).
    ///
    /// # Errors
    ///
    /// Why the file has none.
    pub fn format_of(&self, path: &str) -> Result<DataFormat, String> {
        let name = name_of(path);
        let matching = || {
            let entries = self.config_formats.iter().filter(|(pattern, _)| Wild::new(pattern).matches(name));
            entries.max_by_key(|(pattern, _)| pattern.len()).map(|(_, format)| format)
        };
        self.config_formats.get(name).or_else(matching).copied().ok_or_else(|| {
            format!("{path} has no format: a config-formats entry for its name or extension gives it (03.59)")
        })
    }
}
