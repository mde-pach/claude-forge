//! A value in a file: where it is, and what it must be. Conditions, the checks of a tool's settings, the needs of a
//! file set and the nearest file of a name ask it here.

use forge_core::keypath::{KeyPath, Match};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::model::values::{DataFormat, LiteralPath, Pattern};

/// Where a value is: a file (`F`), the format of its name (03.59) and the key paths read in it, every one of them.
#[derive(Debug, Clone)]
pub struct ValueAt<F = LiteralPath> {
    /// The file.
    pub file: F,
    /// How it parses.
    pub format: DataFormat,
    /// The key paths.
    pub keys: Vec<KeyPath>,
}

impl<F> ValueAt<F> {
    /// What its key paths reach in the document of its file, each with the path's position.
    pub fn matches(&self, doc: &Value) -> Vec<(usize, Match)> {
        all_matches(&self.keys, doc)
    }

    /// The value of the first of its key paths that has one there, a wildcard path's the list of what it reached.
    pub fn value(&self, doc: &Value) -> Option<Value> {
        self.keys.iter().find_map(|key| key.value(doc))
    }
}

/// What each of `keys` reaches in `doc`, with its position among them.
pub fn all_matches(keys: &[KeyPath], doc: &Value) -> Vec<(usize, Match)> {
    keys.iter().enumerate().flat_map(|(i, p)| p.matches(doc).into_iter().map(move |m| (i, m))).collect()
}

/// The kind of a value a `key` atom tests (`is`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(transform = crate::wire::words)]
pub enum ValueKind {
    /// A string.
    String,
    /// A list.
    List,
    /// A table (mapping).
    Table,
    /// A boolean.
    Bool,
    /// A number.
    Number,
    /// Null.
    Null,
}

impl ValueKind {
    /// Whether `value` is of this kind.
    fn is(self, value: &Value) -> bool {
        match self {
            ValueKind::String => value.is_string(),
            ValueKind::List => value.is_array(),
            ValueKind::Table => value.is_object(),
            ValueKind::Bool => value.is_boolean(),
            ValueKind::Number => value.is_number(),
            ValueKind::Null => value.is_null(),
        }
    }
}

/// What a value must be: each test given (03.38); without one, only there.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ValueTest {
    /// The kind of its value.
    pub is: Option<ValueKind>,
    /// Its value.
    pub equals: Option<Value>,
    /// Its text, an item of its list or a key of its table matches.
    pub matches: Option<Pattern>,
}

impl ValueTest {
    /// Whether `value` passes every test.
    pub fn passes(&self, value: &Value) -> bool {
        let matched = |p: &Pattern| match value {
            Value::String(s) => p.is_match(s),
            Value::Array(items) => items.iter().filter_map(Value::as_str).any(|s| p.is_match(s)),
            Value::Object(table) => table.keys().any(|k| p.is_match(k)),
            _ => false,
        };
        self.is.is_none_or(|kind| kind.is(value))
            && self.equals.as_ref().is_none_or(|e| e == value)
            && self.matches.as_ref().is_none_or(matched)
    }
}

/// A test of a key: it is there, and its value passes each test given (03.38).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct KeyTest {
    /// The key path; empty: the whole file.
    #[schemars(with = "String")]
    pub key: KeyPath,
    /// What its value must be.
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    pub value: ValueTest,
}

impl KeyTest {
    /// Whether `doc` holds the key with a value that passes.
    pub fn holds(&self, doc: &Value) -> bool {
        self.key.matches(doc).iter().any(|m| self.value.passes(&m.value))
    }
}

/// The nearest file of a name (`F`), in a file's directory or above it: what it says is said of all below it, down to
/// the next one.
#[derive(Debug, Clone)]
pub struct Nearest<F = LiteralPath> {
    /// The name.
    pub file: F,
    /// How it parses, the format of its name (03.59); `None`: nothing is read in it.
    pub format: Option<DataFormat>,
    /// What its document must hold.
    pub key: Option<KeyTest>,
    /// What its document must not hold.
    pub not: Option<KeyTest>,
}

impl<F> Nearest<F> {
    /// Whether such a file is one meant, by its document (`None`: it does not parse).
    pub fn passes(&self, doc: Option<&Value>) -> bool {
        let holds = |test: &KeyTest| doc.is_some_and(|doc| test.holds(doc));
        self.key.as_ref().is_none_or(holds) && !self.not.as_ref().is_some_and(holds)
    }
}
