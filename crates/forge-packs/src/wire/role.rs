//! `roles/<name>.yaml` (spec 03 Formats).

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use super::OneOrMany;
use super::file_test::Nearest;
use crate::fields::part;
use crate::model::role_config::{RoleGlob, RoleValue};
use crate::model::steps::Step;
use crate::model::support::RoleMarker;

/// A named set of files: `@<name of the file>` anywhere a glob is written.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RoleFile {
    /// What the files are.
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) description: String,
    /// Where they are when no part of `config` counts (`!glob` excludes).
    #[schemars(length(min = 1))]
    pub(crate) files: Option<Vec<String>>,
    /// Where a tool's configuration says they are: each part that counts, in order.
    #[schemars(length(min = 1))]
    pub(crate) config: Option<Vec<Part>>,
    /// The wider roles these files are in too.
    pub(crate) part_of: Option<Vec<String>>,
    /// What Forge itself must know of them (03.51).
    #[serde(default)]
    pub(crate) marks: BTreeSet<RoleMarker>,
}

/// One place that says where the files are.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "RolePart")]
pub(crate) struct Part {
    /// What is read; without it, the patterns always count.
    pub(crate) from: Option<From>,
    /// Every file of this name that passes the test: `{dir}` is its directory, down to the next one.
    pub(crate) nearest: Option<Nearest>,
    /// What is taken from it, by name.
    #[serde(default)]
    pub(crate) values: BTreeMap<String, RoleValue>,
    /// The files, where `{name}` is a value, one pattern for each it has. When a value they name has nothing, and no
    /// `default`, the part does not count.
    #[schemars(length(min = 1))]
    pub(crate) patterns: Vec<RoleGlob>,
}

/// What a part reads: a source, or the first of several that is there.
#[derive(Debug, Clone, JsonSchema)]
#[schemars(untagged)]
pub(crate) enum From {
    One(Source),
    First(First),
}

/// The first of these that is there.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "FirstSource")]
pub(crate) struct First {
    /// The sources, in order.
    #[schemars(length(min = 2))]
    pub(crate) first: Vec<Source>,
}

/// A file, whole; or a file, or each of several, and what of it is read.
#[derive(Debug, Clone, JsonSchema)]
#[schemars(untagged, rename = "RoleSource")]
pub(crate) enum Source {
    Whole(String),
    Part(SourcePart),
}

/// A file, or each of several, and what of it is read.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "RoleSourcePart")]
pub(crate) struct SourcePart {
    /// The files, relative to the repository: read by their keys in the format of their name (03.59) where the source or
    /// a value of it has a `key`, else as their text.
    pub(crate) files: OneOrMany<String>,
    /// The key path, or several, each of them; absent: the whole file.
    pub(crate) key: Option<OneOrMany<String>>,
    /// The steps what is there goes through; a file they leave nothing of is not there.
    #[serde(default)]
    pub(crate) steps: Vec<Step>,
}

// each form is told by how it is written, and read with its own error
impl<'de> Deserialize<'de> for From {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<From, D::Error> {
        let written = Value::deserialize(d)?;
        let read = if written.get("first").is_some() {
            part(&written, "").map(From::First)
        } else {
            part(&written, "").map(From::One)
        };
        read.map_err(serde::de::Error::custom)
    }
}

impl<'de> Deserialize<'de> for Source {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Source, D::Error> {
        match Value::deserialize(d)? {
            Value::String(file) => Ok(Source::Whole(file)),
            written => part(&written, "").map(Source::Part).map_err(serde::de::Error::custom),
        }
    }
}
