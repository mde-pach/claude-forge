//! A JSON report read as items (06.76): the output's first JSON document that has the shape of `findings.json`, or the
//! documents of its lines (`findings.json_lines`), their items, and each item's fields. Paths are key paths
//! (`forge_core::keypath`): `*` takes each element of a list or each value of an object.

use forge_core::keypath::KeyPath;
use forge_packs::model::reading::{FieldPath, Fields, Item};
use indexmap::IndexMap;
use serde_json::Value;

/// The fields that say where a finding is: one place, the first of several values.
const PLACE: [&str; 3] = ["path", "line", "column"];

/// The values `path` gives from `v`.
fn values(v: &Value, path: &KeyPath) -> Vec<Value> {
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

/// The first JSON document of `output` that has the shape of one of `items`; an object without their key, when it holds
/// no other, has none of them.
pub(super) fn document(output: &str, items: &[KeyPath]) -> Result<Value, String> {
    let named = || items.iter().map(KeyPath::to_string).collect::<Vec<_>>().join(" nor ");
    let held = first(output, |v| items.iter().any(|i| holds(v, i)), || format!("it holds no {}", named()));
    let keyed = |i: &KeyPath| i.split_at(1).is_some_and(|(first, _)| first.to_string() != "*");
    held.or_else(|why| first_object(output).filter(|_| items.iter().any(keyed)).ok_or(why))
}

/// The JSON documents of `output`'s lines, as a list; a line that is none is left out.
pub(super) fn each_line(output: &str) -> Value {
    output.lines().filter(|l| l.starts_with(['[', '{'])).filter_map(|l| serde_json::from_str::<Value>(l).ok()).collect()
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

/// The items of `doc` at each of `at`, each with the fields it has: what the first path of a field that gives any
/// value gives, several joined with `, `, but of [`PLACE`] the first.
pub(super) fn items(doc: &Value, at: &[KeyPath], fields: &IndexMap<String, Vec<FieldPath>>) -> Vec<Fields> {
    let field = |item: &Item<'_>, (name, paths): (&String, &Vec<FieldPath>)| {
        let mut found = item.field(paths);
        if PLACE.contains(&name.as_str()) {
            found.truncate(1);
        }
        (!found.is_empty()).then(|| (name.clone(), found.join(", ")))
    };
    let mut out = Vec::new();
    for path in at {
        // each item with the value holding it (its path's last segment taken from there): `^<path>` fields read it
        let (outer_path, last) = split_holder(doc, path);
        for outer in outer_path.matches(doc) {
            for item in last.matches(&outer.value) {
                let key = item.key.as_ref().or(outer.key.as_ref()).map(String::as_str);
                let item = Item { value: &item.value, holder: &outer.value, key };
                out.push(fields.iter().filter_map(|f| field(&item, f)).collect());
            }
        }
    }
    out
}
