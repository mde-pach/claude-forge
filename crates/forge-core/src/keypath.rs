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
        Value::Number(n) => match (n.as_i64(), n.as_u64()) {
            (Some(i), _) => i.to_string(),
            (_, Some(u)) => u.to_string(),
            _ => match n.as_f64() {
                Some(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{f:.0}"),
                _ => n.to_string(),
            },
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
        let mut alts = Vec::new();
        for alt in split_top(s, '|') {
            let alt = alt.trim();
            if alt.is_empty() || alt == "." {
                alts.push(Vec::new());
                continue;
            }
            let mut segs = Vec::new();
            for part in split_top(alt, '.') {
                segs.push(seg(part).map_err(|e| format!("key {s}: {e}"))?);
            }
            alts.push(segs);
        }
        Ok(KeyPath { alts })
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
    let sel = if body == "*" {
        Sel::Any
    } else if body.len() >= 2 && body.starts_with('/') && body.ends_with('/') {
        let re = &body[1..body.len() - 1];
        Sel::Re(Regex::new(re).map_err(|e| format!("/{re}/: {e}"))?)
    } else if let Some(inner) = body.strip_prefix('{').and_then(|b| b.strip_suffix('}')) {
        Sel::Set(inner.split(',').map(|n| n.trim().trim_matches('"').to_owned()).collect())
    } else if body.len() >= 2 && body.starts_with('"') && body.ends_with('"') {
        Sel::Name(body[1..body.len() - 1].to_owned())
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
        let mut next = Vec::new();
        for m in &cur {
            for x in step(m, s) {
                filter(x, s.filter.as_ref(), &mut next);
            }
        }
        cur = next;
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
    let mut out = Vec::new();
    match (&s.sel, &m.value) {
        (Sel::Name(n), Value::Object(o)) => {
            if let Some(v) = o.get(n) {
                out.push(with(m, n, None, v));
            }
        }
        (Sel::Name(n), Value::Array(a)) => {
            for item in a {
                if let Some(v) = item.as_object().and_then(|o| o.get(n)) {
                    out.push(with(m, n, None, v));
                }
            }
        }
        (Sel::Any, Value::Object(o)) => {
            for (k, v) in o {
                out.push(with(m, k, Some(k), v));
            }
        }
        (Sel::Any, Value::Array(a)) => {
            for (i, item) in a.iter().enumerate() {
                let t = match item {
                    Value::Object(_) | Value::Array(_) => i.to_string(),
                    v => text(v),
                };
                out.push(with(m, &t, Some(&t), item));
            }
        }
        (Sel::Re(re), Value::Object(o)) => {
            for (k, v) in o {
                if let Ok(Some(c)) = re.captures(k) {
                    let cap = c.get(1).map_or(k.as_str(), |g| g.as_str());
                    out.push(with(m, k, Some(cap), v));
                }
            }
        }
        (Sel::Set(names), Value::Object(o)) => {
            for n in names {
                if let Some(v) = o.get(n) {
                    out.push(with(m, n, Some(n), v));
                }
            }
        }
        _ => {}
    }
    out
}

fn filter(m: Match, f: Option<&Filter>, out: &mut Vec<Match>) {
    let Some(f) = f else {
        out.push(m);
        return;
    };
    let items: Vec<&Value> = match &m.value {
        Value::Array(a) => a.iter().collect(),
        v => vec![v],
    };
    for item in items {
        let Some(o) = item.as_object() else { continue };
        match f {
            Filter::Eq(k, v) => {
                if o.get(k).is_some_and(|x| text(x) == *v) {
                    out.push(Match { value: item.clone(), ..m.clone() });
                }
            }
            Filter::Index(k) => {
                let values: Vec<String> = match o.get(k) {
                    Some(Value::Array(a)) => a.iter().map(text).collect(),
                    Some(v) => vec![text(v)],
                    None => vec![],
                };
                for v in values {
                    let mut caps = m.caps.clone();
                    caps.push(v.clone());
                    let mut keys = m.keys.clone();
                    if let Some(last) = keys.last_mut() {
                        last.push_str(&format!("[{k}={v}]"));
                    }
                    out.push(Match { caps, keys, value: item.clone() });
                }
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
