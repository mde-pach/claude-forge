//! A JSON or XML report read as items (06.76): the XML document the output is, or its first JSON document that has the shape of `findings.json`, or the
//! list of those its lines are, their items, and each item's fields. Paths are key paths
//! (`forge_core::keypath`): `*` takes each element of a list or each value of an object.

use forge_core::keypath::KeyPath;
use forge_packs::model::reading::{self, CODE, Field, Fields, Item};
use indexmap::IndexMap;
use serde_json::Value;

/// The fields that say where a finding is: one place, the first of several values.
const PLACE: [&str; 3] = ["path", "line", "column"];

/// Whether `doc` has the shape of `items`: its first segment holds (`*`: the document is a list or an object).
fn holds(doc: &Value, items: &KeyPath) -> bool {
    match items.split_at(1) {
        None => !items.matches(doc).is_empty(),
        Some((first, _)) if first.to_string() == "*" => doc.is_array() || doc.is_object(),
        Some((first, _)) => !first.matches(doc).is_empty(),
    }
}

/// The first JSON object of `output`.
pub fn first_object(output: &str) -> Option<Value> {
    first(output, Value::is_object, String::new).ok()
}

/// The XML document `output` is, else its first JSON document that has the shape of one of `items`, else the list of the documents its lines
/// are, when that has, or when `items` say which of them they are about (`*[kind=message]`): it may hold none. An object
/// without their key, when it holds no other, has none of them.
pub(super) fn document(output: &str, items: &[KeyPath]) -> Result<Value, String> {
    let xml = output.trim_start().starts_with('<').then(|| forge_core::xml::parse(output.trim_start()));
    let not_xml = match xml {
        Some(Ok(doc)) => return Ok(doc),
        Some(Err(why)) => Some(format!("it is not XML ({why})")),
        None => None,
    };
    let named = || items.iter().map(KeyPath::to_string).collect::<Vec<_>>().join(" nor ");
    let shaped = |v: &Value| items.iter().any(|i| holds(v, i));
    let held = first(output, shaped, || format!("it holds no {}", named()));
    let keyed = |i: &KeyPath| i.split_at(1).is_some_and(|(first, _)| first.to_string() != "*");
    let of_lines = |i: &KeyPath| i.split_at(1).is_some_and(|(first, _)| first.to_string().starts_with("*["));
    held.or_else(|why| {
        let some = |l: &Value| l.as_array().is_some_and(|l| !l.is_empty()) && shaped(l);
        let lines = Some(each_line(output)).filter(|l| items.iter().any(of_lines) || some(l));
        lines.or_else(|| first_object(output).filter(|_| items.iter().any(keyed))).ok_or(not_xml.unwrap_or(why))
    })
}

/// The JSON documents of `output`'s lines, as a list; a line that is none is left out.
fn each_line(output: &str) -> Value {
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
pub(super) fn items(doc: &Value, at: &[KeyPath], fields: &IndexMap<String, Field>) -> Vec<Fields> {
    let field = |item: &Item<'_>, (name, at): (&str, &Field)| {
        let mut found = item.field(at);
        if PLACE.contains(&name) {
            found.truncate(1);
        }
        (!found.is_empty()).then(|| (name.to_owned(), found.join(", ")))
    };
    reading::items(doc, "", at, |item| {
        // the keys of the others may name it
        let code = fields.get(CODE).and_then(|at| field(item, (CODE, at)));
        let item = &Item { code: code.as_ref().map(|(_, code)| code.as_str()), ..*item };
        fields.iter().filter_map(|(name, at)| field(item, (name, at))).collect()
    })
}
