//! The one key-path language over a document read as a value (spec 04 Formats "Key path"): dot-separated segments,
//! each a name, `"a quoted.name"`, `*`, `/regex/` or `{a,b}`, with an optional `[k=v]` or `[k=*]`; `a.b|c.d` is the
//! first of these paths that is there; `.` (or the empty path) the whole value. A name met on a list reads each
//! item's, `*` on a list each item. Conditions, roles, workspaces, dependency sources, `keys` enforcements and tool
//! readers all walk documents with it.

use fancy_regex::Regex;
use serde_json::Value;

/// A value as text: a string as it is, a whole number without a fraction, a list or map as JSON.
pub fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        Value::Number(n) => match n.as_f64() {
            Some(f) if n.is_f64() && f.fract() == 0.0 && f.abs() < 1e15 => format!("{f:.0}"),
            _ => n.to_string(),
        },
        other => other.to_string(),
    }
}

/// What a segment selects.
#[derive(Debug, Clone)]
enum Sel {
    Name(String),
    Any,
    Re(Regex),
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

impl Seg {
    /// It matches keys or items it does not name (`{a,b}` names them).
    fn wild(&self) -> bool {
        matches!(self.sel, Sel::Any | Sel::Re(_)) || matches!(self.filter, Some(Filter::Index(_)))
    }
}

/// A parsed key path: its alternatives, each a list of segments.
#[derive(Debug, Clone)]
pub struct KeyPath {
    alts: Vec<Vec<Seg>>,
}

/// One value a path reaches: what its wildcards matched, the keys it went through, the value.
#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    /// What its wildcards matched, in order.
    pub caps: Vec<String>,
    /// The keys it went through.
    pub keys: Vec<String>,
    /// The value.
    pub value: Value,
}

impl KeyPath {
    /// Parses a key path.
    pub fn parse(s: &str) -> Result<KeyPath, String> {
        let s = s.trim();
        let alt = |alt: &str| match alt.trim() {
            "" | "." => Ok(Vec::new()),
            alt => split_top(alt, '.').into_iter().map(|part| seg(part).map_err(|e| format!("key {s}: {e}"))).collect(),
        };
        Ok(KeyPath { alts: split_top(s, '|').into_iter().map(alt).collect::<Result<_, _>>()? })
    }

    /// Whether its last segment is a wildcard (its matches are entries of their own).
    pub fn ends_wild(&self) -> bool {
        self.alts.iter().any(|a| a.last().is_some_and(Seg::wild))
    }

    /// Whether a segment is a wildcard (`*`, a regex, `[k=*]`): it may reach several values.
    pub fn is_wild(&self) -> bool {
        self.alts.iter().flatten().any(Seg::wild)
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
            let m = walk(doc, alt);
            if !m.is_empty() {
                return m;
            }
        }
        Vec::new()
    }
}

/// `s` split on `sep` outside quotes, braces, brackets and regexes.
fn split_top(s: &str, sep: char) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut start, mut depth) = (0, 0i32);
    let (mut quote, mut slash) = (false, false);
    let mut prev = ' ';
    for (i, c) in s.char_indices() {
        match c {
            '"' if !slash => quote = !quote,
            '/' if !quote && prev != '\\' && (slash || at_segment_start(s, i)) => slash = !slash,
            '{' | '[' if !quote && !slash => depth += 1,
            '}' | ']' if !quote && !slash => depth -= 1,
            c if c == sep && !quote && !slash && depth == 0 => {
                out.push(&s[start..i]);
                start = i + c.len_utf8();
            }
            _ => {}
        }
        prev = c;
    }
    out.push(&s[start..]);
    out
}

/// Whether a `/` at `i` opens a regex: it starts a segment.
fn at_segment_start(s: &str, i: usize) -> bool {
    i == 0 || matches!(s[..i].chars().next_back(), Some('.' | '|'))
}

fn seg(part: &str) -> Result<Seg, String> {
    let part = part.trim();
    let (body, filter) = match part.strip_suffix(']').and_then(|p| p.rsplit_once('[')) {
        Some((b, f)) if !b.ends_with('/') || b.len() == 1 => {
            let (k, v) = f.split_once('=').ok_or_else(|| format!("filter [{f}] is [key=value] or [key=*]"))?;
            let filter = if v == "*" {
                Filter::Index(k.to_owned())
            } else {
                Filter::Eq(k.to_owned(), v.trim_matches('"').to_owned())
            };
            (b, Some(filter))
        }
        _ => (part, None),
    };
    let enclosed = |open: char, close: char| body.strip_prefix(open).and_then(|b| b.strip_suffix(close));
    let sel = if body == "*" {
        Sel::Any
    } else if let Some(re) = enclosed('/', '/') {
        Sel::Re(Regex::new(re).map_err(|e| format!("/{re}/: {e}"))?)
    } else if let Some(inner) = enclosed('{', '}') {
        Sel::Set(inner.split(',').map(|n| n.trim().trim_matches('"').to_owned()).collect())
    } else if let Some(name) = enclosed('"', '"') {
        Sel::Name(name.to_owned())
    } else if body.is_empty() {
        return Err("an empty segment".into());
    } else {
        Sel::Name(body.to_owned())
    };
    Ok(Seg { sel, filter })
}

fn walk(doc: &Value, segs: &[Seg]) -> Vec<Match> {
    let mut cur = vec![Match { caps: Vec::new(), keys: Vec::new(), value: doc.clone() }];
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
    Match { caps, keys, value: v.clone() }
}

fn step(m: &Match, s: &Seg) -> Vec<Match> {
    match (&s.sel, &m.value) {
        (Sel::Name(n), Value::Object(o)) => o.get(n).map(|v| with(m, n, None, v)).into_iter().collect(),
        (Sel::Name(n), Value::Array(a)) => a.iter().filter_map(|i| i.get(n)).map(|v| with(m, n, None, v)).collect(),
        (Sel::Any, Value::Object(o)) => o.iter().map(|(k, v)| with(m, k, Some(k), v)).collect(),
        (Sel::Any, Value::Array(a)) => a
            .iter()
            .enumerate()
            .map(|(i, item)| {
                let t = if item.is_object() || item.is_array() { i.to_string() } else { text(item) };
                with(m, &t, Some(&t), item)
            })
            .collect(),
        (Sel::Re(re), Value::Object(o)) => o
            .iter()
            .filter_map(|(k, v)| {
                let c = re.captures(k).ok()??;
                Some(with(m, k, Some(c.get(1).map_or(k.as_str(), |g| g.as_str())), v))
            })
            .collect(),
        (Sel::Set(names), Value::Object(o)) => {
            names.iter().filter_map(|n| Some(with(m, n, Some(n), o.get(n)?))).collect()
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
    let items: Vec<&Value> = match &m.value {
        Value::Array(a) => a.iter().collect(),
        v => vec![v],
    };
    items.into_iter().filter(|i| i.is_object()).flat_map(|item| f.keep(&m, item)).collect()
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
                    Match { caps, keys, value: item.clone() }
                };
                values.into_iter().map(indexed).collect()
            }
        }
    }
}
/// The value at `keys` in `doc`, a text met on the way holding for every key below it (`inherit`).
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
