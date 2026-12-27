//! A role's patterns read from tools' configuration (spec 03 Formats, `roles/<name>.yaml` `config`: Part, Source,
//! Value, Step): the file format and the model are one type, its expressions compiled as they are read.
//! forge-model's roles read them.

use std::collections::BTreeMap;

use forge_core::glob::{Dialect, Glob, GlobTemplate, Polarity};
use forge_core::keypath::KeyPath;
use forge_core::template::Template;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::fields::{OneOrMany, True, marker, part, some_one_or_many};
use crate::model::holes::names;
use crate::model::steps::Step;
use crate::model::value_at::{KeyTest, Nearest, ValueTest};
use crate::model::values::DataFormat;
use forge_core::holes;

holes! {
    /// What the note of an item a value cannot use names.
    pub NoteHole {
        /// The file it was read from.
        Source,
        /// The item.
        Value,
        /// The whole value read, as JSON.
        Raw,
    }
}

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

/// A glob of file names.
fn name<'de, D: Deserializer<'de>>(d: D) -> Result<Glob, D::Error> {
    Glob::new(&String::deserialize(d)?, Dialect::Names).map_err(serde::de::Error::custom)
}

/// One part of a role's `config`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Part {
    /// What it reads: a source, or the first of several that is found (`first_existing`); absent (with no `nearest`): the
    /// part always applies.
    #[serde(default, deserialize_with = "sources")]
    #[schemars(with = "Option<Sources>")]
    pub from: Vec<Source>,
    /// The values read, by name (`{name}` in `patterns`).
    #[serde(default)]
    pub values: BTreeMap<String, RoleValue>,
    /// The pattern templates.
    #[serde(default)]
    pub patterns: Vec<RoleGlob>,
    /// It applies only when one of these values was read non-empty.
    #[serde(default)]
    pub needs: Vec<String>,
    /// Each matching file read in turn as the source.
    pub each: Option<Each>,
    /// The manifests whose key selects their directory.
    pub nearest: Option<Manifests>,
}

impl Part {
    /// Gives each file read by its keys the format of its name (03.59): a source with a `key`, or one a value takes a key
    /// from; any other is read as its text. Why a file's name has none, each with where it is written.
    pub(crate) fn read_formats(&mut self, of: impl Fn(&str) -> Result<DataFormat, String>) -> Vec<(String, String)> {
        let mut refused = Vec::new();
        let mut give = |format: &mut Option<DataFormat>, file: &str, at: String| {
            *format = of(file).map_err(|why| refused.push((at, why))).ok();
        };
        let keyed = self.values.values().any(|v| v.key.is_some());
        let several = self.from.len() > 1;
        for (i, s) in self.from.iter_mut().enumerate() {
            let at = if several { format!("/from/first_existing/{i}") } else { "/from".to_owned() };
            if let Some(file) = s.file.as_ref().filter(|_| keyed || s.key.is_some()) {
                give(&mut s.format, file, at);
            }
        }
        if let Some(Manifests { nearest: n, .. }) = &mut self.nearest {
            give(&mut n.format, n.file.as_str(), "/nearest/file".to_owned());
        }
        refused
    }

    /// The names its texts write that no value it reads has, each with where it is written.
    pub(crate) fn unknown(&self) -> Vec<(String, &str)> {
        let own = |n: &str| self.values.contains_key(n) || (self.nearest.is_some() && n == NEAREST_DIR);
        let mut out = named("/patterns", self.patterns.iter().map(|p| &p.glob));
        out.extend(self.needs.iter().enumerate().map(|(i, n)| (format!("/needs/{i}"), n.as_str())));
        if let Some(each) = &self.each {
            out.extend(named("/each/files", &each.files));
        }
        out.retain(|(_, n)| !own(n));
        if let Some(each) = &self.each {
            let read = named("/each/patterns", each.patterns.iter().map(|p| &p.glob));
            out.extend(read.into_iter().filter(|(_, n)| !each.values.contains_key(*n)));
        }
        out
    }
}

/// The names the templates of a list write, each with the list's place `at` and its template's position.
fn named<'t>(at: &str, list: impl IntoIterator<Item = &'t GlobTemplate<RoleHole>>) -> Vec<(String, &'t str)> {
    let holes = list.into_iter().enumerate().flat_map(|(i, t)| t.holes().map(move |h| (i, h)));
    holes.map(|(i, h)| (format!("{at}/{i}"), h.as_str())).collect()
}

/// A part's `each`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Each {
    /// The file templates.
    pub files: Vec<GlobTemplate<RoleHole>>,
    /// The values read from each file.
    pub values: BTreeMap<String, RoleValue>,
    /// The pattern templates.
    pub patterns: Vec<RoleGlob>,
}

/// A part's `nearest`: each file of that name whose document passes gives `{dir}`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(from = "NearestFile")]
#[schemars(with = "NearestFile", rename = "Nearest")]
pub struct Manifests {
    /// The file, by its name, and the test it passes.
    pub nearest: Nearest<Glob>,
    /// Directory names whose manifests are not read.
    pub skip: Vec<String>,
}

/// A part's `nearest`: each `file` manifest whose `key` equals `equals` gives `{dir}`.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct NearestFile {
    /// The manifest's file name.
    #[serde(deserialize_with = "name")]
    #[schemars(with = "String")]
    file: Glob,
    /// Directory names whose manifests are not read.
    #[serde(default)]
    skip: Vec<String>,
    /// The key path.
    #[schemars(with = "String")]
    key: KeyPath,
    /// The value that selects.
    equals: String,
}

impl From<NearestFile> for Manifests {
    fn from(NearestFile { file, skip, key, equals }: NearestFile) -> Manifests {
        let value = ValueTest { equals: Some(Value::String(equals)), ..ValueTest::default() };
        Manifests { nearest: Nearest { file, format: None, key: Some(KeyTest { key, value }), not: None }, skip }
    }
}

/// Where a part reads: a file, or a path whose presence is what is read.
#[derive(Debug, Clone, JsonSchema)]
#[schemars(with = "SourceFile", rename = "RoleSource")]
pub struct Source {
    /// The file.
    pub file: Option<String>,
    /// A path whose presence is the source.
    pub exists: Option<String>,
    /// How the file parses, where its keys are read: the format of its name (03.59); `None`: it is read as its text.
    pub format: Option<DataFormat>,
    /// The key path; absent: the whole document.
    pub key: Option<KeyPath>,
    /// The steps its value goes through; a source they leave no item is not found.
    pub steps: Vec<Step>,
    /// A missing key reads as an empty table.
    pub even_empty: bool,
}

/// A source written as a mapping.
#[derive(Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "RoleSourcePart")]
struct SourcePart {
    /// The file, relative to the repository: read by its keys in the format of its name (03.59) where the source or a
    /// value of it has a `key`, else as its text.
    file: Option<String>,
    /// A path whose presence (a file, or a directory holding one) is the source.
    exists: Option<String>,
    /// The key path (`a|b` the first present); absent: the whole document.
    #[schemars(with = "Option<String>")]
    key: Option<KeyPath>,
    /// The steps its value goes through; a source they leave no item is not found.
    #[serde(default)]
    steps: Vec<Step>,
    /// A missing key reads as an empty table.
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    even_empty: bool,
}

#[derive(JsonSchema)]
#[schemars(untagged)]
#[expect(dead_code, reason = "the schema of a source")]
enum SourceFile {
    /// A file.
    Whole(String),
    /// A part of a file, or a path that is there.
    Part(SourcePart),
}

// a text is a file, a mapping says what of it, read with its own error
impl<'de> Deserialize<'de> for Source {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Source, D::Error> {
        let SourcePart { file, exists, key, steps, even_empty } = match Value::deserialize(d)? {
            Value::String(file) => SourcePart { file: Some(file), ..SourcePart::default() },
            written => part(&written, "").map_err(serde::de::Error::custom)?,
        };
        if file.is_some() == exists.is_some() {
            return Err(serde::de::Error::custom(
                "a source is a file or a path that exists: write one of `file` and `exists`",
            ));
        }
        Ok(Source { file, exists, format: None, key, steps, even_empty })
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "FirstSource")]
struct FirstExisting {
    /// The sources, the first found read.
    #[schemars(length(min = 2))]
    first_existing: Vec<Source>,
}

#[derive(JsonSchema)]
#[schemars(untagged)]
#[expect(dead_code, reason = "the schema of `from`")]
enum Sources {
    /// One source.
    One(Source),
    /// The first of these that is found: a file that is there, holding its `key` when it has one.
    First(FirstExisting),
}

/// A part's `from`: one source, or the first of several.
fn sources<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Source>, D::Error> {
    let written = Value::deserialize(d)?;
    let read = if written.get("first_existing").is_some() {
        part(&written, "").map(|FirstExisting { first_existing }| first_existing)
    } else {
        part(&written, "").map(|one: Source| vec![one])
    };
    read.map_err(serde::de::Error::custom)
}

/// How a value is read and changed, in the field order of the spec.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RoleValue {
    /// The key path (`*` every entry, `a|b` the first present); absent: the source's value.
    #[schemars(with = "Option<String>")]
    pub key: Option<KeyPath>,
    /// The steps each item goes through, in order.
    #[serde(default)]
    pub steps: Vec<Step>,
    /// What an item's path is relative to.
    pub path: Option<PathBase>,
    /// Empty items are dropped.
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    pub nonempty: bool,
    /// The items when none is read.
    #[serde(default, deserialize_with = "some_one_or_many")]
    #[schemars(with = "OneOrMany<String>")]
    pub default: Option<Vec<String>>,
    /// What an invalid item does.
    #[serde(default)]
    pub invalid: Invalid,
    /// The note an invalid item gives.
    pub note: Option<Template<NoteHole>>,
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
    /// It is dropped.
    #[default]
    Drop,
    /// The part does not apply.
    Fail,
}
