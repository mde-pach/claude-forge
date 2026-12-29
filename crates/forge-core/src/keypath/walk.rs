//! What a key path reaches in a document.

use serde_json::Value;

use super::{Filter, Seg, Segments, Sel, text};

/// One value a path reaches: what its wildcards matched, the keys it went through, the value.
#[derive(Debug, Clone, PartialEq)]
pub struct Match<'v> {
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
    pub value: &'v Value,
}

impl Match<'_> {
    /// The keys it went through, written as a key path.
    pub fn path(&self) -> String {
        Segments::new(&self.keys).to_string()
    }
}

/// Whether `segs` reach the text `value` in `doc`.
fn reaches(doc: &Value, segs: &[Seg], value: &str) -> bool {
    match (segs, doc) {
        ([], Value::String(s)) => s == value,
        ([], _) => text(doc) == value,
        ([Seg { sel: Sel::Name(name), filters }, rest @ ..], Value::Object(o)) if filters.is_empty() => {
            o.get(name).is_some_and(|v| reaches(v, rest, value))
        }
        _ => walk(doc, segs).iter().any(|m| text(m.value) == value),
    }
}

/// What `segs` reach in `doc`.
pub(super) fn walk<'v>(doc: &'v Value, segs: &[Seg]) -> Vec<Match<'v>> {
    let mut cur = vec![Match { caps: Vec::new(), keys: Vec::new(), key: None, place: Segments::default(), value: doc }];
    for s in segs {
        cur = cur.iter().flat_map(|m| step(m, s)).collect();
        for f in &s.filters {
            cur = cur.into_iter().flat_map(|m| f.of(m)).collect();
        }
    }
    cur
}

fn with<'v>(m: &Match<'_>, key: &str, cap: Option<&str>, value: &'v Value) -> Match<'v> {
    let mut caps = m.caps.clone();
    if let Some(c) = cap {
        caps.push(c.to_owned());
    }
    let mut keys = m.keys.clone();
    keys.push(key.to_owned());
    Match { caps, keys, key: m.key.clone(), place: m.place.child(key), value }
}

/// `m` at the key `key` of its map, which a wildcard matched as `cap`.
fn found_under<'v>(m: &Match<'_>, key: &str, cap: &str, v: &'v Value) -> Match<'v> {
    Match { key: Some(cap.to_owned()), ..with(m, key, Some(cap), v) }
}

/// `m` at the item `value` of its list, the one at `i`.
fn item<'v>(m: &Match<'_>, i: usize, value: &'v Value) -> Match<'v> {
    let (caps, keys, key) = (m.caps.clone(), m.keys.clone(), m.key.clone());
    Match { caps, keys, key, place: m.place.child(&i.to_string()), value }
}

fn step<'v>(m: &Match<'v>, s: &Seg) -> Vec<Match<'v>> {
    // of a long list, only what the filters keep is made a match
    let kept = |v: &Value| !v.is_object() || s.filters.iter().all(|f| f.holds(v));
    match (&s.sel, m.value) {
        (Sel::Itself, _) => vec![m.clone()],
        (Sel::Below, _) => {
            let mut out = Vec::new();
            below(m.clone(), &mut out);
            out
        }
        (Sel::Name(n), Value::Object(o)) => o.get(n).map(|v| with(m, n, None, v)).into_iter().collect(),
        (Sel::Name(n), Value::Array(a)) => {
            if let Ok(i) = n.parse::<usize>() {
                return a.get(i).map(|x| with(m, n, None, x)).into_iter().collect();
            }
            a.iter().enumerate().filter_map(|(i, x)| Some(with(&item(m, i, x), n, None, x.get(n)?))).collect()
        }
        (Sel::Any, Value::Object(o)) => {
            o.iter().filter(|(_, v)| kept(v)).map(|(k, v)| found_under(m, k, k, v)).collect()
        }
        (Sel::Any, Value::Array(a)) => a
            .iter()
            .enumerate()
            .filter(|(_, v)| kept(v))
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

/// `m`, when it is a map, and every map below it, in the document's order.
fn below<'v>(m: Match<'v>, out: &mut Vec<Match<'v>>) {
    match m.value {
        Value::Object(o) => {
            let held: Vec<_> = o.iter().map(|(k, v)| with(&m, k, None, v)).collect();
            out.push(m);
            held.into_iter().for_each(|m| below(m, out));
        }
        Value::Array(a) => a.iter().enumerate().for_each(|(i, v)| below(with(&m, &i.to_string(), None, v), out)),
        _ => {}
    }
}

impl Filter {
    /// The matches `m` gives through it: those of its maps (it, or its items) that it keeps.
    fn of<'v>(&self, m: Match<'v>) -> Vec<Match<'v>> {
        match m.value {
            Value::Array(a) => {
                let maps = a.iter().enumerate().filter(|(_, v)| v.is_object());
                maps.flat_map(|(i, v)| self.keep(item(&m, i, v))).collect()
            }
            Value::Object(_) => self.keep(m),
            _ => Vec::new(),
        }
    }

    /// Whether the map `v` is one it keeps.
    fn holds(&self, v: &Value) -> bool {
        match self {
            Filter::Is { key, value, not } => key.alts.iter().any(|alt| reaches(v, &alt.segs, value)) != *not,
            Filter::Index(_) => true,
        }
    }

    /// The matches the map `m` gives.
    fn keep<'v>(&self, m: Match<'v>) -> Vec<Match<'v>> {
        match self {
            Filter::Is { .. } => self.holds(m.value).then_some(m).into_iter().collect(),
            Filter::Index(k) => {
                let values: Vec<String> = match m.value.get(k) {
                    Some(Value::Array(a)) => a.iter().map(text).collect(),
                    Some(v) => vec![text(v)],
                    None => vec![],
                };
                let indexed = |v: String| {
                    let mut m = m.clone();
                    if let Some(last) = m.keys.last_mut() {
                        last.push_str(&format!("[{k}={v}]"));
                    }
                    m.caps.push(v);
                    m
                };
                values.into_iter().map(indexed).collect()
            }
        }
    }
}
