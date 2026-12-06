//! A JSON report read as items (06.76): the output's first JSON document that has the shape of `json.items`, its
//! items, and each item's fields as the reader names them. Paths are keys separated by `.`; `name[]` (or `[]`
//! alone) takes each element of a list, `*` each value of an object.

use std::collections::BTreeMap;

pub use forge_packs::model::tool_reader::{FieldSpec, JsonRead, Lookup, Source};
use serde_json::Value;

/// One item's fields: each a text; a list field's values also kept apart.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Item {
    /// The fields.
    pub fields: BTreeMap<String, String>,
    /// The values of the fields that had several.
    pub lists: BTreeMap<String, Vec<String>>,
}

/// The values `path` gives from `v`.
pub fn values<'a>(v: &'a Value, path: &str) -> Vec<&'a Value> {
    let mut cur: Vec<&Value> = vec![v];
    for seg in path.split('.').filter(|s| !s.is_empty()) {
        let (key, each) = match seg.strip_suffix("[]") {
            Some(k) => (k, true),
            None => (seg, false),
        };
        let mut next: Vec<&Value> = Vec::new();
        for c in cur {
            let at: Vec<&Value> = match key {
                "" => vec![c],
                "*" => c.as_object().map(|m| m.values().collect()).unwrap_or_default(),
                k => c.get(k).into_iter().collect(),
            };
            for a in at {
                if each {
                    next.extend(a.as_array().into_iter().flatten());
                } else {
                    next.push(a);
                }
            }
        }
        cur = next;
    }
    cur
}

/// A scalar's text; `None` for null, a list or an object.
pub fn text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn holds(doc: &Value, items: &str) -> bool {
    let first = items.split('.').find(|s| !s.is_empty()).unwrap_or("");
    match first.strip_suffix("[]") {
        _ if first.is_empty() => true,
        Some("") => doc.is_array(),
        Some(k) => doc.get(k).is_some_and(Value::is_array),
        None if first == "*" => doc.is_object(),
        None => doc.get(first).is_some(),
    }
}

/// The first JSON document of `output` that has the shape of `items`: tried at the first `[` or `{`, and at each
/// line that begins with one.
pub fn document(output: &str, items: &str) -> Result<Value, String> {
    let mut starts: Vec<usize> = Vec::new();
    if let Some(i) = output.find(['[', '{']) {
        starts.push(i);
    }
    let mut at = 0;
    for l in output.split_inclusive('\n') {
        let t = l.trim_start();
        if t.starts_with(['[', '{']) {
            let i = at + (l.len() - t.len());
            if !starts.contains(&i) {
                starts.push(i);
            }
        }
        at += l.len();
    }
    let mut first_error: Option<String> = None;
    for s in starts {
        let mut de = serde_json::Deserializer::from_str(&output[s..]).into_iter::<Value>();
        match de.next() {
            Some(Ok(v)) if holds(&v, items) => return Ok(v),
            Some(Ok(_)) => {
                first_error.get_or_insert_with(|| format!("it holds no {items}"));
            }
            Some(Err(e)) => {
                first_error.get_or_insert_with(|| format!("it is not JSON ({e})"));
            }
            None => {}
        }
    }
    Err(first_error.unwrap_or_else(|| "it holds no JSON".to_owned()))
}

/// The items of `doc`, each value cleaned by `clean`; `line_of(path, needle)` is the line of a repository file
/// that first holds `needle` in quotes.
pub fn items(
    doc: &Value,
    spec: &JsonRead,
    clean: &dyn Fn(&str) -> String,
    line_of: &dyn Fn(&str, &str) -> Option<u32>,
) -> Vec<Item> {
    let ctx = Reading { doc, clean, line_of };
    let mut out = Vec::new();
    // each item with the value holding it (its path's last segment taken from there): `^<path>` fields read it
    let (outer_path, last) = spec.items.rsplit_once('.').unwrap_or(("", spec.items.as_str()));
    for outer in values(doc, outer_path) {
        for v in values(outer, last) {
            let mut item = Item::default();
            for (name, f) in &spec.fields {
                ctx.field((v, outer), name, f, &mut item);
            }
            out.push(item);
        }
    }
    out
}

/// What reading a field may consult beyond its item.
struct Reading<'a> {
    doc: &'a Value,
    clean: &'a dyn Fn(&str) -> String,
    line_of: &'a dyn Fn(&str, &str) -> Option<u32>,
}

impl Reading<'_> {
    fn field(&self, (v, outer): (&Value, &Value), name: &str, s: &FieldSpec, item: &mut Item) {
        let (doc, clean, line_of) = (self.doc, self.clean, self.line_of);
        let mut vals: Vec<String> = Vec::new();
        match &s.source {
            Source::Quoted(q) => {
                if let (Some(p), Some(needle)) = (item.fields.get("path"), item.fields.get(q))
                    && !needle.is_empty()
                    && let Some(n) = line_of(p, needle)
                {
                    vals.push(n.to_string());
                }
            }
            Source::Lookup(l) => {
                let want = item.fields.get(&l.is).cloned().unwrap_or_default();
                if let Some(e) = values(doc, &l.list)
                    .into_iter()
                    .find(|e| e.get(&l.by).and_then(text).as_deref() == Some(want.as_str()))
                {
                    vals.extend(e.get(&l.take).and_then(text));
                }
            }
            Source::At(paths) => {
                for p in paths {
                    let (from, p) = match p.strip_prefix('^') {
                        Some(rest) => (outer, rest),
                        None => (v, p.as_str()),
                    };
                    vals = values(from, p).into_iter().filter_map(text).map(|t| clean(&t)).collect();
                    if !vals.is_empty() {
                        break;
                    }
                }
            }
        }
        if let Some(other) = &s.except
            && vals.len() == 1
            && item.fields.get(other) == Some(&vals[0])
        {
            vals.clear();
        }
        if vals.is_empty() {
            return;
        }
        let joined = vals.join(s.join.as_deref().unwrap_or(", "));
        if vals.len() > 1 || s.join.is_some() {
            item.lists.insert(name.to_owned(), vals);
        }
        item.fields.insert(name.to_owned(), joined);
    }
}
