//! What a document or a text gives, read by the words a pack says it with: the values a key path reaches, the fields of
//! each, and the forms of a text's lines. A tool's findings (`findings`, 06.75, 06.76) and a manifest's or a lock's
//! packages (`read`, 03.77) are read here, and nowhere else.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;

use forge_core::keypath::{KeyPath, Segments, names_of, scalar};
use forge_core::template::{Template, TemplateError};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::fields::{OneOrMany, True, marker, one_or_many};
use crate::model::code::Written;
use crate::model::files::Block;
use crate::model::holes::names;
use crate::model::values::{DataFormat, Pattern};

/// What is read of one thing, by field name.
pub type Fields = BTreeMap<String, String>;

/// `{key}`, where a field's path is written.
const KEY: &str = "{key}";

/// Its name, among the placeholders of a path.
const HOLE_KEY: &str = "key";

/// Where a field of an item is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldPath {
    /// `<path>`: a key path in the item, `.` the item itself.
    Item(KeyPath),
    /// `^<path>`: a key path in the value that holds the item.
    Holder(KeyPath),
    /// `{key}`: the key the item was found under.
    Key,
}

impl<'de> Deserialize<'de> for FieldPath {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<FieldPath, D::Error> {
        let text = String::deserialize(d)?;
        let path = |p: &str| KeyPath::parse(p).map_err(serde::de::Error::custom);
        match text.strip_prefix('^') {
            Some(holder) => path(holder).map(FieldPath::Holder),
            None if text.trim() == KEY => Ok(FieldPath::Key),
            None => path(&text).map(FieldPath::Item),
        }
    }
}

impl fmt::Display for FieldPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FieldPath::Item(path) if path.to_string().is_empty() => f.write_str("."),
            FieldPath::Item(path) => path.fmt(f),
            FieldPath::Holder(path) => write!(f, "^{path}"),
            FieldPath::Key => f.write_str(KEY),
        }
    }
}

impl Serialize for FieldPath {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

/// A value read as an item.
#[derive(Debug, Clone, Copy)]
pub struct Item<'v> {
    /// The value.
    pub value: &'v Value,
    /// The value that holds it.
    pub holder: &'v Value,
    /// The last key a wildcard of the path to it matched.
    pub key: Option<&'v str>,
    /// Where it is in the document.
    pub place: &'v Segments,
}

impl Item<'_> {
    /// The texts the first of `paths` that gives any gives; none when none does.
    pub fn field(&self, paths: &[FieldPath]) -> Vec<String> {
        let texts = |v: &Value, path: &KeyPath| path.matches(v).iter().filter_map(|m| scalar(&m.value)).collect();
        let read = |path: &FieldPath| match path {
            FieldPath::Item(path) => texts(self.value, path),
            FieldPath::Holder(path) => texts(self.holder, path),
            FieldPath::Key => self.key.map(str::to_owned).into_iter().collect(),
        };
        paths.iter().map(read).find(|found: &Vec<String>| !found.is_empty()).unwrap_or_default()
    }
}

/// What `read` gives of each value the paths `at` reach in `doc`, in their order.
pub fn items<T>(doc: &Value, at: &[KeyPath], mut read: impl FnMut(&Item<'_>) -> T) -> Vec<T> {
    let mut out = Vec::new();
    for path in at {
        let (outer_path, last) = split_holder(doc, path);
        for outer in outer_path.matches(doc) {
            for item in last.matches(&outer.value) {
                let key = item.key.as_ref().or(outer.key.as_ref()).map(String::as_str);
                let place = &outer.place.join(&item.place);
                out.push(read(&Item { value: &item.value, holder: &outer.value, key, place }));
            }
        }
    }
    out
}

/// `items` split where the item's holder is: the longest leading part of the path whose values in `doc` are not
/// lists, and the rest (ESLint's `*.messages.*`: each file's result, then `messages.*`); the whole document holds
/// the items of a path of several alternatives.
fn split_holder(doc: &Value, items: &KeyPath) -> (KeyPath, KeyPath) {
    let depth = items.depth().unwrap_or_default();
    (1..depth)
        .rev()
        .filter_map(|n| items.split_at(n))
        .find(|(outer, _)| outer.matches(doc).iter().all(|m| !m.value.is_array()))
        .unwrap_or_else(|| (KeyPath::default(), items.clone()))
}

/// What one of `forms` reads of `lines`, with the index of the line it was read at: at each line, the named groups of
/// every match of the first form that matches there, else what `other` reads of it. A form takes one line more for each
/// `\n` it writes, and these are not read again.
pub fn read_lines(
    forms: &[Pattern],
    lines: &[&str],
    other: impl Fn(&str) -> Option<Fields>,
) -> Vec<(usize, Vec<Fields>)> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let form = forms.iter().find_map(|form| {
            let more = form.as_str().matches(r"\n").count();
            let found = form.all_fields(&shown(lines, at, more)?).into_iter().map(owned).collect::<Vec<_>>();
            (!found.is_empty()).then_some((found, more))
        });
        if let Some((found, more)) = form.or_else(|| Some((vec![other(lines[at])?], 0))) {
            out.push((at, found));
            at += more;
        }
        at += 1;
    }
    out
}

/// The line at `at` of `lines` and the `more` after it, `None` where there are fewer.
fn shown<'t>(lines: &[&'t str], at: usize, more: usize) -> Option<Cow<'t, str>> {
    let shown = lines.get(at..=at + more)?;
    Some(if more == 0 { Cow::Borrowed(shown[0]) } else { Cow::Owned(shown.join("\n")) })
}

fn owned(fields: Vec<(&str, &str)>) -> Fields {
    fields.into_iter().map(|(k, v)| (k.to_owned(), v.to_owned())).collect()
}

/// What reads packages in a manifest or a lock (03.77): the values that are packages, or the lines naming them, and
/// where each says its name and its version; or the pack's code `C`, where these words cannot say it clearly.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "PackageRead")]
pub struct PackageRead<C> {
    /// The key paths of the packages, one value each; without one, the file's whole text.
    #[serde(default, deserialize_with = "one_or_many", skip_serializing_if = "Vec::is_empty")]
    #[schemars(with = "Option<OneOrMany<String>>")]
    pub key: Vec<KeyPath>,
    /// Where a value says the package's name and version.
    #[serde(default)]
    pub fields: Option<PackageFields>,
    /// The forms of a line that names a package, by its groups `name` and `version`: the lines of the file, or those of
    /// each value that is a text. A form with `\n` also takes the line after.
    #[serde(default, deserialize_with = "one_or_many", skip_serializing_if = "Vec::is_empty")]
    #[schemars(with = "Option<OneOrMany<Pattern>>")]
    pub lines: Vec<Pattern>,
    /// The entries that only name another of the project root, which is read instead: the first that holds.
    #[serde(default, deserialize_with = "one_or_many", skip_serializing_if = "Vec::is_empty")]
    #[schemars(with = "Option<OneOrMany<Reference>>")]
    pub refers: Vec<Reference>,
    /// Only the lines of such blocks are read.
    #[serde(default)]
    pub within: Option<Block>,
    /// The package meant, where the file does not name it.
    #[serde(default)]
    pub package: Option<String>,
    /// It is the language or the package manager, which no install adds: no registry has it, no lock holds it.
    #[serde(default, deserialize_with = "marker", skip_serializing_if = "std::ops::Not::not")]
    #[schemars(with = "Option<True>")]
    pub toolchain: bool,
    /// The `form` code reading each value, or the file's text, instead.
    pub read_by: Option<C>,
}

/// Where a value says what the package is: `.` is the value itself, `{key}` the key it was found under.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PackageFields {
    /// Its name: the first of these paths that gives one; its own `name` when left out.
    #[serde(default = "own_name", deserialize_with = "one_or_many")]
    #[schemars(with = "Option<OneOrMany<String>>")]
    pub name: Vec<FieldPath>,
    /// Its version: the first of these paths that gives one; its own `version` when left out.
    #[serde(default = "own_version", deserialize_with = "one_or_many")]
    #[schemars(with = "Option<OneOrMany<String>>")]
    pub version: Vec<FieldPath>,
}

names! {
    /// What the entry a package refers to is found by: `key`, or a named group of `matches`.
    ReferenceHole,
}

/// How a manifest leaves a package to its project root, and where the root declares it (`foo.workspace = true`,
/// `"react": "catalog:"`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Reference {
    /// Where the value says so: a path in it, itself when left out.
    #[serde(default = "itself")]
    #[schemars(with = "Option<String>")]
    pub by: FieldPath,
    /// What the text there is; without it, any.
    #[serde(default)]
    pub matches: Option<Pattern>,
    /// The file of the project root.
    pub file: String,
    /// How it parses: the format of its name (03.59).
    #[serde(skip)]
    pub format: Option<DataFormat>,
    /// The key of the entry in it, the first of these that is there: a path whose names may hold `{key}`, the key the
    /// package was found under, and the named groups of `matches`.
    #[serde(deserialize_with = "one_or_many")]
    #[schemars(with = "OneOrMany<String>")]
    pub to: Vec<EntryPath>,
}

fn itself() -> FieldPath {
    FieldPath::Item(KeyPath::default())
}

/// The path of one key, whose names may hold placeholders.
#[derive(Debug, Clone, PartialEq)]
pub struct EntryPath {
    written: String,
    names: Vec<Template<ReferenceHole>>,
}

impl<'de> Deserialize<'de> for EntryPath {
    #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<EntryPath, D::Error> {
        let written = String::deserialize(d)?;
        let names = names_of(&written).map_err(serde::de::Error::custom)?;
        let names = names.iter().map(|n| Template::parse(n)).collect::<Result<_, TemplateError>>();
        Ok(EntryPath { names: names.map_err(serde::de::Error::custom)?, written })
    }
}

impl Serialize for EntryPath {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.written)
    }
}

impl Reference {
    /// The names its paths hold, each once per place.
    fn holes(&self) -> impl Iterator<Item = &str> {
        self.to.iter().flat_map(|to| &to.names).flat_map(Template::holes).map(ReferenceHole::as_str)
    }

    /// The keys of the entry `item` leaves its package to, when it does.
    fn of(&self, item: &Item<'_>) -> Option<Vec<Segments>> {
        let text = item.field(std::slice::from_ref(&self.by)).into_iter().next()?;
        let groups = self.matches.as_ref().map_or_else(|| Some(Vec::new()), |m| m.fields(&text))?;
        let hole = |h: &ReferenceHole| match h.as_str() {
            HOLE_KEY => item.key.unwrap_or_default(),
            name => groups.iter().find(|(n, _)| *n == name).map_or("", |(_, v)| v),
        };
        Some(self.to.iter().map(|to| Segments::new(to.names.iter().map(|n| n.fill(|h| hole(h).into())))).collect())
    }
}

fn own(field: &str) -> Vec<FieldPath> {
    KeyPath::parse(field).into_iter().map(FieldPath::Item).collect()
}

fn own_name() -> Vec<FieldPath> {
    own(NAME)
}

fn own_version() -> Vec<FieldPath> {
    own(VERSION)
}

/// The two things read of a package, as groups of a line and as its own fields.
const NAME: &str = "name";
const VERSION: &str = "version";

/// A package read where it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadPackage {
    /// Its name and its version, as written.
    pub written: Written,
    /// What the file writes of it: the value, or the line.
    pub value: Value,
    /// Where: the keys and list indices to it, and the index of its line in a text of several.
    pub at: Segments,
}

/// Why `{key}` stands for nothing.
const NO_KEY: &str = "`{key}` is what a wildcard of `key` matched, and a path here has no wildcard";

/// The value at a key of a file of the project root, where a reference leads.
pub type RootEntry<'r> = &'r dyn Fn(&Reference, &[Segments]) -> Option<Value>;

impl<C> PackageRead<C> {
    /// The same words, with the code `read_by` names.
    pub fn with_code<D>(self, read_by: Option<D>) -> PackageRead<D> {
        let PackageRead { key, fields, lines, refers, within, package, toolchain, read_by: _ } = self;
        PackageRead { key, fields, lines, refers, within, package, toolchain, read_by }
    }

    /// Each problem of its words together, with the pointer of the word.
    pub fn problems(&self) -> Vec<(&'static str, String)> {
        let mut out = Vec::new();
        let words = [
            ("/fields", self.fields.is_some()),
            ("/lines", !self.lines.is_empty()),
            ("/refers", !self.refers.is_empty()),
            ("/within", self.within.is_some()),
            ("/package", self.package.is_some()),
        ];
        if self.read_by.is_some() {
            let beside = words.into_iter().filter(|(_, said)| *said);
            out.extend(
                beside.map(|(at, _)| (at, "`read_by` reads the packages: this says nothing beside it".to_owned())),
            );
            return out;
        }
        if self.lines.is_empty() {
            if self.key.is_empty() {
                out.push(("", "`key` or `lines` says where the packages are, or `read_by` what reads them".to_owned()));
            }
            if self.within.is_some() {
                out.push(("/within", "it keeps the lines `lines` reads, and there are none".to_owned()));
            }
        }
        // a path of plain names finds its value under no key it could give
        let keyless = self.key.is_empty() || self.key.iter().any(|k| k.captures() == 0);
        let fields = self.fields.iter().flat_map(|f| f.name.iter().chain(&f.version));
        if keyless && fields.into_iter().any(|f| *f == FieldPath::Key) {
            out.push(("/fields", NO_KEY.to_owned()));
        }
        for refers in &self.refers {
            let group = |n: &str| refers.matches.as_ref().is_some_and(|m| m.groups().any(|g| g == n));
            if self.key.is_empty() || (keyless && refers.holes().any(|h| h == HOLE_KEY)) {
                out.push(("/refers", NO_KEY.to_owned()));
            }
            if let Some(other) = refers.holes().find(|h| *h != HOLE_KEY && !group(h)) {
                out.push(("/refers", format!("{{{other}}} is neither {KEY} nor a named group of `matches`")));
            }
        }
        for form in &self.lines {
            if let Some(other) = form.groups().find(|g| ![NAME, VERSION].contains(g)) {
                out.push(("/lines", format!("the group {other} is nothing of a package: `name` or `version`")));
            }
            if !form.groups().any(|g| g == NAME) && self.package.is_none() && self.fields.is_none() {
                let says = "nothing names the package: a group `name`, `fields.name` or `package`";
                out.push(("/lines", says.to_owned()));
            }
        }
        out
    }

    /// The packages of `doc`, a file parsed by its format (its text, whole, where no `key` is read), in reading order;
    /// `root` gives the entries of the project root they refer to.
    pub fn packages(
        &self,
        doc: &Value,
        code: impl Fn(&C, &Value) -> Vec<Written>,
        root: RootEntry<'_>,
    ) -> Vec<ReadPackage> {
        let read = |item: &Item<'_>| match (&self.read_by, item.value) {
            (Some(by), value) => {
                let found = |written| ReadPackage { written, value: value.clone(), at: item.place.clone() };
                code(by, value).into_iter().map(found).collect()
            }
            (None, Value::String(text)) if !self.lines.is_empty() => self.of_text(item, text, root),
            (None, _) if !self.lines.is_empty() => Vec::new(),
            (None, value) => {
                // several ways of one package (Poetry's, by Python or platform): the first
                let first = value.as_array().and_then(|ways| ways.first()).unwrap_or(value);
                let item = &Item { value: first, ..*item };
                self.package(item, &Fields::new(), (value.clone(), item.place.clone()), root).into_iter().collect()
            }
        };
        if self.key.is_empty() {
            return read(&Item { value: doc, holder: doc, key: None, place: &Segments::default() });
        }
        items(doc, &self.key, read).concat()
    }

    /// The packages the lines of `text`, the value of `item`, name.
    fn of_text(&self, item: &Item<'_>, text: &str, root: RootEntry<'_>) -> Vec<ReadPackage> {
        let whole = self.key.is_empty();
        let lines: Vec<&str> = text.lines().collect();
        let blocks = match &self.within {
            Some(block) => block.ranges(&lines),
            None if lines.is_empty() => Vec::new(),
            None => vec![(0, lines.len() - 1)],
        };
        let mut out = Vec::new();
        for (first, last) in blocks {
            for (at, found) in read_lines(&self.lines, &lines[first..=last], |_| None) {
                let line = first + at;
                let place =
                    if whole || lines.len() > 1 { item.place.child(&line.to_string()) } else { item.place.clone() };
                let value = Value::String(lines[line].trim().to_owned());
                out.extend(found.iter().filter_map(|f| self.package(item, f, (value.clone(), place.clone()), root)));
            }
        }
        out
    }

    /// The package `item` is, written as `value` at `at`: what the groups of its line give, else its fields, else the
    /// one meant; `None` when nothing names it. One that refers to an entry of the project root is that entry, and has
    /// no version when there is none.
    fn package(
        &self,
        item: &Item<'_>,
        line: &Fields,
        (value, at): (Value, Segments),
        root: RootEntry<'_>,
    ) -> Option<ReadPackage> {
        let mut led = self.refers.iter().filter_map(|r| Some((r, r.of(item)?))).peekable();
        let refers = led.peek().is_some();
        let entry = led.find_map(|(r, keys)| root(r, &keys));
        let none = Fields::new();
        let (item, line) = match &entry {
            Some(entry) => (&Item { value: entry, ..*item }, &none),
            None => (item, line),
        };
        let field = |name: &str, paths: fn(&PackageFields) -> &[FieldPath], own: fn() -> Vec<FieldPath>| {
            let said = || match &self.fields {
                Some(fields) => item.field(paths(fields)),
                None => item.field(&own()),
            };
            line.get(name).cloned().or_else(|| said().into_iter().next())
        };
        let name = field(NAME, |f| &f.name, own_name).or_else(|| self.package.clone()).filter(|n| !n.is_empty())?;
        let version = field(VERSION, |f| &f.version, own_version).filter(|_| entry.is_some() || !refers);
        Some(ReadPackage { written: Written { name, version }, value, at })
    }
}
