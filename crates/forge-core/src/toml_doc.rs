//! TOML read as JSON values, so every configuration format is navigated the same way; and the one walk of a TOML
//! document being edited (`toml_edit`, comments and layout kept) to the table at a key path.

use std::ops::Range;

use serde_json::Value;
use toml_edit::{ArrayOfTables, Document, Item, Table, TableLike};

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

/// The line (from 1) of the value at `path` in `text`: its key's, or its own for an item of a list, which its index
/// names; `None` when it is not there or the text does not parse.
pub fn line_of(text: &str, path: &Segments) -> Option<u32> {
    let doc = Document::parse(text).ok()?;
    let mut at = Spot::Table(doc.as_table());
    let mut span = None;
    for segment in path.segments() {
        (at, span) = at.step(segment)?;
    }
    Some(crate::lines::at_offset(text, span?.start))
}

/// A part of a TOML document that holds others.
#[derive(Clone, Copy)]
enum Spot<'d> {
    Table(&'d dyn TableLike),
    Tables(&'d ArrayOfTables),
    Value(&'d toml_edit::Value),
}

impl<'d> Spot<'d> {
    /// What `segment`, a key or an index, names in it, and where that is written.
    fn step(self, segment: &str) -> Option<(Spot<'d>, Option<Range<usize>>)> {
        match self {
            Spot::Table(t) => {
                let (key, item) = t.get_key_value(segment)?;
                let spot = match (item.as_table_like(), item) {
                    (Some(table), _) => Spot::Table(table),
                    (None, Item::ArrayOfTables(tables)) => Spot::Tables(tables),
                    (None, item) => Spot::Value(item.as_value()?),
                };
                Some((spot, key.span()))
            }
            Spot::Tables(tables) => tables.get(segment.parse().ok()?).map(|t| (Spot::Table(t), t.span())),
            Spot::Value(v) => {
                let item = v.as_array()?.get(segment.parse().ok()?)?;
                let table = item.as_inline_table().map(|t| Spot::Table(t));
                Some((table.unwrap_or(Spot::Value(item)), item.span()))
            }
        }
    }
}

/// A JSON value as a TOML value; `None` for `null`, which TOML lacks.
pub fn value_of(v: &Value) -> Option<toml_edit::Value> {
    serde::Serialize::serialize(v, toml_edit::ser::ValueSerializer::new()).ok()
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
