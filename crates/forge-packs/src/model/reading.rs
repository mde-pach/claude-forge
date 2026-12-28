//! What a document or a text gives, read by the words a pack says it with: the values a key path reaches, the fields of
//! each, and the forms of a text's lines. A tool's findings (`findings`, 06.75, 06.76) and a manifest's or a lock's
//! packages (`read`, 03.77) are read here, and nowhere else.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::ops::Range;
use std::rc::Rc;

use forge_core::glob::Glob;
use forge_core::keypath::{KeyPath, Segments, alternatives_of, names_of, scalar};
use forge_core::lines::Traced;
use forge_core::pattern::{Captures, GaveUp, PatternError, escape as escaped};
use forge_core::relpath::name_of;
use forge_core::template::{Braces, Hole, Template};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::fields::{OneOrMany, True, many_of_text, marker, one_or_many, part};
use crate::issues::ptr;
use crate::model::code::Written;
use crate::model::holes::names;
use crate::model::steps::{self, Part, Step};
use crate::model::values::{DataFormat, Pattern};

/// What is read of one thing, by field name.
pub type Fields = BTreeMap<String, String>;

/// `{key}`, where a field's path is written.
const KEY: &str = "{key}";

/// Nothing read yet.
static UNREAD: Fields = Fields::new();

/// The path of the file, and its name without its extension, where a field's path is written.
const PATH: &str = "{path}";
const STEM: &str = "{stem}";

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
    /// `{path}`: the path of the file the item is in.
    Path,
    /// `{stem}`: the name of that file without its extension.
    Stem,
}

impl<'de> Deserialize<'de> for FieldPath {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<FieldPath, D::Error> {
        let text = String::deserialize(d)?;
        let path = |p: &str| KeyPath::parse(p).map_err(serde::de::Error::custom);
        match text.strip_prefix('^') {
            Some(holder) => path(holder).map(FieldPath::Holder),
            None => match text.trim() {
                KEY => Ok(FieldPath::Key),
                PATH => Ok(FieldPath::Path),
                STEM => Ok(FieldPath::Stem),
                _ => path(&text).map(FieldPath::Item),
            },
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
            FieldPath::Path => f.write_str(PATH),
            FieldPath::Stem => f.write_str(STEM),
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
    /// The path of the file; empty for what a program prints.
    pub file: &'v str,
    /// Its fields already read: what `{<field>}` is in the keys of its others.
    read: &'v Fields,
    /// What the document gave so far.
    looked_up: &'v LookedUp,
}

/// What the paths of holders filled with the values of fields gave in a document: many of its items ask the same of it,
/// each time of all its rules or its files.
#[derive(Debug, Default)]
struct LookedUp(RefCell<HashMap<Asked, Vec<String>>>);

/// A path, the holder it is asked of, and the values it is filled with.
type Asked = (*const KeyPath, *const Value, Vec<String>);

impl Item<'_> {
    /// It, with these fields already read.
    pub fn having<'a>(&'a self, read: &'a Fields) -> Item<'a> {
        Item { read, ..*self }
    }

    /// The texts `field` gives: those of the first of its keys that gives any, through its steps.
    pub fn field(&self, field: &Field) -> Vec<String> {
        let texts = |v: &Value, path: &KeyPath| {
            let found = path.given(self.read).map(|path| path.matches(v)).unwrap_or_default();
            found.iter().filter_map(|m| scalar(m.value)).collect()
        };
        let read = |path: &FieldPath| match path {
            FieldPath::Item(path) => texts(self.value, path),
            FieldPath::Holder(path) => {
                let filled: Vec<String> = path.holes().filter_map(|name| self.read.get(name).cloned()).collect();
                if filled.is_empty() {
                    return texts(self.holder, path);
                }
                let asked = (std::ptr::from_ref(path), std::ptr::from_ref(self.holder), filled);
                self.looked_up.0.borrow_mut().entry(asked).or_insert_with(|| texts(self.holder, path)).clone()
            }
            FieldPath::Key => self.key.map(str::to_owned).into_iter().collect(),
            FieldPath::Path => vec![self.file.to_owned()],
            FieldPath::Stem => {
                let name = name_of(self.file);
                vec![name.rsplit_once('.').map_or(name, |(stem, _)| stem).to_owned()]
            }
        };
        let found = field.at.iter().map(read).find(|found: &Vec<String>| !found.is_empty()).unwrap_or_default();
        if field.steps.is_empty() {
            return found;
        }
        let through = found.iter().flat_map(|text| steps::run(&field.steps, Traced::of(text)));
        through.flatten().map(|value| value.text).collect()
    }
}

/// What `read` gives of each value the paths `at` reach in `doc`, the values of `file`, in their order.
pub fn items<T>(doc: &Value, file: &str, at: &[KeyPath], mut read: impl FnMut(&Item<'_>) -> T) -> Vec<T> {
    let mut out = Vec::new();
    let looked_up = &LookedUp::default();
    for path in at {
        let (outer_path, last) = split_holder(doc, path);
        for outer in outer_path.matches(doc) {
            for item in last.matches(outer.value) {
                let key = item.key.as_ref().or(outer.key.as_ref()).map(String::as_str);
                let place = &outer.place.join(&item.place);
                let (value, holder) = (item.value, outer.value);
                out.push(read(&Item { value, holder, key, place, file, read: &UNREAD, looked_up }));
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

/// `text` with each line ending as `\n`.
pub fn unix(text: &str) -> Cow<'_, str> {
    if text.contains("\r\n") { Cow::Owned(text.replace("\r\n", "\n")) } else { Cow::Borrowed(text) }
}

/// The parts of `text` read: each that `within` names, whole lines; all of it without.
pub fn blocks(text: &str, within: Option<&Part>) -> Vec<Range<usize>> {
    within.map_or_else(|| std::iter::once(0..text.len()).collect(), |part| part.bytes(text))
}

/// What one of `forms` reads of the lines of `text` at `within`, with where the line it was read at starts: at each
/// line that is not blank, the named groups of every match of the first form that matches from there, else what
/// `other` reads of it. A match may go on over the next lines, to the end of `within`, and the lines it took are not
/// read again.
pub fn read_lines(
    forms: &[Pattern],
    text: &str,
    within: Range<usize>,
    other: impl Fn(&str) -> Option<Fields>,
) -> Vec<(usize, Vec<Fields>)> {
    let text = &text[..within.end];
    let mut forms: Vec<Form<'_, '_>> = forms.iter().map(Form::of).collect();
    let mut out = Vec::new();
    let mut read = within.start;
    let mut start = within.start;
    for line in text[within].split_inclusive('\n') {
        let whole = start..start + line.len();
        start = whole.end;
        let line = line.trim_end_matches('\n');
        if whole.start < read || line.trim().is_empty() {
            continue;
        }
        let at = whole.start..whole.start + line.len();
        let found = forms.iter_mut().map(|form| form.at(text, &at)).find(|found| !found.is_empty());
        if let Some(found) = found {
            read = found.iter().map(|(end, _)| *end).max().unwrap_or(whole.end).max(whole.end);
            out.push((whole.start, found.into_iter().map(|(_, fields)| fields).collect()));
        } else if let Some(fields) = other(line) {
            out.push((whole.start, vec![fields]));
        }
    }
    out
}

/// A form of a line, looked for in a text from its start to its end, once.
struct Form<'f, 't> {
    pattern: &'f Pattern,
    /// Its next match; `None`: it is not looked for yet.
    next: Option<Option<Captures<'t>>>,
    /// Up to here, it is looked for in each line alone: a match from there goes on too far.
    alone: usize,
}

impl<'f, 't> Form<'f, 't> {
    fn of(pattern: &'f Pattern) -> Form<'f, 't> {
        Form { pattern, next: None, alone: 0 }
    }

    /// The fields of each of its matches that start on the line at `line` of `text`, each with where the match ends.
    fn at(&mut self, text: &'t str, line: &Range<usize>) -> Vec<(usize, Fields)> {
        let mut out = Vec::new();
        let mut from = line.start;
        while line.start >= self.alone
            && let Some(found) = self.next(text, from..line.end)
        {
            if let Some(end) = over_lines(&found) {
                self.alone = end;
                break;
            }
            let whole = found.get(0).map_or(from..from, |m| m.range());
            let step = text[whole.start..].chars().next().map_or(1, char::len_utf8);
            from = whole.end.max(whole.start + step);
            out.push((whole.end, owned(self.pattern.named_in(&found))));
        }
        if out.is_empty() && line.start < self.alone {
            let alone = self.pattern.captures_iter(&text[line.clone()]);
            out.extend(alone.map(|c| (line.end, owned(self.pattern.named_in(&c)))));
        }
        out
    }

    /// Its first match that starts in `within`; one after it is kept for the lines to come.
    fn next(&mut self, text: &'t str, within: Range<usize>) -> Option<Captures<'t>> {
        let of = |next: &Option<Captures<'t>>, at: usize| next.as_ref().is_some_and(|found| starts(found) < at);
        if self.next.as_ref().is_none_or(|next| of(next, within.start)) {
            match self.pattern.captures_from(text, within.start) {
                Ok(found) => self.next = Some(found),
                Err(GaveUp) => {
                    self.alone = usize::MAX;
                    return None;
                }
            }
        }
        self.next.take_if(|next| of(next, within.end)).flatten()
    }
}

/// Where a match starts.
fn starts(found: &Captures<'_>) -> usize {
    found.get(0).map_or(0, |m| m.start())
}

fn owned(fields: Vec<(&str, &str)>) -> Fields {
    fields.into_iter().map(|(k, v)| (k.to_owned(), v.to_owned())).collect()
}

/// Where the group of a match that names a file or a package ends when it holds the end of a line: no name does, so
/// such a match is none.
fn over_lines(found: &Captures<'_>) -> Option<usize> {
    let named = ["path", NAME].into_iter().filter_map(|group| found.name(group));
    named.filter(|m| m.as_str().contains('\n')).map(|m| m.end()).max()
}

/// Where a value is: a key, or the first of several that is there; with `steps`, what they take out of the value there.
#[derive(Debug, Clone, PartialEq, JsonSchema)]
#[schemars(with = "FieldForm")]
pub struct Field {
    /// The keys, in order.
    pub at: Vec<FieldPath>,
    /// What its text goes through.
    pub steps: Vec<Step>,
}

/// How a field is written.
#[derive(Serialize, JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "Field")]
enum FieldForm {
    /// The key, or the first of several that is there.
    At(#[schemars(with = "OneOrMany<String>")] OneOrMany<FieldPath>),
    /// What the steps take out of the value there.
    Through(Through),
}

/// A value's texts, through steps.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Through {
    /// The key, or the first of several that is there.
    #[schemars(with = "OneOrMany<String>")]
    key: OneOrMany<FieldPath>,
    /// The steps its text goes through, in order.
    #[schemars(length(min = 1))]
    steps: Vec<Step>,
}

impl Field {
    /// The other fields its keys name, as `{<field>}`.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        let paths = self.at.iter().filter_map(|at| match at {
            FieldPath::Item(key) | FieldPath::Holder(key) => Some(key),
            FieldPath::Key | FieldPath::Path | FieldPath::Stem => None,
        });
        paths.flat_map(KeyPath::holes)
    }

    /// Whether it says something of the file the value is in.
    pub(crate) fn of_file(&self) -> bool {
        self.at.iter().any(|at| matches!(at, FieldPath::Path | FieldPath::Stem))
    }
}

impl From<OneOrMany<FieldPath>> for Field {
    fn from(at: OneOrMany<FieldPath>) -> Field {
        Field { at: at.into_vec(), steps: Vec::new() }
    }
}

// a mapping is the one, anything else the other, each read with its own error
impl<'de> Deserialize<'de> for Field {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Field, D::Error> {
        let read = match Value::deserialize(d)? {
            through @ Value::Object(_) => {
                part(&through, "").map(|Through { key, steps }| Field { at: key.into_vec(), steps })
            }
            at => part::<OneOrMany<FieldPath>>(&at, "").map(Field::from),
        };
        read.map_err(serde::de::Error::custom)
    }
}

impl Serialize for Field {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let key = OneOrMany::Many(self.at.clone());
        match self.steps.as_slice() {
            [] => FieldForm::At(key),
            steps => FieldForm::Through(Through { key, steps: steps.to_vec() }),
        }
        .serialize(s)
    }
}

names! {
    /// What the name of a package is made of: what is read of it, by field name.
    FieldHole,
}

/// What reads packages in a file (03.77): the values that are packages, or the lines naming them, and where each says
/// its name and its version; or the pack's code `C`, where these words cannot say it clearly.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "PackageRead")]
pub struct PackageRead<C> {
    /// The values that are packages; left out, the whole text.
    #[serde(default, deserialize_with = "one_or_many", skip_serializing_if = "Vec::is_empty")]
    #[schemars(with = "Option<OneOrMany<String>>")]
    pub key: Vec<KeyPath>,
    /// Only these parts of the text.
    #[serde(default)]
    pub within: Option<Part>,
    /// The forms of what names a package: from the start of a line, and over the next ones if need be. Every match that
    /// starts on the line counts. Its groups are `name` and `version`; any other is a field for `package` or
    /// `refers`. A match without a name is no package.
    #[serde(default, deserialize_with = "many_of_text", skip_serializing_if = "Vec::is_empty")]
    #[schemars(with = "Option<OneOrMany<String>>")]
    pub lines: Vec<Pattern>,
    /// Where a value says its `name` and its `version`: `.` is the value itself, `{key}` the key it is under,
    /// `{path}` the path of the file and `{stem}` its name without extension. Left out: its keys `name` and
    /// `version`. Any other name is a field for `package`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[schemars(with = "BTreeMap<String, Field>", extend("minProperties" = 1))]
    pub fields: BTreeMap<String, Field>,
    /// The name, where one field does not hold it: a text, made of the other fields if need be (`{group}:{artifact}`).
    #[serde(default)]
    pub package: Option<Template<FieldHole>>,
    /// The entry only names another one, which is read in its place: the first that holds. When there is no such entry,
    /// the package has no version.
    #[serde(default, deserialize_with = "one_or_many", skip_serializing_if = "Vec::is_empty")]
    #[schemars(with = "Option<OneOrMany<Reference>>")]
    pub refers: Vec<Reference>,
    /// It is the language or the package manager itself: no registry has it, no lock holds it.
    #[serde(default, deserialize_with = "marker", skip_serializing_if = "std::ops::Not::not")]
    #[schemars(with = "Option<True>")]
    pub toolchain: bool,
    /// The pack's code that reads it, where these words cannot.
    pub read_by: Option<C>,
}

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
        Pattern::of_text(&self.0.fill(|h| escaped(&value(h)).into()))
    }
}

/// What leads to an entry: the key its package was found under, and what was read of it by group.
struct Led {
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
    fn holes(&self) -> impl Iterator<Item = &str> {
        let paths = self.key.iter().flat_map(|key| key.alternatives.iter().flatten()).flat_map(Template::holes);
        paths.chain(self.lines.iter().flat_map(|lines| lines.0.holes())).map(|h| h.0.as_str())
    }

    /// The group of the package's `line` it is told by; `None` where a value tells it.
    fn group(&self, line: &Fields) -> Option<String> {
        let name = self.by.as_ref()?.to_string();
        line.contains_key(&name).then_some(name)
    }

    /// What leads to the entry `item`, or its `line`, leaves its package to, when it does.
    fn led(&self, item: &Item<'_>, line: &Fields) -> Option<Led> {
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
    fn entry(&self, doc: &Value, led: &Led) -> Option<Value> {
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
    fn put(&self, entry: Value, value: &Value, line: &Fields) -> (Value, Fields) {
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

/// A file packages are read in.
#[derive(Clone, Copy)]
pub struct ReadFile<'r> {
    /// Its path.
    pub path: &'r str,
    /// It, parsed by its format; its text, whole, where no `key` is read.
    pub doc: &'r Value,
    /// The files of the project's root a reference names, parsed.
    pub root: &'r dyn Fn(&Reference) -> Vec<Rc<Value>>,
}

/// Why `{key}` stands for nothing.
const NO_KEY: &str = "`{key}` is what a wildcard of `key` matched, and a path here has no wildcard";

impl<C> PackageRead<C> {
    /// The same words, with the code `read_by` names.
    pub fn with_code<D>(self, read_by: Option<D>) -> PackageRead<D> {
        let PackageRead { key, within, lines, fields, package, refers, toolchain, read_by: _ } = self;
        PackageRead { key, within, lines, fields, package, refers, toolchain, read_by }
    }

    /// Whether a form of `lines` has the group `name`.
    fn has_group(&self, name: &str) -> bool {
        self.lines.iter().any(|form| form.groups().any(|g| g == name))
    }

    /// Each problem of its words together, with the pointer of the word.
    pub fn problems(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = Vec::new();
        let mut say = |at: &str, why: String| out.push((at.to_owned(), why));
        if self.read_by.is_some() {
            let words = [
                ("/fields", !self.fields.is_empty()),
                ("/lines", !self.lines.is_empty()),
                ("/refers", !self.refers.is_empty()),
                ("/within", self.within.is_some()),
                ("/package", self.package.is_some()),
            ];
            for (at, _) in words.into_iter().filter(|(_, said)| *said) {
                say(at, "`read_by` reads the packages: this says nothing beside it".to_owned());
            }
            return out;
        }
        if self.lines.is_empty() {
            if self.key.is_empty() {
                say("", "`key` or `lines` says where the packages are, or `read_by` what reads them".to_owned());
            }
            if self.within.is_some() {
                say("/within", "it keeps the lines `lines` reads, and there are none".to_owned());
            }
        }
        // a path of plain names finds its value under no key it could give
        let keyless = self.key.is_empty() || self.key.iter().any(|k| k.captures() == 0);
        let named: BTreeSet<&str> = self.package.iter().flat_map(Template::holes).map(FieldHole::as_str).collect();
        let referring = self.refers.iter().flat_map(Reference::holes);
        let by = self.refers.iter().filter_map(|r| r.by.as_ref()).map(ToString::to_string).collect::<Vec<_>>();
        let used: BTreeSet<&str> = [NAME, VERSION].into_iter().chain(named.iter().copied()).chain(referring).collect();
        let used = |name: &str| used.contains(name) || by.iter().any(|by| by == name);
        for (name, field) in &self.fields {
            let at = ptr("/fields", name);
            if keyless && field.at.contains(&FieldPath::Key) {
                say(&at, NO_KEY.to_owned());
            }
            if !used(name) {
                say(&at, "it is nothing of a package: `name`, `version`, or a part `package` writes".to_owned());
            }
        }
        for name in named.iter().filter(|n| ![NAME, VERSION].contains(*n)) {
            if !self.fields.contains_key(*name) && !self.has_group(name) {
                say("/package", format!("{{{name}}} is neither a field nor a named group of `lines`"));
            }
        }
        for (i, refers) in self.refers.iter().enumerate() {
            let at = if self.refers.len() == 1 { "/refers".to_owned() } else { ptr("/refers", i) };
            if refers.key.is_some() == refers.lines.is_some() {
                say(&at, "the entry is at a `key` or on `lines`: one of them says where".to_owned());
            }
            if refers.files.is_empty() && refers.key.is_some() == self.key.is_empty() {
                let why = "the same file is read by its keys or as a text, as the packages are: `files` names another";
                say(&at, why.to_owned());
            }
            if keyless && refers.holes().any(|h| h == HOLE_KEY) {
                say(&at, NO_KEY.to_owned());
            }
            let group =
                |n: &str| refers.matches.as_ref().is_some_and(|m| m.groups().any(|g| g == n)) || self.has_group(n);
            if let Some(other) = refers.holes().find(|h| *h != HOLE_KEY && !group(h)) {
                say(&at, format!("{{{other}}} is neither {KEY} nor a named group of `matches`"));
            }
        }
        for form in &self.lines {
            if let Some(other) = form.groups().find(|g| !used(g)) {
                say("/lines", format!("the group {other} is nothing of a package: `name` or `version`"));
            }
            if !form.groups().any(|g| g == NAME) && self.package.is_none() && !self.fields.contains_key(NAME) {
                let says = "nothing names the package: a group `name`, `fields.name` or `package`";
                say("/lines", says.to_owned());
            }
        }
        out
    }

    /// The packages of `file`, in reading order.
    pub fn packages(&self, file: ReadFile<'_>, code: impl Fn(&C, &Value) -> Vec<Written>) -> Vec<ReadPackage> {
        let read = |item: &Item<'_>| match (&self.read_by, item.value) {
            (Some(by), value) => {
                let found = |written| ReadPackage { written, value: value.clone(), at: item.place.clone() };
                code(by, value).into_iter().map(found).collect()
            }
            (None, Value::String(text)) if !self.lines.is_empty() => self.of_text(item, text, file),
            (None, _) if !self.lines.is_empty() => Vec::new(),
            (None, value) => {
                // several ways of one package (Poetry's, by Python or platform): the first
                let first = value.as_array().and_then(|ways| ways.first()).unwrap_or(value);
                let item = &Item { value: first, ..*item };
                self.package(item, &Fields::new(), (value.clone(), item.place.clone()), file).into_iter().collect()
            }
        };
        if self.key.is_empty() {
            let place = &Segments::default();
            let (value, looked_up) = (file.doc, &LookedUp::default());
            return read(&Item { value, holder: value, key: None, place, file: file.path, read: &UNREAD, looked_up });
        }
        items(file.doc, file.path, &self.key, read).concat()
    }

    /// The packages the lines of `text`, the value of `item`, name.
    fn of_text(&self, item: &Item<'_>, text: &str, file: ReadFile<'_>) -> Vec<ReadPackage> {
        let whole = self.key.is_empty();
        let text = &*unix(text);
        let several = text.lines().nth(1).is_some();
        let (mut line, mut counted) = (0, 0);
        let mut out = Vec::new();
        for block in blocks(text, self.within.as_ref()) {
            for (at, found) in read_lines(&self.lines, text, block, |_| None) {
                line += text[counted..at].matches('\n').count();
                counted = at;
                let place = if whole || several { item.place.child(&line.to_string()) } else { item.place.clone() };
                let value = Value::String(text[at..].lines().next().unwrap_or_default().trim().to_owned());
                out.extend(found.iter().filter_map(|f| self.package(item, f, (value.clone(), place.clone()), file)));
            }
        }
        out
    }

    /// The package `item` is, written as `value` at `at`: what the groups of its line give, else its fields; `None`
    /// when nothing names it. One that refers to an entry has that entry in place of what refers to it, and no
    /// version when there is none.
    fn package(
        &self,
        item: &Item<'_>,
        line: &Fields,
        (value, at): (Value, Segments),
        file: ReadFile<'_>,
    ) -> Option<ReadPackage> {
        let mut led = self.refers.iter().filter_map(|r| Some((r, r.led(item, line)?))).peekable();
        let refers = led.peek().is_some();
        let entry = led.find_map(|(r, led)| {
            let entry = if r.files.is_empty() {
                r.entry(file.doc, &led)
            } else {
                (file.root)(r).iter().find_map(|doc| r.entry(doc, &led))
            };
            Some(r.put(entry?, item.value, line))
        });
        let (item, line) = match &entry {
            Some((value, line)) => (&Item { value, ..*item }, line),
            None => (item, line),
        };
        let field = |name: &str| {
            let said = || match self.fields.get(name) {
                Some(field) => item.field(field),
                None if [NAME, VERSION].contains(&name) => item.field(&own(name)),
                None => Vec::new(),
            };
            line.get(name).cloned().or_else(|| said().into_iter().next())
        };
        let name = match &self.package {
            Some(made) => made.try_fill(|h| field(h.as_str()).map(Cow::from).ok_or(())).ok(),
            None => field(NAME),
        };
        let version = field(VERSION).filter(|_| entry.is_some() || !refers);
        Some(ReadPackage { written: Written { name: name.filter(|n| !n.is_empty())?, version }, value, at })
    }
}

/// The key `name` of the value itself.
fn own(name: &str) -> Field {
    Field { at: KeyPath::parse(name).into_iter().map(FieldPath::Item).collect(), steps: Vec::new() }
}
