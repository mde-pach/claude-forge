//! The one key-path language over a document read as a value (spec 04 Formats "Key path"): dot-separated segments,
//! each a name, `"a quoted.name"`, `*`, `"re:<regex>"` or `{a,b}`, with an optional `[k=v]` or `[k=*]`; `a.b|c.d` is
//! the first of these paths that is there; `.` (or the empty path) the whole value. A name met on a list reads each
//! item's, `*` on a list each item. Conditions, roles, workspaces, dependency sources, `settings` enforcements and tool
//! readers all walk documents with it.
//!
//! [`Segments`] is its literal counterpart (spec 10 Formats): a key path that names one key, as the list of its
//! segments, never a dotted string. It is what Forge writes at (tables, settings entries, setup steps) and the
//! JSON pointer of a key (RFC 6901) is its other written form.

use crate::pattern::{Pattern, RE};
use std::borrow::Cow;
use std::fmt;
use std::hash::{Hash, Hasher};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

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
    Re(Pattern),
    Set(Vec<String>),
}

/// A segment's filter.
#[derive(Debug, Clone)]
enum Filter {
    /// The maps whose key is this value (`[k=v]`).
    Eq(String, String),
    /// A list of maps indexed by a key: one match per value of it (`[k=*]`).
    Index(String),
}

#[derive(Debug, Clone)]
struct Seg {
    sel: Sel,
    filter: Option<Filter>,
}

/// Whether `text` is `{name}`.
fn is_hole(text: &str, name: &str) -> bool {
    text.strip_prefix('{').and_then(|t| t.strip_suffix('}')) == Some(name)
}

impl Seg {
    /// Whether `{name}` stands in it for a value.
    fn names(&self, name: &str) -> bool {
        let filtered = matches!(&self.filter, Some(Filter::Eq(_, v)) if is_hole(v, name));
        filtered || matches!(&self.sel, Sel::Set(names) if names.iter().eq([name]))
    }

    /// It matches keys or items it does not name (`{a,b}` names them).
    fn wild(&self) -> bool {
        matches!(self.sel, Sel::Any | Sel::Re(_)) || matches!(self.filter, Some(Filter::Index(_)))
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

/// One value a path reaches: what its wildcards matched, the keys it went through, the value.
#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    /// What its wildcards matched, in order.
    pub caps: Vec<String>,
    /// The keys it went through.
    pub keys: Vec<String>,
    /// The last key of a map a `*`, a regex (its first group, when it has one) or a set of names matched: what the
    /// value is found under, where the document says it by a key.
    pub key: Option<String>,
    /// Where it is in the document: the keys and list indices from its root.
    pub place: Segments,
    /// The value.
    pub value: Value,
}

impl Match {
    /// The whole of `doc`.
    fn whole(doc: &Value) -> Match {
        Match { caps: Vec::new(), keys: Vec::new(), key: None, place: Segments::default(), value: doc.clone() }
    }

    /// The keys it went through, written as a key path.
    pub fn path(&self) -> String {
        Segments::new(&self.keys).to_string()
    }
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
            .map(|s| match (&s.sel, &s.filter) {
                (Sel::Name(n), None) => Some(n.clone()),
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

    /// Whether `{name}` stands in it for a value: that of a filter (`[id={code}]`), or a whole segment.
    pub fn names(&self, name: &str) -> bool {
        self.alts.iter().flat_map(|a| &a.segs).any(|s| s.names(name))
    }

    /// The path with `value` where `{name}` stands for it.
    pub fn given(&self, name: &str, value: &str) -> Cow<'_, KeyPath> {
        if !self.names(name) {
            return Cow::Borrowed(self);
        }
        let mut path = self.clone();
        for seg in path.alts.iter_mut().flat_map(|a| &mut a.segs).filter(|s| s.names(name)) {
            match &mut seg.filter {
                Some(Filter::Eq(_, v)) if is_hole(v, name) => value.clone_into(v),
                _ => seg.sel = Sel::Name(value.to_owned()),
            }
        }
        Cow::Owned(path)
    }

    /// How many of its matches' `caps` it can fill: its wildcards, name sets among them.
    pub fn captures(&self) -> usize {
        let one = |s: &Seg| {
            usize::from(!matches!(s.sel, Sel::Name(_))) + usize::from(matches!(s.filter, Some(Filter::Index(_))))
        };
        self.alts.iter().map(|a| a.segs.iter().map(one).sum()).max().unwrap_or(0)
    }

    /// The value it reaches in `doc`, as one: a wildcard path gives the list of what it reached, any other the
    /// first value reached.
    pub fn value(&self, doc: &Value) -> Option<Value> {
        let mut m = self.matches(doc).into_iter().map(|m| m.value);
        if self.is_wild() { Some(Value::Array(m.collect())) } else { m.next() }
    }

    /// The values it reaches in `doc`: those of its first alternative that reaches any.
    pub fn matches(&self, doc: &Value) -> Vec<Match> {
        for alt in &self.alts {
            let m = walk(doc, &alt.segs);
            if !m.is_empty() {
                return m;
            }
        }
        Vec::new()
    }
}

impl From<&Segments> for KeyPath {
    /// The path naming exactly `segments`' key.
    fn from(segments: &Segments) -> KeyPath {
        let text = segments.to_string();
        let segs = segments.0.iter().map(|n| Seg { sel: Sel::Name(n.clone()), filter: None }).collect();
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
        for (i, s) in self.0.iter().enumerate() {
            if i > 0 {
                f.write_str(".")?;
            }
            if needs_quotes(s) {
                let escaped = s.replace('\\', "\\\\").replace('"', "\\\"");
                match escaped.strip_prefix(RE) {
                    Some(rest) => write!(f, "\"re\\:{rest}\"")?,
                    None => write!(f, "\"{escaped}\"")?,
                }
            } else {
                f.write_str(s)?;
            }
        }
        Ok(())
    }
}

/// Whether a name must be quoted to be read as itself: it is empty, has space at an end (segments are trimmed), starts
/// with `re:`, or holds a character the language gives a meaning (spec 04 Formats "Key path").
fn needs_quotes(name: &str) -> bool {
    name.is_empty()
        || name.trim() != name
        || name.starts_with(RE)
        || name.chars().any(|c| matches!(c, '.' | '|' | '*' | '"' | '[' | ']' | '{' | '}' | ',' | '=' | '\\'))
}

/// The paths a key path of several alternatives is (`a.b|c`), as written.
pub fn alternatives_of(path: &str) -> Vec<&str> {
    split_top(path, '|')
}

/// The names of a key path that names one key, for a text whose names are templates: `rules."{plugin}/{name}"` is
/// `rules` and `{plugin}/{name}`. A name with a character the language gives a meaning, its braces aside, is quoted.
pub fn names_of(path: &str) -> Result<Vec<String>, String> {
    let name = |part: &str| {
        let part = part.trim();
        if part.starts_with('"') {
            return match quoted(part).map_err(|e| format!("key {path}: {e}"))? {
                Sel::Name(name) => Ok(name),
                _ => Err(format!("key {path}: {part} is not a name")),
            };
        }
        if needs_quotes(&part.replace(['{', '}'], "")) {
            return Err(format!("key {path}: write the name {part:?} in quotes"));
        }
        Ok(part.to_owned())
    };
    split_top(path, '.').into_iter().map(name).collect()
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

/// `s` split on `sep` outside quotes (where `\` escapes the next character), braces and brackets.
fn split_top(s: &str, sep: char) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut start, mut depth) = (0, 0i32);
    let (mut quote, mut escaped) = (false, false);
    for (i, c) in s.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quote => escaped = true,
            '"' => quote = !quote,
            '{' | '[' if !quote => depth += 1,
            '}' | ']' if !quote => depth -= 1,
            c if c == sep && !quote && depth == 0 => {
                out.push(&s[start..i]);
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    out.push(&s[start..]);
    out
}

fn seg(part: &str) -> Result<Seg, String> {
    let part = part.trim();
    let (body, filter) = match part.strip_suffix(']').and_then(|p| p.rsplit_once('[')) {
        Some((b, f)) => {
            let (k, v) = f.split_once('=').ok_or_else(|| format!("filter [{f}] is [key=value] or [key=*]"))?;
            let filter = if v == "*" {
                Filter::Index(k.to_owned())
            } else {
                Filter::Eq(k.to_owned(), v.trim_matches('"').to_owned())
            };
            (b, Some(filter))
        }
        None => (part, None),
    };
    let sel = if body == "*" {
        Sel::Any
    } else if let Some(inner) = body.strip_prefix('{').and_then(|b| b.strip_suffix('}')) {
        Sel::Set(inner.split(',').map(|n| n.trim().trim_matches('"').to_owned()).collect())
    } else if body.starts_with('"') {
        quoted(body)?
    } else if body.is_empty() {
        return Err("an empty segment".into());
    } else if body.starts_with(RE) {
        return Err(format!("write the regular expression {body} in quotes"));
    } else {
        Sel::Name(body.to_owned())
    };
    Ok(Seg { sel, filter })
}

/// What a segment in quotes selects: the keys a regular expression matches (`"re:<regex>"`, its own escapes kept),
/// else the one it names.
fn quoted(body: &str) -> Result<Sel, String> {
    let inner = body.strip_prefix('"').and_then(|b| b.strip_suffix('"'));
    match inner.and_then(Pattern::after_re) {
        Some(re) => re.map(Sel::Re).map_err(|e| e.to_string()),
        None => unquote(body).map(Sel::Name).ok_or_else(|| format!("{body} is not one quoted name")),
    }
}

/// A quoted name's text: `"…"` whole, `\"`, `\\` and `\:` read as `"`, `\` and `:`; `None` when `quoted` is not one
/// quoted name.
fn unquote(quoted: &str) -> Option<String> {
    let mut chars = quoted.strip_prefix('"')?.chars();
    let mut out = String::new();
    loop {
        match chars.next()? {
            '"' => return chars.next().is_none().then_some(out),
            '\\' => match chars.next()? {
                c @ ('"' | '\\' | ':') => out.push(c),
                _ => return None,
            },
            c => out.push(c),
        }
    }
}

fn walk(doc: &Value, segs: &[Seg]) -> Vec<Match> {
    let mut cur = vec![Match::whole(doc)];
    for s in segs {
        cur = cur.iter().flat_map(|m| step(m, s)).flat_map(|x| filter(x, s.filter.as_ref())).collect();
    }
    cur
}

fn with(m: &Match, key: &str, cap: Option<&str>, v: &Value) -> Match {
    let mut caps = m.caps.clone();
    if let Some(c) = cap {
        caps.push(c.to_owned());
    }
    let mut keys = m.keys.clone();
    keys.push(key.to_owned());
    Match { caps, keys, key: m.key.clone(), place: m.place.child(key), value: v.clone() }
}

/// `m` at the key `key` of its map, which a wildcard matched as `cap`.
fn found_under(m: &Match, key: &str, cap: &str, v: &Value) -> Match {
    Match { key: Some(cap.to_owned()), ..with(m, key, Some(cap), v) }
}

/// `m` at the item `i` of its list.
fn item(m: Match, i: usize) -> Match {
    Match { place: m.place.child(&i.to_string()), ..m }
}

fn step(m: &Match, s: &Seg) -> Vec<Match> {
    match (&s.sel, &m.value) {
        (Sel::Name(n), Value::Object(o)) => o.get(n).map(|v| with(m, n, None, v)).into_iter().collect(),
        (Sel::Name(n), Value::Array(a)) => {
            let named = |(i, x): (usize, &Value)| Some(with(&item(m.clone(), i), n, None, x.get(n)?));
            a.iter().enumerate().filter_map(named).collect()
        }
        (Sel::Any, Value::Object(o)) => o.iter().map(|(k, v)| found_under(m, k, k, v)).collect(),
        (Sel::Any, Value::Array(a)) => a
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let t = if v.is_object() || v.is_array() { i.to_string() } else { text(v) };
                Match { place: m.place.child(&i.to_string()), ..with(m, &t, Some(&t), v) }
            })
            .collect(),
        (Sel::Re(re), Value::Object(o)) => o
            .iter()
            .filter_map(|(k, v)| {
                let c = re.captures(k)?;
                Some(found_under(m, k, c.get(1).map_or(k.as_str(), |g| g.as_str()), v))
            })
            .collect(),
        (Sel::Set(names), Value::Object(o)) => {
            names.iter().filter_map(|n| Some(found_under(m, n, n, o.get(n)?))).collect()
        }
        _ => Vec::new(),
    }
}

/// The matches `m` gives through a filter: itself without one, else those of its maps (it, or its items) the
/// filter keeps.
fn filter(m: Match, f: Option<&Filter>) -> Vec<Match> {
    let Some(f) = f else {
        return vec![m];
    };
    match &m.value {
        Value::Array(a) => {
            let maps = a.iter().enumerate().filter(|(_, v)| v.is_object());
            maps.flat_map(|(i, v)| f.keep(&item(m.clone(), i), v)).collect()
        }
        v if v.is_object() => f.keep(&m, v),
        _ => Vec::new(),
    }
}

impl Filter {
    /// The matches the map `item`, reached by `m`, gives.
    fn keep(&self, m: &Match, item: &Value) -> Vec<Match> {
        match self {
            Filter::Eq(k, v) => {
                let hit = item.get(k).is_some_and(|x| text(x) == *v);
                hit.then(|| Match { value: item.clone(), ..m.clone() }).into_iter().collect()
            }
            Filter::Index(k) => {
                let values: Vec<String> = match item.get(k) {
                    Some(Value::Array(a)) => a.iter().map(text).collect(),
                    Some(v) => vec![text(v)],
                    None => vec![],
                };
                let indexed = |v: String| {
                    let mut keys = m.keys.clone();
                    if let Some(last) = keys.last_mut() {
                        last.push_str(&format!("[{k}={v}]"));
                    }
                    let mut caps = m.caps.clone();
                    caps.push(v);
                    Match { caps, keys, value: item.clone(), ..m.clone() }
                };
                values.into_iter().map(indexed).collect()
            }
        }
    }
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
