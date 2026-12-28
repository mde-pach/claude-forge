//! What a file must hold, as written: beside a condition's `files`, in a file set and of the nearest file of a name.

use schemars::JsonSchema;
use serde::Deserialize;

use super::OneOrMany;
use crate::model::file_test::{Scalar, given};

/// What the text of a file holds: a regular expression read on the whole of it (`^` and `$` are the ends of a line), one
/// a data entry holds, or one looked for in the first lines.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum Content {
    Regex(String),
    Data(DataRef),
    FirstLines(FirstLines),
}

/// An expression looked for in the first lines of a text.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FirstLines {
    /// How many lines are read.
    #[schemars(range(min = 1))]
    pub(crate) first_lines: u32,
    /// The expression.
    pub(crate) matches: String,
}

/// A value kept in a data file, `<data>.<key>`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct DataRef {
    pub(crate) data: String,
}

/// What a file holds: a text, or a value at a key.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub(crate) struct Held {
    /// The text of the file holds it.
    pub(crate) content: Option<Content>,
    /// The file, read as its name says, has a value at one of these keys (`.`: the whole file).
    pub(crate) key: Option<OneOrMany<String>>,
    /// Beside `key`: the value.
    #[serde(default, deserialize_with = "given")]
    pub(crate) equals: Option<Scalar>,
    /// Beside `key`: the text of the value matches, or of an entry of its list, or a key of its table. A number and a
    /// boolean have one: `2`, `true`.
    pub(crate) matches: Option<String>,
}

/// The nearest file of this name, in the file's directory or above it, and what is asked of it. `{dir}` is its directory.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub(crate) struct Nearest {
    /// Its name, or its names.
    pub(crate) files: OneOrMany<String>,
    /// What it holds.
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    #[schemars(with = "crate::fields::Flat<Held>")]
    pub(crate) held: Held,
    /// What it must not hold; of a list, none of them.
    pub(crate) not: Option<OneOrMany<Held>>,
}
