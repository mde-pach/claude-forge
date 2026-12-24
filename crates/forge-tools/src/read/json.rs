//! A JSON report read as items (06.76): the output's first JSON document that has the shape of `json.items`, its
//! items, and each item's fields as the reader names them. Paths are key paths (`forge_core::keypath`): `*` takes
//! each element of a list or each value of an object.

use std::collections::BTreeMap;

use forge_core::keypath::{KeyPath, scalar};
pub use forge_packs::model::tool_reader::{FieldPath, FieldSpec, JsonRead, Lookup, Source};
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
pub fn values(v: &Value, path: &KeyPath) -> Vec<Value> {
    path.matches(v).into_iter().map(|m| m.value).collect()
}

/// Whether `doc` has the shape of `items`: its first segment holds (`*`: the document is a list or an object).
fn holds(doc: &Value, items: &KeyPath) -> bool {
    match items.split_at(1) {
        None => !values(doc, items).is_empty(),
        Some((first, _)) if first.to_string() == "*" => doc.is_array() || doc.is_object(),
        Some((first, _)) => !values(doc, &first).is_empty(),
    }
}

/// `items` split where the item's holder is: the longest leading part of the path whose values in `doc` are not
/// lists, and the rest (ESLint's `*.messages.*`: each file's result, then `messages.*`); the whole document holds
/// the items of a path of several alternatives.
fn split_holder(doc: &Value, items: &KeyPath) -> (KeyPath, KeyPath) {
    let depth = items.depth().unwrap_or_default();
    (1..depth)
        .rev()
        .filter_map(|n| items.split_at(n))
        .find(|(outer, _)| values(doc, outer).iter().all(|v| !v.is_array()))
        .unwrap_or_else(|| (KeyPath::default(), items.clone()))
}

/// The first JSON object of `output`.
pub fn first_object(output: &str) -> Option<Value> {
    first(output, Value::is_object, String::new).ok()
}

/// The first JSON document of `output` that has the shape of `items`.
pub fn document(output: &str, items: &KeyPath) -> Result<Value, String> {
    first(output, |v| holds(v, items), || format!("it holds no {items}"))
}

/// The first JSON document of `output` that is `wanted`, else why there is none (`other`: only others): tried at the
/// first `[` or `{`, and at each line that begins with one.
fn first(output: &str, wanted: impl Fn(&Value) -> bool, other: impl Fn() -> String) -> Result<Value, String> {
    // the line starts are found only when the first start does not hold the document
    let brace = output.find(['[', '{']);
    let lines = output.split_inclusive('\n').scan(0, |at, l| {
        let start = *at;
        *at += l.len();
        let t = l.trim_start();
        Some(t.starts_with(['[', '{']).then(|| start + (l.len() - t.len())))
    });
    let starts = brace.into_iter().chain(lines.flatten().filter(move |i| Some(*i) != brace));
    let mut first_error: Option<String> = None;
    for s in starts {
        let mut de = serde_json::Deserializer::from_str(&output[s..]).into_iter::<Value>();
        match de.next() {
            Some(Ok(v)) if wanted(&v) => return Ok(v),
            Some(Ok(_)) => {
                first_error.get_or_insert_with(&other);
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
    let (outer_path, last) = split_holder(doc, &spec.items);
    for outer in &values(doc, &outer_path) {
        for v in &values(outer, &last) {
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
    fn field(&self, at: (&Value, &Value), name: &str, s: &FieldSpec, item: &mut Item) {
        let mut vals = self.source(at, s, item);
        // one value equal to the `except` field's is none
        if s.except.as_ref().is_some_and(|other| vals.len() == 1 && item.fields.get(other) == Some(&vals[0])) {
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

    /// The values a field's source gives for an item `v` (held by `outer`).
    fn source(&self, (v, outer): (&Value, &Value), s: &FieldSpec, item: &Item) -> Vec<String> {
        match &s.source {
            Source::Quoted(q) => {
                let needle = item.fields.get(q).filter(|n| !n.is_empty());
                let line = item.fields.get("path").zip(needle).and_then(|(p, n)| (self.line_of)(p, n));
                line.map(|n| n.to_string()).into_iter().collect()
            }
            Source::Lookup(l) => {
                let want = item.fields.get(&l.is).cloned().unwrap_or_default();
                let mut entries = values(self.doc, &l.list).into_iter();
                let entry = entries.find(|e| e.get(&l.by).and_then(scalar).as_deref() == Some(want.as_str()));
                entry.and_then(|e| e.get(&l.take).and_then(scalar)).into_iter().collect()
            }
            Source::At(paths) => {
                let at = |p: &FieldPath| -> Vec<String> {
                    let from = if p.in_holder { outer } else { v };
                    values(from, &p.path).iter().filter_map(scalar).map(|t| (self.clean)(&t)).collect()
                };
                paths.iter().map(at).find(|vals| !vals.is_empty()).unwrap_or_default()
            }
        }
    }
}
