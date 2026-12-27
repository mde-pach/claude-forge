//! A role's patterns read from tools' configuration (spec 03 Formats, `roles/<name>.yaml` `config`: Part, Source,
//! Value). forge-model's roles read them.

use std::collections::BTreeMap;

use forge_core::glob::{Dialect, GlobTemplate, Globs, Polarity};
use forge_core::keypath::KeyPath;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};

use crate::fields::{OneOrMany, one_or_many, some_one_or_many};
use crate::model::file_test::Nearest;
use crate::model::holes::names;
use crate::model::steps::Step;

names! {
    /// A value a part reads, or `dir`, the directory a part's `nearest` selects.
    RoleHole,
}

/// The name of the directory a part's `nearest` selects, in its patterns.
pub const NEAREST_DIR: &str = "dir";

/// A pattern of a part: a glob over the values it reads; `!glob` excludes.
#[derive(Debug, Clone, PartialEq, Eq, JsonSchema)]
#[schemars(with = "String", inline, description = "")]
pub struct RoleGlob {
    /// Whether it adds or removes.
    pub polarity: Polarity,
    /// The glob, without its `!`.
    pub glob: GlobTemplate<RoleHole>,
}

impl<'de> Deserialize<'de> for RoleGlob {
    #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<RoleGlob, D::Error> {
        let text = String::deserialize(d)?;
        let (polarity, glob) = Polarity::read(&text);
        let glob = GlobTemplate::parse(glob, Dialect::Files).map_err(serde::de::Error::custom)?;
        Ok(RoleGlob { polarity, glob })
    }
}

/// One part of a role's `config`: one place that says where its files are.
#[derive(Debug, Clone)]
pub struct Part {
    /// What gives its values.
    pub from: From,
    /// The files. When a value one names has nothing, the part does not count.
    pub patterns: Vec<RoleGlob>,
}

/// What a part reads.
#[derive(Debug, Clone)]
pub enum From {
    /// Nothing: its patterns always count.
    Nothing,
    /// Every file of a name that passes its test: `{dir}` is its directory, down to the next one.
    Nearest(Nearest),
    /// The first of these sources that is there, and the values taken from it, by name.
    First(Vec<Source>, BTreeMap<String, RoleValue>),
}

/// Files, and what of each is read.
#[derive(Debug, Clone)]
pub struct Source {
    /// The files, relative to the repository; each is read in turn.
    pub files: Globs,
    /// Whether they are read by their keys, in the format of their name (03.59), else as their text.
    pub by_key: bool,
    /// The key paths; none: the whole file.
    pub keys: Vec<KeyPath>,
    /// The steps what is there goes through; a file they leave nothing of is not found.
    pub steps: Vec<Step>,
}

/// One value, or several.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("minProperties" = 1))]
pub struct RoleValue {
    /// The key paths, each of them; absent: what the source gives.
    #[serde(default, rename = "key", deserialize_with = "one_or_many")]
    #[schemars(with = "Option<OneOrMany<String>>")]
    pub keys: Vec<KeyPath>,
    /// The steps each item goes through, in order.
    #[serde(default)]
    pub steps: Vec<Step>,
    /// It is a path, from the root of the repository or from the file it is read in.
    pub path: Option<PathBase>,
    /// What it is when nothing is found, or all that was is refused.
    #[serde(default, deserialize_with = "some_one_or_many")]
    #[schemars(with = "Option<OneOrMany<String>>")]
    pub default: Option<Vec<String>>,
    /// What an item that a step or `path` refuses does; absent: `drop`.
    #[serde(default)]
    pub invalid: Invalid,
}

/// What a path read is relative to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum PathBase {
    /// The repository root.
    Repo,
    /// The directory of the file it was read from.
    File,
}

/// What an invalid item does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Invalid {
    /// It is left out.
    #[default]
    Drop,
    /// The part does not count.
    Fail,
}
