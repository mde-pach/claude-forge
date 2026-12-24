//! Where the project configures a tool and how Forge's settings reach it (spec 06 `config`, 06.56–06.69). The
//! same type is the file's schema and the model: key paths parsed once, defaults applied.

use std::collections::BTreeMap;

use forge_core::glob::{Dialect, Glob};
use forge_core::keypath::Segments;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::fields::{True, marker};
use crate::model::values::DataFormat;

/// How Forge reads and edits one config format (spec 06 "Dialect").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(transform = crate::wire::words)]
#[schemars(rename = "Dialect")]
pub enum DialectKind {
    /// TOML.
    Toml,
    /// JSON with comments.
    Json,
    /// YAML.
    Yaml,
    /// An ESLint flat config module (`eslint.config.js`): Forge's layer is imported and spread.
    EslintFlat,
}

impl DialectKind {
    /// The dialect of a file of `format`, if Forge edits one there.
    fn of_format(format: DataFormat) -> Option<DialectKind> {
        match format {
            DataFormat::Toml => Some(DialectKind::Toml),
            DataFormat::Json | DataFormat::Jsonc => Some(DialectKind::Json),
            DataFormat::Yaml => Some(DialectKind::Yaml),
            DataFormat::Ini | DataFormat::KvLines | DataFormat::Text => None,
        }
    }

    /// The dialect of a config file known by its name alone: a recorded include, which is taken out with no pack read
    /// (10.61). A JavaScript or TypeScript module is an ESLint flat config. The loader refuses a tool whose config's
    /// name says another dialect than the tool's (06.149), so the two never differ.
    pub fn of_config(name: &str) -> Option<DialectKind> {
        match name.rsplit_once('.')?.1 {
            "toml" => Some(DialectKind::Toml),
            "json" | "jsonc" => Some(DialectKind::Json),
            "yaml" | "yml" => Some(DialectKind::Yaml),
            "js" | "mjs" | "cjs" | "ts" | "mts" | "cts" => Some(DialectKind::EslintFlat),
            _ => None,
        }
    }
}

/// What part of a file a location is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Within {
    /// The whole file (the tool's own).
    File,
    /// A table of a shared file, by its key path (`tool.ruff` is `[tool, ruff]`).
    Table(Segments),
    /// An INI section of a shared file.
    Section(String),
}

impl Within {
    /// The key path of its settings in the file, a section's its one name; `None` for the whole file.
    pub fn settings(&self) -> Option<Segments> {
        match self {
            Within::File => None,
            Within::Table(t) => Some(t.clone()),
            Within::Section(s) => Some(Segments::new([s])),
        }
    }

    /// The key path of a table location; empty for the whole file or an INI section.
    pub fn table(&self) -> Segments {
        match self {
            Within::Table(t) => t.clone(),
            Within::File | Within::Section(_) => Segments::default(),
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "Location")]
struct LocationFile {
    file: String,
    #[schemars(with = "Option<String>")]
    table: Option<Segments>,
    section: Option<String>,
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    always: bool,
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    ends_search: bool,
}

/// A place where the project configures the tool.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(try_from = "LocationFile")]
#[schemars(with = "LocationFile")]
pub struct Location {
    /// The file name.
    pub file: String,
    /// The file in any directory of the unit, as a glob compiled at load (`**/<file>`).
    pub anywhere: Glob,
    /// Its format, by its name (the `config-formats` data, 03.59); `None` for a module or a file no entry names.
    pub format: Option<DataFormat>,
    /// The part of it.
    pub within: Within,
    /// Whether it counts whenever the file exists, its table or section missing (`always`).
    pub always: bool,
    /// Whether the file without its table or section ends the search, with no location found (`ends_search`).
    pub ends_search: bool,
}

impl TryFrom<LocationFile> for Location {
    type Error = forge_core::glob::GlobError;

    fn try_from(l: LocationFile) -> Result<Location, Self::Error> {
        let within = match (l.table, l.section) {
            (Some(t), _) => Within::Table(t),
            (None, Some(s)) => Within::Section(s),
            (None, None) => Within::File,
        };
        let anywhere = Glob::new(&format!("**/{}", l.file), Dialect::FILES)?;
        // the loader says its format, once the packs' data is read
        Ok(Location { file: l.file, anywhere, format: None, within, always: l.always, ends_search: l.ends_search })
    }
}

/// The project's config includes Forge's layer with the tool's own mechanism.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Include {
    /// Forge's layer's file name under `.forge/tools/`.
    pub file: String,
    /// The key that includes (`extend`, `extends`); `None` for a module import (`eslint-flat`).
    pub key: Option<String>,
    /// Whether the key holds a list of paths (else one path).
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    pub list: bool,
    /// Whether the path is written `./.forge/tools/x` at the root.
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    pub dot: bool,
}

/// Forge writes owned keys into the project's config (the tool includes nothing).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OwnedKeys {
    /// The key path of the table holding the codes, relative to the tool's table.
    #[schemars(with = "String")]
    pub table: Segments,
    /// The level each code gets.
    pub level: Value,
}

/// How Forge's settings reach the tool (spec 06 "Layering").
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Layering {
    /// `include`.
    Include(Include),
    /// `owned_keys`.
    OwnedKeys(OwnedKeys),
}

/// How a person's personal layer reaches the tool (06.45, 06.69).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Personal {
    /// The option naming a config file, appended with the layer's path.
    pub arg: Option<String>,
    /// The variable set to the root personal layer's path in the agent's session.
    pub env: Option<String>,
}

/// The `config` section.
#[derive(Debug, Clone, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The locations, in the tool's search order.
    #[serde(default)]
    pub locations: Vec<Location>,
    /// The format.
    pub(crate) dialect: Option<DialectKind>,
    /// How Forge's settings reach the tool.
    pub layering: Option<Layering>,
    /// The text Forge's layer starts with.
    pub base: Option<String>,
    /// The file created where the tool is called and not configured.
    pub create: Option<String>,
    /// Project keys that replace what Forge's layer sets, with their additive key (06.65).
    #[serde(default)]
    #[schemars(with = "BTreeMap<String, String>")]
    pub replaces: BTreeMap<Segments, Segments>,
    /// The personal layer.
    #[serde(default)]
    pub personal: Personal,
}

impl Config {
    /// The dialect of the tool's files: the declared one, else that of its first location's format.
    pub fn dialect_kind(&self) -> Option<DialectKind> {
        self.dialect.or_else(|| DialectKind::of_format(self.locations.first()?.format?))
    }
}
