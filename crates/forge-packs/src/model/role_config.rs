//! A role's patterns read from tools' configuration (spec 03 Formats, `roles/<name>.yaml` `config`: Part, Source,
//! Value, Step): the file format and the model are one type, its expressions compiled as they are read.
//! forge-model's roles read them.

use std::collections::BTreeMap;

use forge_core::glob::{Dialect, Glob, GlobTemplate, Globs, Polarity};
use forge_core::keypath::KeyPath;
use forge_core::pattern::Replacement;
use forge_core::template::Template;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::fields::{OneOrMany, True, marker, part, refused_at, some_one_or_many};
use crate::model::condition::ValueKind;
use crate::model::holes::{holes, names};
use crate::model::values::{DataFormat, Pattern};

holes! {
    /// What the note of an item a value cannot use names.
    NoteHole {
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
        let (polarity, glob) =
            text.strip_prefix('!').map_or((Polarity::Include, text.as_str()), |rest| (Polarity::Exclude, rest));
        let glob = GlobTemplate::parse(glob, Dialect::FILES).map_err(serde::de::Error::custom)?;
        Ok(RoleGlob { polarity, glob })
    }
}

/// A list of globs of repository files.
fn globs<'de, D: Deserializer<'de>>(d: D) -> Result<Globs, D::Error> {
    Globs::new(&Vec::<String>::deserialize(d)?, Dialect::FILES).map_err(serde::de::Error::custom)
}

/// A glob of file names.
fn name<'de, D: Deserializer<'de>>(d: D) -> Result<Glob, D::Error> {
    Glob::new(&String::deserialize(d)?, Dialect::NAMES).map_err(serde::de::Error::custom)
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
    /// The patterns when it does not apply.
    #[serde(default, deserialize_with = "globs")]
    #[schemars(with = "Vec<String>")]
    pub otherwise: Globs,
    /// Each matching file read in turn as the source.
    pub each: Option<Each>,
    /// The manifests whose key selects their directory.
    pub nearest: Option<Nearest>,
}

impl Part {
    /// Gives each file read by its keys the format of its name (03.59): a source with a `key`, or one a value takes a key
    /// from; any other is read as its text. The files whose name has none, each with where it is written.
    pub(crate) fn read_formats(&mut self, of: impl Fn(&str) -> Option<DataFormat>) -> Vec<(String, String)> {
        let mut unknown = Vec::new();
        let mut give = |format: &mut Option<DataFormat>, file: &str, at: String| {
            *format = of(file);
            if format.is_none() {
                unknown.push((at, file.to_owned()));
            }
        };
        let keyed = self.values.values().any(|v| v.from.is_none() && v.key.is_some());
        let several = self.from.len() > 1;
        for (i, s) in self.from.iter_mut().enumerate() {
            let at = if several { format!("/from/first_existing/{i}") } else { "/from".to_owned() };
            if let Some(file) = s.file.as_ref().filter(|_| keyed || s.key.is_some()) {
                give(&mut s.format, file, at);
            }
        }
        for (name, v) in &mut self.values {
            let keyed = v.key.is_some();
            let Some(s) = &mut v.from else { continue };
            if let Some(file) = s.file.as_ref().filter(|_| keyed || s.key.is_some()) {
                give(&mut s.format, file, format!("/values/{name}/from"));
            }
        }
        if let Some(n) = &mut self.nearest {
            give(&mut n.format, n.file.as_str(), "/nearest/file".to_owned());
        }
        unknown
    }

    /// The names its texts write that no value it reads has, each with where it is written.
    pub(crate) fn unknown(&self) -> Vec<(String, &str)> {
        let own = |n: &str| self.values.contains_key(n) || (self.nearest.is_some() && n == NEAREST_DIR);
        let mut out = named("/patterns", self.patterns.iter().map(|p| &p.glob));
        out.extend(indexed("/needs", &self.needs));
        if let Some(each) = &self.each {
            out.extend(named("/each/files", &each.files));
        }
        out.retain(|(_, n)| !own(n));
        if let Some(each) = &self.each {
            let read = named("/each/patterns", each.patterns.iter().map(|p| &p.glob)).into_iter();
            let read = read.chain(indexed("/each/needs", &each.needs));
            out.extend(read.filter(|(_, n)| !each.values.contains_key(*n)));
        }
        out
    }
}

/// The names the templates of a list write, each with the list's place `at` and its template's position.
fn named<'t>(at: &str, list: impl IntoIterator<Item = &'t GlobTemplate<RoleHole>>) -> Vec<(String, &'t str)> {
    let holes = list.into_iter().enumerate().flat_map(|(i, t)| t.holes().map(move |h| (i, h)));
    holes.map(|(i, h)| (format!("{at}/{i}"), h.as_str())).collect()
}

/// The names of a list, each with the list's place `at` and its position.
fn indexed<'t>(at: &str, list: &'t [String]) -> impl Iterator<Item = (String, &'t str)> {
    list.iter().enumerate().map(move |(i, n)| (format!("{at}/{i}"), n.as_str()))
}

/// A part's `each`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Each {
    /// The file templates.
    pub files: Vec<GlobTemplate<RoleHole>>,
    /// The expression a file's path matches.
    pub matches: Option<Pattern>,
    /// The values read from each file.
    pub values: BTreeMap<String, RoleValue>,
    /// It gives patterns only when one of these values was read non-empty.
    #[serde(default)]
    pub needs: Vec<String>,
    /// The pattern templates.
    pub patterns: Vec<RoleGlob>,
}

/// A part's `nearest`: each `file` manifest whose `key` equals `equals` gives `{dir}`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Nearest {
    /// The manifest's file name.
    #[serde(deserialize_with = "name")]
    #[schemars(with = "String")]
    pub file: Glob,
    /// Directory names whose manifests are not read.
    #[serde(default)]
    pub skip: Vec<String>,
    /// How it parses: the format of its name (03.59).
    #[serde(skip)]
    pub format: Option<DataFormat>,
    /// The key path.
    #[schemars(with = "String")]
    pub key: KeyPath,
    /// The value that selects.
    pub equals: String,
}

/// Where a part or a value reads: a file, or a path whose presence is what is read.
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
    /// The kind the value must be.
    pub is: Option<ValueKind>,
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
    /// The kind the value must be.
    is: Option<ValueKind>,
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
        let SourcePart { file, exists, key, steps, even_empty, is } = match Value::deserialize(d)? {
            Value::String(file) => SourcePart { file: Some(file), ..SourcePart::default() },
            written => part(&written, "").map_err(serde::de::Error::custom)?,
        };
        if file.is_some() == exists.is_some() {
            return Err(serde::de::Error::custom(
                "a source is a file or a path that exists: write one of `file` and `exists`",
            ));
        }
        Ok(Source { file, exists, format: None, key, steps, even_empty, is })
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
    /// Its own source.
    pub from: Option<Source>,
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

/// One step an item goes through.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum Step {
    /// Each match's first group (else the whole match) is an item; an item with no match is dropped.
    Capture(Pattern),
    /// Every match is replaced (`[pattern, text]`, where `$1` names a group).
    #[serde(deserialize_with = "replacement")]
    #[schemars(with = "(Pattern, String)")]
    Replace(Replacement),
    /// An item that does not match is invalid.
    Keep(Pattern),
}

fn replacement<'de, D: Deserializer<'de>>(d: D) -> Result<Replacement, D::Error> {
    let (pattern, with) = <(Pattern, String)>::deserialize(d)?;
    Replacement::new(pattern, with).map_err(|e| serde::de::Error::custom(refused_at("/1", e)))
}

impl Step {
    /// `item` through `steps`, in order: the items it gives, `None` for each that became invalid.
    pub fn run(steps: &[Step], item: String) -> Vec<Option<String>> {
        let mut items = vec![Some(item)];
        for step in steps {
            items = items.into_iter().flat_map(|x| x.map_or_else(|| vec![None], |x| step.apply(x))).collect();
        }
        items
    }

    fn apply(&self, item: String) -> Vec<Option<String>> {
        match self {
            Step::Capture(re) => re.firsts_or_wholes(&item).map(|m| Some(m.to_owned())).collect(),
            Step::Replace(replacement) => vec![Some(replacement.all(&item))],
            Step::Keep(re) => vec![re.is_match(&item).then_some(item)],
        }
    }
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
