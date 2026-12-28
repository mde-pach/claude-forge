//! A JSON or XML report read as items (06.76): the XML document of the output, or its first JSON document that has the
//! shape of `findings.json`, or the
//! list of those its lines are, their items, and each item's fields. Paths are key paths
//! (`forge_core::keypath`): `*` takes each element of a list or each value of an object.

use forge_core::keypath::KeyPath;
use forge_packs::model::reading::{self, Field, Fields};
use serde_json::Value;

/// The fields that are one value, the first of several: a finding is at one place, of one level and one code.
const ONE: [&str; 6] = ["dir", "path", "line", "column", "level", "code"];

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

/// The XML document of `output` or its first JSON document, that has the shape of one of `items`, else the list of the
/// documents its lines are, when that has, or when `items` say which of them they are about (`*[kind=message]`): it may
/// hold none. An object without their key, when it holds no other, has none of them.
pub(super) fn document(output: &str, items: &[KeyPath]) -> Result<Value, String> {
    let shaped = |v: &Value| items.iter().any(|i| holds(v, i));
    let other = || format!("it holds no {}", items.iter().map(KeyPath::to_string).collect::<Vec<_>>().join(" nor "));
    let not_xml = match xml(output).map(forge_core::xml::parse) {
        Some(Ok(doc)) if shaped(&doc) => return Ok(doc),
        Some(Ok(_)) => Some(other()),
        Some(Err(why)) => Some(format!("it is not XML ({why})")),
        None => None,
    };
    let held = first(output, shaped, other);
    let keyed = |i: &KeyPath| i.split_at(1).is_some_and(|(first, _)| first.to_string() != "*");
    let of_lines = |i: &KeyPath| i.split_at(1).is_some_and(|(first, _)| first.to_string().starts_with("*["));
    held.or_else(|why| {
        let some = |l: &Value| l.as_array().is_some_and(|l| !l.is_empty()) && shaped(l);
        let lines = Some(each_line(output)).filter(|l| items.iter().any(of_lines) || some(l));
        lines.or_else(|| first_object(output).filter(|_| items.iter().any(keyed))).ok_or(not_xml.unwrap_or(why))
    })
}

/// The XML of `output`, without the lines before and after it: from its declaration, else from the first line that
/// starts with a `<`, to the last line that ends with a `>`.
fn xml(output: &str) -> Option<&str> {
    let start = output.find("<?xml").or_else(|| starts(output, &['<', '\u{feff}']).next())?;
    let mut xml = output[start..].trim_start_matches('\u{feff}').trim_end();
    while !xml.ends_with('>') {
        xml = xml[..xml.rfind('\n')?].trim_end();
    }
    Some(xml)
}

/// Where each line of `output` that begins with one of `opens` does.
fn starts<'o>(output: &'o str, opens: &'static [char]) -> impl Iterator<Item = usize> + 'o {
    let lines = output.split_inclusive('\n').scan(0, move |at, l| {
        let start = *at;
        *at += l.len();
        let t = l.trim_start();
        Some(t.starts_with(opens).then(|| start + (l.len() - t.len())))
    });
    lines.flatten()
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
    let starts = brace.into_iter().chain(starts(output, &['[', '{']).filter(move |i| Some(*i) != brace));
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
    Err(first_error.unwrap_or_else(|| {
        if output.trim().is_empty() { "it is empty" } else { "it holds neither JSON nor XML" }.to_owned()
    }))
}

/// The items of `doc` at each of `at`, each with the fields it has, each read after those its keys name: what the first
/// path of a field that gives any value gives, several joined with `, `, but of [`ONE`] the first.
pub(super) fn items(doc: &Value, at: &[KeyPath], fields: &[(&str, &Field)]) -> Vec<Fields> {
    reading::items(doc, "", at, |item| {
        let mut read = Fields::new();
        for (name, field) in fields {
            let mut found = item.having(&read).field(field);
            if ONE.contains(name) {
                found.truncate(1);
            }
            if !found.is_empty() {
                read.insert((*name).to_owned(), found.join(", "));
            }
        }
        read
    })
}
