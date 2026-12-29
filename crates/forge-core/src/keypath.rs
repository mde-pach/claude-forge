//! The one key-path language over a document read as a value (spec 04 Formats "Key path"): dot-separated segments,
//! each a name, `"a quoted.name"`, `*`, `**` (this map and every one below it), `"re:<regex>"` or `{a,b}`, with any
//! number of `[k=v]`, `[k!=v]` and `[k=*]`, which may stand alone; `a.b|c.d` is the first of these paths that is
//! there; `.` (or the empty path) the whole value. A name met on a list reads each item's, a number that item, `*`
//! each item. Conditions, roles, workspaces, dependency sources, `settings` enforcements and tool readers all walk
//! documents with it.
//!
//! [`Segments`] is its literal counterpart (spec 10 Formats): a key path that names one key, as the list of its
//! segments, never a dotted string. It is what Forge writes at (tables, settings entries, setup steps) and the
//! JSON pointer of a key (RFC 6901) is its other written form.

mod syntax;
mod walk;

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;
use std::hash::{Hash, Hasher};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::pattern::Pattern;
use syntax::{seg, split_top, written};
use walk::walk;

pub use syntax::{alternatives_of, names_of};
pub use walk::Match;

/// A value as text: a scalar's ([`scalar`]), nothing for null, a list or map as JSON.
pub fn text(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        v => scalar(v).unwrap_or_else(|| v.to_string()),
    }
}

/// A scalar's text: a string as it is, a whole number without a fraction; `None` for null, a list or a map.
pub fn scalar(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(_) => Some(crate::number::normal(v.clone()).to_string()),
        Value::Bool(b) => Some(b.to_string()),
        Value::Null | Value::Array(_) | Value::Object(_) => None,
    }
}

/// What a segment selects.
#[derive(Debug, Clone)]
enum Sel {
    Name(String),
    Any,
    /// The map itself and every one below it (`**`).
    Below,
    Re(Pattern),
    Set(Vec<String>),
    /// The value itself, for its filters.
    Itself,
}

/// A segment's filter.
#[derive(Debug, Clone)]
enum Filter {
    /// The maps where this path reaches this value (`[k=v]`), or does not (`[k!=v]`).
    Is { key: KeyPath, value: String, not: bool },
    /// A list of maps indexed by a key: one match per value of it (`[k=*]`).
    Index(String),
}

#[derive(Debug, Clone)]
struct Seg {
    sel: Sel,
    filters: Vec<Filter>,
}

/// The name of `text`, when it is `{name}`.
fn hole(text: &str) -> Option<&str> {
    text.strip_prefix('{').and_then(|t| t.strip_suffix('}'))
}

impl Seg {
    /// The names that stand in it for a value, as `{name}`.
    fn holes(&self) -> impl Iterator<Item = &str> {
        let whole = match &self.sel {
            Sel::Set(names) if names.len() == 1 => names.first().map(String::as_str),
            _ => None,
        };
        let filtered = self.filters.iter().filter_map(|f| match f {
            Filter::Is { value, .. } => hole(value),
            Filter::Index(_) => None,
        });
        whole.into_iter().chain(filtered)
    }

    /// Puts the value of each name of `values` where `{name}` stands for it.
    fn give(&mut self, values: &BTreeMap<String, String>) {
        if let Sel::Set(names) = &self.sel
            && let [name] = names.as_slice()
            && let Some(given) = values.get(name)
        {
            self.sel = Sel::Name(given.clone());
        }
        for filter in &mut self.filters {
            if let Filter::Is { value, .. } = filter
                && let Some(given) = hole(value).and_then(|name| values.get(name))
            {
                given.clone_into(value);
            }
        }
    }

    /// It matches keys or items it does not name (`{a,b}` names them).
    fn wild(&self) -> bool {
        matches!(self.sel, Sel::Any | Sel::Below | Sel::Re(_)) || self.indexes() > 0
    }

    /// How many of its filters give a match for each value of a key.
    fn indexes(&self) -> usize {
        self.filters.iter().filter(|f| matches!(f, Filter::Index(_))).count()
    }
}

/// One alternative of a key path: its text and its segments, each with its text.
#[derive(Debug, Clone)]
struct Alt {
    text: String,
    segs: Vec<Seg>,
    parts: Vec<String>,
}

/// Whether a setting's value reads as on: `true`, or a text `true`, `1`, `yes`, `on` in any case.
pub fn is_on(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::String(s) => matches!(s.trim().to_lowercase().as_str(), "true" | "1" | "yes" | "on"),
        _ => false,
    }
}

/// A parsed key path: its alternatives, each a list of segments, and the text it was written as. Two paths are
/// equal when written the same.
#[derive(Debug, Clone)]
pub struct KeyPath {
    text: String,
    alts: Vec<Alt>,
}

impl KeyPath {
    /// Parses a key path.
    pub fn parse(s: &str) -> Result<KeyPath, String> {
        let text = s.trim();
        let alt = |alt: &str| -> Result<Alt, String> {
            let parts: Vec<String> = match alt.trim() {
                "" | "." => Vec::new(),
                a => split_top(a, '.').into_iter().map(|p| p.trim().to_owned()).collect(),
            };
            let segs =
                parts.iter().map(|part| seg(part).map_err(|e| format!("key {text}: {e}"))).collect::<Result<_, _>>()?;
            Ok(Alt { text: alt.trim().to_owned(), segs, parts })
        };
        Ok(KeyPath {
            text: text.to_owned(),
            alts: split_top(text, '|').into_iter().map(alt).collect::<Result<_, _>>()?,
        })
    }

    /// Its first alternative, a path of its own (`a.b` of `a.b|c`): as findings name an unset key.
    pub fn first(&self) -> KeyPath {
        let alts: Vec<Alt> = self.alts.iter().take(1).cloned().collect();
        KeyPath { text: alts.first().map(|a| a.text.clone()).unwrap_or_default(), alts }
    }

    /// How many segments a path of one alternative has; `None` with several.
    pub fn depth(&self) -> Option<usize> {
        match self.alts.as_slice() {
            [alt] => Some(alt.segs.len()),
            _ => None,
        }
    }

    /// A path of one alternative cut after its `n`th segment: the leading path and the rest (`a.b.c` at 1 is `a`
    /// and `b.c`); `None` with several alternatives or fewer segments.
    pub fn split_at(&self, n: usize) -> Option<(KeyPath, KeyPath)> {
        let [alt] = self.alts.as_slice() else { return None };
        if n > alt.segs.len() {
            return None;
        }
        let part = |segs: &[Seg], parts: &[String]| {
            let text = parts.join(".");
            KeyPath { text: text.clone(), alts: vec![Alt { text, segs: segs.to_vec(), parts: parts.to_vec() }] }
        };
        Some((part(&alt.segs[..n], &alt.parts[..n]), part(&alt.segs[n..], &alt.parts[n..])))
    }

    /// The one key it names, when it names one: a single alternative of plain names.
    pub fn literal(&self) -> Option<Segments> {
        let [alt] = self.alts.as_slice() else { return None };
        alt.segs
            .iter()
            .map(|s| match (&s.sel, s.filters.as_slice()) {
                (Sel::Name(n), []) => Some(n.clone()),
                _ => None,
            })
            .collect::<Option<Vec<String>>>()
            .map(Segments)
    }

    /// Whether its last segment is a wildcard (its matches are entries of their own).
    pub fn ends_wild(&self) -> bool {
        self.alts.iter().any(|a| a.segs.last().is_some_and(Seg::wild))
    }

    /// Whether a segment is a wildcard (`*`, a regex, `[k=*]`): it may reach several values.
    pub fn is_wild(&self) -> bool {
        self.alts.iter().flat_map(|a| &a.segs).any(Seg::wild)
    }

    /// The names that stand in it for a value, as `{name}`: that of a filter (`[id={code}]`), or a whole segment.
    pub fn holes(&self) -> impl Iterator<Item = &str> {
        self.alts.iter().flat_map(|a| &a.segs).flat_map(Seg::holes)
    }

    /// The path with the value of each name of `values` where `{name}` stands for it; `None` when one has no value.
    pub fn given(&self, values: &BTreeMap<String, String>) -> Option<Cow<'_, KeyPath>> {
        if self.holes().next().is_none() {
            return Some(Cow::Borrowed(self));
        }
        if self.holes().any(|name| !values.contains_key(name)) {
            return None;
        }
        let mut path = self.clone();
        for seg in path.alts.iter_mut().flat_map(|a| &mut a.segs) {
            seg.give(values);
        }
        Some(Cow::Owned(path))
    }

    /// How many of its matches' `caps` it can fill: its wildcards, name sets among them.
    pub fn captures(&self) -> usize {
        let one = |s: &Seg| usize::from(matches!(s.sel, Sel::Any | Sel::Re(_) | Sel::Set(_))) + s.indexes();
        self.alts.iter().map(|a| a.segs.iter().map(one).sum()).max().unwrap_or(0)
    }

    /// The value it reaches in `doc`, as one: a wildcard path gives the list of what it reached, any other the
    /// first value reached.
    pub fn value(&self, doc: &Value) -> Option<Value> {
        let mut m = self.matches(doc).into_iter().map(|m| m.value.clone());
        if self.is_wild() { Some(Value::Array(m.collect())) } else { m.next() }
    }

    /// The values it reaches in `doc`: those of its first alternative that reaches any.
    pub fn matches<'v>(&self, doc: &'v Value) -> Vec<Match<'v>> {
        self.alts.iter().map(|alt| walk(doc, &alt.segs)).find(|found| !found.is_empty()).unwrap_or_default()
    }
}

impl From<&Segments> for KeyPath {
    /// The path naming exactly `segments`' key.
    fn from(segments: &Segments) -> KeyPath {
        let text = segments.to_string();
        let segs = segments.0.iter().map(|n| Seg { sel: Sel::Name(n.clone()), filters: Vec::new() }).collect();
        let parts = segments.0.iter().map(|n| Segments::new([n.as_str()]).to_string()).collect();
        KeyPath { text: text.clone(), alts: vec![Alt { text, segs, parts }] }
    }
}

impl Default for KeyPath {
    /// `.`: the whole value.
    fn default() -> KeyPath {
        KeyPath { text: String::new(), alts: vec![Alt { text: String::new(), segs: Vec::new(), parts: Vec::new() }] }
    }
}

impl fmt::Display for KeyPath {
    /// As written.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl PartialEq for KeyPath {
    fn eq(&self, other: &KeyPath) -> bool {
        self.text == other.text
    }
}

impl Eq for KeyPath {}

impl Hash for KeyPath {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.text.hash(h);
    }
}

/// Pack data writes a key path as text; one that does not parse is refused where it is read (a load issue).
impl<'de> Deserialize<'de> for KeyPath {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<KeyPath, D::Error> {
        KeyPath::parse(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

/// Written as its text, so what holds one is kept in Forge's state and read back.
impl Serialize for KeyPath {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.text)
    }
}

/// A key path that names one key, as its segments (spec 10 Formats: a segment may hold dots). Written as a key path
/// (`tool."ruff.lint"`) or as a JSON pointer (`/tool/ruff.lint`); the empty path is the whole document.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Segments(Vec<String>);

impl Segments {
    /// From its segments.
    pub fn new(segments: impl IntoIterator<Item = impl Into<String>>) -> Segments {
        Segments(segments.into_iter().map(Into::into).collect())
    }

    /// Parses a key path that names one key (`tool."ruff.lint"` is `[tool, ruff.lint]`): a wildcard, a regex, a
    /// set, a filter, an alternative or an empty segment is refused.
    pub fn parse(s: &str) -> Result<Segments, String> {
        KeyPath::parse(s)?.literal().ok_or_else(|| format!("key {}: it names more than one key", s.trim()))
    }

    /// The segments.
    pub fn segments(&self) -> &[String] {
        &self.0
    }

    /// Whether it is the whole document.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// This path with one more segment.
    pub fn child(&self, segment: &str) -> Segments {
        let mut v = self.0.clone();
        v.push(segment.to_owned());
        Segments(v)
    }

    /// `other` under this path.
    pub fn join(&self, other: &Segments) -> Segments {
        Segments(self.0.iter().chain(&other.0).cloned().collect())
    }

    /// Its last segment and the path of the table holding it; `None` for the whole document.
    pub fn split_last(&self) -> Option<(&str, Segments)> {
        let (last, table) = self.0.split_last()?;
        Some((last, Segments(table.to_vec())))
    }

    /// The value at it in `doc`, through maps.
    pub fn get<'v>(&self, doc: &'v Value) -> Option<&'v Value> {
        self.0.iter().try_fold(doc, |at, k| at.as_object()?.get(k))
    }
}

impl fmt::Display for Segments {
    /// As a key path, read back by [`Segments::parse`]: joined by `.`, a segment the key-path language would not
    /// read as a plain name quoted, its `"` and `\` escaped, and the `:` of one that starts with `re:`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.iter().map(|name| written(name)).collect::<Vec<_>>().join("."))
    }
}

/// Written as a key path's text.
impl<'de> Deserialize<'de> for Segments {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Segments, D::Error> {
        Segments::parse(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

impl Serialize for Segments {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

/// One segment of a JSON pointer, escaped (RFC 6901): `~` as `~0`, `/` as `~1`.
pub fn escape(segment: &str) -> String {
    segment.replace('~', "~0").replace('/', "~1")
}

/// The value at `keys` in `doc`, a text met on the way holding for every key below it (a group's level holds for its
/// rules).
pub fn inherited(doc: &Value, keys: &[String]) -> Option<Value> {
    let mut v = doc;
    for k in keys {
        match v {
            Value::Object(o) => v = o.get(k)?,
            Value::String(_) => return Some(v.clone()),
            _ => return None,
        }
    }
    Some(v.clone())
}
