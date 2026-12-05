//! TOML read as JSON values, so every configuration format is navigated the same way.

use serde_json::Value;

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
