//! TOML read as JSON values, so every configuration format is navigated the same way; and the one walk of a TOML
//! document being edited (`toml_edit`, comments and layout kept) to the table at a key path.

use serde_json::{Map, Value};
use toml_edit::{Document, DocumentMut, Item, Table, TableLike};

use crate::keypath::Segments;

/// The table at `path` under `table`, a table or an inline one (TOML: `project = { name = "x" }` is the table
/// `project`); `None` when a key on the way is absent or not a table.
pub fn table<'t>(table: &'t dyn TableLike, path: &Segments) -> Option<&'t dyn TableLike> {
    path.segments().iter().try_fold(table, |at, k| at.get(k)?.as_table_like())
}

/// The table at `path` under `table`, each missing one created (implicit: no header of its own until it holds a
/// key; inline inside an inline table); `None` when a key on the way is not a table.
pub fn table_mut<'t>(table: &'t mut dyn TableLike, path: &Segments) -> Option<&'t mut dyn TableLike> {
    let mut at = table;
    for k in path.segments() {
        if !at.contains_key(k) {
            let mut t = Table::new();
            t.set_implicit(true);
            at.insert(k, Item::Table(t));
        }
        at = at.get_mut(k)?.as_table_like_mut()?;
    }
    Some(at)
}

/// The line (from 1) of the key at `path` in `text`, or of the item at index `item` of the list there; `None` when
/// it is not there or the text does not parse.
pub fn line_of(text: &str, path: &Segments, item: Option<usize>) -> Option<u32> {
    let (last, parent) = path.split_last()?;
    let doc = Document::parse(text).ok()?;
    let (key, value) = table(doc.as_table(), &parent)?.get_key_value(last)?;
    let span = match item {
        Some(i) => value.as_array()?.get(i)?.span(),
        None => key.span(),
    };
    Some(crate::lines::at_offset(text, span?.start))
}

/// A JSON value as a TOML value; `None` for `null`, which TOML lacks.
pub fn value_of(v: &Value) -> Option<toml_edit::Value> {
    serde::Serialize::serialize(v, toml_edit::ser::ValueSerializer::new()).ok()
}

/// `doc`, parsed from `original` and edited, as text: with the line endings of `original`, which `toml_edit` drops.
pub fn rendered(doc: &DocumentMut, original: &str) -> String {
    crate::lines::with_endings_of(original, doc.to_string())
}

/// Adds to `table` the keys of `keys` it lacks, deeply: a table both have is gone through, any other key it has is left
/// as it is. The keys added, each with its value: of a missing table, the table's. A null, which TOML lacks, is none.
pub fn add_missing(table: &mut dyn TableLike, keys: &Map<String, Value>) -> Vec<(Segments, Value)> {
    let mut added = Vec::new();
    for (k, v) in keys {
        if let (Some(child), Value::Object(m)) = (table.get_mut(k).and_then(Item::as_table_like_mut), v) {
            let under = Segments::new([k]);
            added.extend(add_missing(child, m).into_iter().map(|(key, v)| (under.join(&key), v)));
            continue;
        }
        if table.contains_key(k) {
            continue;
        }
        let item = match v {
            Value::Object(m) => {
                let mut child = Table::new();
                add_missing(&mut child, m);
                Item::Table(child)
            }
            v => match value_of(v) {
                Some(x) => Item::Value(x),
                None => continue,
            },
        };
        table.insert(k, item);
        added.push((Segments::new([k]), v.clone()));
    }
    added
}

/// Sets `key` of `table` to `new`: left as it is written when it has that value; the comments around it kept.
pub fn set(table: &mut dyn TableLike, key: &str, mut new: toml_edit::Value) {
    let Some(item) = table.get_mut(key) else {
        table.insert(key, Item::Value(new));
        return;
    };
    if let Some(old) = item.as_value() {
        if old.to_string().trim() == new.to_string().trim() {
            return;
        }
        *new.decor_mut() = old.decor().clone();
    }
    *item = Item::Value(new);
}

/// A text that is not TOML.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct TomlError {
    /// The parser's message.
    pub message: String,
    /// The byte range of the problem, when known.
    pub span: Option<std::ops::Range<usize>>,
}

/// Parses a TOML document into a JSON object (datetimes become their text).
pub fn parse(text: &str) -> Result<Value, TomlError> {
    let table: toml::Table =
        toml::from_str(text).map_err(|e| TomlError { message: e.message().to_owned(), span: e.span() })?;
    Ok(to_json(toml::Value::Table(table)))
}

/// A TOML value as JSON (a non-finite float becomes null).
pub fn to_json(v: toml::Value) -> Value {
    match v {
        toml::Value::String(s) => Value::String(s),
        toml::Value::Integer(i) => Value::from(i),
        toml::Value::Float(f) => serde_json::Number::from_f64(f).map_or(Value::Null, Value::Number),
        toml::Value::Boolean(b) => Value::Bool(b),
        toml::Value::Datetime(d) => Value::String(d.to_string()),
        toml::Value::Array(a) => Value::Array(a.into_iter().map(to_json).collect()),
        toml::Value::Table(t) => Value::Object(t.into_iter().map(|(k, v)| (k, to_json(v))).collect()),
    }
}
