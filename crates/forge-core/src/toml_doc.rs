//! TOML read as JSON values, so every configuration format is navigated the same way; and the one walk of a TOML
//! document being edited (`toml_edit`, comments and layout kept) to the table at a dotted path.

use serde_json::Value;

/// The table at `path` under `table`, each missing one created implicit (no header of its own until it holds a
/// key); `None` when a key on the way is not a table.
pub fn table_mut<'t, 'p>(
    table: &'t mut toml_edit::Table,
    path: impl IntoIterator<Item = &'p str>,
) -> Option<&'t mut toml_edit::Table> {
    path.into_iter().try_fold(table, |at, k| {
        at.entry(k)
            .or_insert_with(|| {
                let mut t = toml_edit::Table::new();
                t.set_implicit(true);
                toml_edit::Item::Table(t)
            })
            .as_table_mut()
    })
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
