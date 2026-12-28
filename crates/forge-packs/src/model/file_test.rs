//! What a file must hold: a text, and a value at a key. A condition's files, the files of a set and the nearest file of
//! a name are asked it here.

use std::fmt;

use forge_core::keypath::{KeyPath, Match, scalar};
use forge_core::lines::at_offset;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::fields::{OneOrMany, one_or_many, part, some_of_text};
use crate::model::value_at::all_matches;
use crate::model::values::{LiteralPath, Pattern};

/// A single value (`null` is one).
#[derive(Debug, Clone, PartialEq, JsonSchema)]
#[schemars(with = "Value", inline, extend("type" = ["string", "number", "boolean", "null"]))]
pub struct Scalar(Value);

impl<'de> Deserialize<'de> for Scalar {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Scalar, D::Error> {
        match Value::deserialize(d)? {
            Value::Array(_) | Value::Object(_) => Err(serde::de::Error::custom("a single value is written here")),
            value => Ok(Scalar(value)),
        }
    }
}

impl Scalar {
    /// Whether `value` is it.
    pub(crate) fn is(&self, value: &Value) -> bool {
        self.0 == *value
    }
}

/// A field whose `null` is a value, not a field left out.
pub(crate) fn given<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Scalar>, D::Error> {
    Scalar::deserialize(d).map(Some)
}

/// What a value must be: each test given (03.38); without one, only there.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ValueTest {
    /// Its value.
    #[serde(default, deserialize_with = "given")]
    pub equals: Option<Scalar>,
    /// Its text, that of an entry of its list or a key of its table matches; a number and a boolean have one.
    #[serde(default, deserialize_with = "some_of_text")]
    pub matches: Option<Pattern>,
}

impl ValueTest {
    /// Whether `value` passes every test.
    pub fn passes(&self, value: &Value) -> bool {
        let matched = |p: &Pattern| match value {
            Value::Object(table) => table.keys().any(|k| p.is_match(k)),
            Value::Array(items) => items.iter().filter_map(scalar).any(|s| p.is_match(&s)),
            one => scalar(one).is_some_and(|s| p.is_match(&s)),
        };
        self.equals.as_ref().is_none_or(|Scalar(e)| e == value) && self.matches.as_ref().is_none_or(matched)
    }
}

/// A test of a value: one of the keys reaches one that passes each test given (03.38).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct KeyTest {
    /// The key paths; `.`: the whole file.
    #[serde(rename = "key", deserialize_with = "one_or_many")]
    #[schemars(with = "OneOrMany<String>")]
    pub keys: Vec<KeyPath>,
    /// What the value must be.
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    #[schemars(with = "crate::fields::Flat<ValueTest>")]
    pub value: ValueTest,
}

impl KeyTest {
    /// The value of `doc` the test is about, and whether it passes: one that does, else the first it reaches; `None`: it
    /// reaches none.
    pub fn found(&self, doc: &Value) -> Option<(Value, bool)> {
        let mut values: Vec<Value> = all_matches(&self.keys, doc).into_iter().map(|(_, m)| m.value).collect();
        let passing = values.iter().position(|v| self.value.passes(v));
        (!values.is_empty()).then(|| (values.swap_remove(passing.unwrap_or(0)), passing.is_some()))
    }

    /// Whether `doc` holds a value that passes.
    pub fn holds(&self, doc: &Value) -> bool {
        self.found(doc).is_some_and(|(_, passes)| passes)
    }

    /// The values of `doc` that pass.
    pub fn passing(&self, doc: &Value) -> Vec<Match> {
        all_matches(&self.keys, doc).into_iter().map(|(_, m)| m).filter(|m| self.value.passes(&m.value)).collect()
    }
}

/// A text a file holds: an expression that matches it, or its first lines alone.
#[derive(Debug, Clone, PartialEq)]
pub struct Content {
    /// How many lines are read; `None`: all.
    first_lines: Option<u32>,
    matches: Pattern,
}

impl Content {
    /// The test that `matches`, read on a whole text, matches it, or its `first_lines`.
    pub(crate) fn new(first_lines: Option<u32>, matches: &str) -> Result<Content, String> {
        Ok(Content { first_lines, matches: Pattern::of_text(matches).map_err(|e| e.to_string())? })
    }

    /// The first line of `text` a match starts on, from 1.
    pub fn line(&self, text: &str) -> Option<usize> {
        let read = match self.first_lines.and_then(|n| usize::try_from(n).ok()) {
            Some(n) => text.match_indices('\n').nth(n.saturating_sub(1)).map_or(text, |(end, _)| &text[..end]),
            None => text,
        };
        self.matches.find(read).map(|m| at_offset(read, m.start()) as usize)
    }

    /// The test its text ([`Display`](fmt::Display)) says; `None` when it is not one.
    pub fn read(text: &str) -> Option<Content> {
        let (lines, matches) = text.split_once('/')?;
        let first_lines = if lines.is_empty() { None } else { Some(lines.parse().ok()?) };
        Some(Content { first_lines, matches: Pattern::of_text(matches).ok()? })
    }
}

/// `<first lines>/<expression>`, no number for the whole text: read back by [`Content::read`].
impl fmt::Display for Content {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(n) = self.first_lines {
            write!(f, "{n}")?;
        }
        write!(f, "/{}", self.matches)
    }
}

/// What a file must hold: each test given.
#[derive(Debug, Clone, Default)]
pub struct FileTest {
    /// A text.
    pub content: Option<Content>,
    /// A value, the file read in the format of its name (03.59).
    pub key: Option<KeyTest>,
}

/// Written where nothing else is loaded yet, in a data file: it names no data entry.
impl<'de> Deserialize<'de> for FileTest {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<FileTest, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Written {
            Regex(String),
            FirstLines { first_lines: u32, matches: String },
        }
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Text {
            content: Written,
        }
        let written = Value::deserialize(d)?;
        let read = if written.get("content").is_none() {
            part(&written, "").map(|key| FileTest { content: None, key: Some(key) })
        } else {
            part::<Text>(&written, "").and_then(|Text { content }| {
                let content = match content {
                    Written::Regex(matches) => Content::new(None, &matches),
                    Written::FirstLines { first_lines, matches } => Content::new(Some(first_lines), &matches),
                };
                Ok(FileTest { content: Some(content?), key: None })
            })
        };
        read.map_err(serde::de::Error::custom)
    }
}

impl FileTest {
    /// Whether nothing is asked.
    pub fn is_empty(&self) -> bool {
        self.content.is_none() && self.key.is_none()
    }

    /// Whether a file of `text`, whose values `document` reads (`None`: it does not parse), holds it.
    pub fn holds(&self, text: &str, document: &dyn Fn() -> Option<Value>) -> bool {
        self.places(text, document).is_some()
    }

    /// Where a file that holds it does: the line of the text, from 1, and the first value that passes.
    pub fn places(&self, text: &str, document: &dyn Fn() -> Option<Value>) -> Option<(Option<usize>, Option<Match>)> {
        let line = match &self.content {
            Some(content) => Some(content.line(text)?),
            None => None,
        };
        let value = match &self.key {
            Some(key) => Some(key.passing(&document()?).into_iter().next()?),
            None => None,
        };
        Some((line, value))
    }
}

/// The nearest file of one of these names, in a file's directory or above it: what it says is said of all below it, down
/// to the next one.
#[derive(Debug, Clone)]
pub struct Nearest {
    /// The names.
    pub files: Vec<LiteralPath>,
    /// What it holds.
    pub holds: FileTest,
    /// What it does not hold: none of these.
    pub not: Vec<FileTest>,
}

impl Nearest {
    /// Whether such a file is one meant, by its text (`None`: it cannot be read) and its values ([`FileTest::holds`]).
    pub fn passes(&self, text: Option<&str>, document: &dyn Fn() -> Option<Value>) -> bool {
        let holds = |test: &FileTest| text.is_some_and(|text| test.holds(text, document));
        (self.holds.is_empty() || holds(&self.holds)) && !self.not.iter().any(holds)
    }
}
