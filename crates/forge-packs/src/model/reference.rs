//! A package's value that only names an entry elsewhere (`refers`, 03.77): what says so, and where the entry is.

use std::borrow::Cow;

use forge_core::glob::Glob;
use forge_core::keypath::{KeyPath, Segments, alternatives_of, names_of, scalar};
use forge_core::pattern::{PatternError, escape};
use forge_core::template::{Braces, Hole, Template};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::fields::{OneOrMany, one_or_many};
use crate::model::reading::{Fields, Item, read_lines, unix};
use crate::model::values::{DataFormat, Pattern};

/// The placeholder that is the key the package was under.
pub(super) const HOLE_KEY: &str = "key";

/// A placeholder of where a referred entry is: `key`, or what a named group gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryHole(String);

impl Hole for EntryHole {
    fn parse(name: &str) -> Result<EntryHole, String> {
        Ok(EntryHole(name.to_owned()))
    }

    // a regular expression's `{6}`
    fn is_text(_before: &str, name: &str) -> bool {
        name.starts_with(|c: char| c.is_ascii_digit())
    }
}

/// A value that names an entry elsewhere (`workspace = true`, `catalog:`, `version.ref`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Reference {
    /// What says so. A key: what holds it is replaced by the entry. A group of the package's `lines`: what the entry
    /// says is added to the package. Left out, the value itself says so and is replaced.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub by: Option<KeyPath>,
    /// What the text there is, its groups naming parts for `key` or `lines`; left out, any.
    #[serde(default)]
    pub matches: Option<Pattern>,
    /// The files of the project's root that have the entry; left out, the same file.
    #[serde(default, deserialize_with = "one_or_many", skip_serializing_if = "Vec::is_empty")]
    #[schemars(with = "Option<OneOrMany<String>>")]
    pub files: Vec<Glob>,
    /// How they parse: the format of their names (03.59).
    #[serde(skip)]
    pub format: Option<DataFormat>,
    /// Where the entry is: `{key}` is the key the package was under, `{name}` a group of `matches` or of the
    /// package's line.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub key: Option<EntryPath>,
    /// In place of `key`, where the file is a text without keys: the entry, read as the `lines` of packages are, its
    /// groups being the fields.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub lines: Option<EntryLines>,
}

/// The key of an entry, or the first of several that is there, whose names may hold placeholders.
#[derive(Debug, Clone, PartialEq)]
pub struct EntryPath {
    written: String,
    alternatives: Vec<Vec<Template<EntryHole>>>,
}

impl<'de> Deserialize<'de> for EntryPath {
    #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<EntryPath, D::Error> {
        let written = String::deserialize(d)?;
        let of = |path: &str| -> Result<Vec<Template<EntryHole>>, String> {
            names_of(path)?.iter().map(|n| Template::parse(n).map_err(|e| e.to_string())).collect()
        };
        let alternatives = alternatives_of(&written).into_iter().map(of).collect::<Result<_, _>>();
        Ok(EntryPath { alternatives: alternatives.map_err(serde::de::Error::custom)?, written })
    }
}

impl Serialize for EntryPath {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.written)
    }
}

/// The lines that are an entry: a regular expression whose text may hold placeholders, each standing for its own text.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(transparent)]
pub struct EntryLines(#[serde(serialize_with = "written")] Template<EntryHole>);

fn written<S: Serializer>(template: &Template<EntryHole>, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(template.as_str())
}

impl<'de> Deserialize<'de> for EntryLines {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<EntryLines, D::Error> {
        let template = Template::read(&String::deserialize(d)?, Braces::Alternatives);
        let lines = EntryLines(template.map_err(serde::de::Error::custom)?);
        lines.of(|_| "x".into()).map_err(serde::de::Error::custom)?;
        Ok(lines)
    }
}

impl EntryLines {
    /// The expression, each placeholder standing for the text `value` gives.
    fn of<'v>(&'v self, value: impl Fn(&'v EntryHole) -> Cow<'v, str>) -> Result<Pattern, PatternError> {
        Pattern::of_text(&self.0.fill(|h| escape(&value(h)).into()))
    }
}

/// What leads to an entry: the key its package was found under, and what was read of it by group.
pub(super) struct Led {
    key: String,
    groups: Fields,
}

impl Led {
    fn value<'l>(&'l self, hole: &EntryHole) -> Cow<'l, str> {
        match hole.0.as_str() {
            HOLE_KEY => self.key.as_str().into(),
            name => self.groups.get(name).map_or("", String::as_str).into(),
        }
    }
}

impl Reference {
    /// The names its places hold.
    pub(super) fn holes(&self) -> impl Iterator<Item = &str> {
        let paths = self.key.iter().flat_map(|key| key.alternatives.iter().flatten()).flat_map(Template::holes);
        paths.chain(self.lines.iter().flat_map(|lines| lines.0.holes())).map(|h| h.0.as_str())
    }

    /// Whether `matches` has the group `name`.
    pub(super) fn has_group(&self, name: &str) -> bool {
        self.matches.iter().any(|form| form.groups().any(|g| g == name))
    }

    /// The group of the package's `line` it is told by; `None` where a value tells it.
    fn group(&self, line: &Fields) -> Option<String> {
        let name = self.by.as_ref()?.to_string();
        line.contains_key(&name).then_some(name)
    }

    /// What leads to the entry `item`, or its `line`, leaves its package to, when it does.
    pub(super) fn led(&self, item: &Item<'_>, line: &Fields) -> Option<Led> {
        let text = match (&self.by, self.group(line)) {
            (_, Some(group)) => line.get(&group).cloned(),
            (Some(by), None) => by.matches(item.value).iter().find_map(|m| scalar(m.value)),
            (None, None) => scalar(item.value),
        }?;
        let found = self.matches.as_ref().map_or_else(|| Some(Vec::new()), |m| m.fields(&text))?;
        let mut groups = line.clone();
        groups.extend(found.into_iter().map(|(name, text)| (name.to_owned(), text.to_owned())));
        Some(Led { key: item.key.unwrap_or_default().to_owned(), groups })
    }

    /// The entry `led` leads to in `doc`: the value at its key, or the groups of its line.
    pub(super) fn entry(&self, doc: &Value, led: &Led) -> Option<Value> {
        if let Some(key) = &self.key {
            let of = |names: &Vec<Template<EntryHole>>| Segments::new(names.iter().map(|n| n.fill(|h| led.value(h))));
            return key.alternatives.iter().find_map(|names| of(names).get(doc)).cloned();
        }
        let form = self.lines.as_ref()?.of(|h| led.value(h)).ok()?;
        let text = &*unix(doc.as_str()?);
        let (_, found) = read_lines(&[form], text, 0..text.len(), |_| None).into_iter().next()?;
        Some(Value::Object(found.into_iter().next()?.into_iter().map(|(k, v)| (k, Value::String(v))).collect()))
    }

    /// `item` and its `line` with `entry` in place of what refers to it.
    pub(super) fn put(&self, entry: Value, value: &Value, line: &Fields) -> (Value, Fields) {
        if let Some(group) = self.group(line) {
            let mut line = line.clone();
            line.remove(&group);
            line.extend(scalar(&entry).map(|text| (group, text)));
            return (entry, line);
        }
        let place = self.by.as_ref().and_then(|by| by.matches(value).into_iter().next()).map(|m| m.place);
        let holder = place.and_then(|place| Some(place.split_last()?.1)).unwrap_or_default();
        let mut whole = value.clone();
        let at = holder.segments().iter().try_fold(&mut whole, |at, key| at.get_mut(key));
        if let Some(at) = at {
            *at = entry;
        }
        (whole, Fields::new())
    }
}
