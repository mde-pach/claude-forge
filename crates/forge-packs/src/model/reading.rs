//! What a document or a text gives, read by the words a pack says it with: the values a key path reaches, the fields of
//! each, and the forms of a text's lines. A tool's findings (`findings`, 06.75, 06.76) and a manifest's or a lock's
//! packages ([`super::package_read`]) are read by it, and by nothing else.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::ops::Range;

use forge_core::keypath::{KeyPath, Segments, scalar};
use forge_core::lines::Traced;
use forge_core::pattern::{Captures, GaveUp};
use forge_core::relpath::name_of;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::fields::{OneOrMany, part};
use crate::model::steps::{self, Part, Step};
use crate::model::values::Pattern;

/// What is read of one thing, by field name.
pub type Fields = BTreeMap<String, String>;

/// `{key}`, where a field's path is written.
pub(super) const KEY: &str = "{key}";

/// Nothing read yet.
static UNREAD: Fields = Fields::new();

/// The path of the file, and its name without its extension, where a field's path is written.
const PATH: &str = "{path}";
const STEM: &str = "{stem}";

/// The field that is the name of a package.
pub(super) const NAME: &str = "name";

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

    /// It, with `value` in place of its own.
    pub(super) fn holding<'a>(&'a self, value: &'a Value) -> Item<'a> {
        Item { value, ..*self }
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
