//! The one regular expression (03.61): the Rust `regex` syntax with look-around and backreferences. A [`Pattern`]
//! compiles once, where its text is read, and matching never fails: a match that exceeds the engine's backtracking
//! limit counts as no match. The engine behind it is not reachable, so no caller decides that again.

use std::borrow::Cow;
use std::fmt;
use std::ops::Deref;
use std::sync::OnceLock;

use fancy_regex::{Regex, Replacer};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};

/// What a match captured, by group number or name.
pub type Captures<'t> = fancy_regex::Captures<'t, str>;

/// One matched span of a text.
pub type Match<'t> = fancy_regex::Match<'t>;

/// A text that is not a regular expression.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the regular expression {pattern:?} does not compile: {reason}")]
pub struct PatternError {
    /// The text.
    pub pattern: String,
    /// Why it does not compile.
    pub reason: String,
}

/// A compiled regular expression. Two are equal when they are written the same.
#[derive(Debug, Clone, JsonSchema)]
#[schemars(with = "String", inline, description = "")]
pub struct Pattern(Regex);

impl Pattern {
    /// Compiles `source`.
    #[expect(clippy::disallowed_methods, reason = "the one place an expression compiles")]
    pub fn new(source: &str) -> Result<Pattern, PatternError> {
        let error = |e: fancy_regex::Error| PatternError { pattern: source.to_owned(), reason: e.to_string() };
        Regex::new(source).map(Pattern).map_err(error)
    }

    /// Compiles `source`, matching letters of either case: the expression `(?i)<source>`.
    #[expect(clippy::disallowed_methods, reason = "the one place an expression compiles")]
    pub fn ignoring_case(source: &str) -> Result<Pattern, PatternError> {
        Pattern::new(&format!("(?i){source}"))
    }

    /// The expression as written.
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    /// How many groups it has, the whole match (group 0) aside.
    pub fn group_count(&self) -> usize {
        self.0.captures_len() - 1
    }

    /// Whether the expression matches somewhere in `text`.
    pub fn is_match(&self, text: &str) -> bool {
        self.0.is_match(text).unwrap_or(false)
    }

    /// The first match in `text`.
    pub fn find<'t>(&self, text: &'t str) -> Option<Match<'t>> {
        self.0.find(text).ok().flatten()
    }

    /// Every match in `text`, in order.
    pub fn find_iter<'t>(&self, text: &'t str) -> impl Iterator<Item = Match<'t>> {
        self.0.find_iter(text).map_while(Result::ok)
    }

    /// The groups of the first match in `text`.
    pub fn captures<'t>(&self, text: &'t str) -> Option<Captures<'t>> {
        self.0.captures(text).ok().flatten()
    }

    /// The groups of every match in `text`, in order.
    pub fn captures_iter<'t>(&self, text: &'t str) -> impl Iterator<Item = Captures<'t>> {
        self.0.captures_iter(text).map_while(Result::ok)
    }

    /// The first group of each match in `text` that has one.
    pub fn firsts<'t>(&self, text: &'t str) -> impl Iterator<Item = &'t str> {
        self.captures_iter(text).filter_map(|c| c.get(1).map(|m| m.as_str()))
    }

    /// The first group of the first match in `text`, else the whole match.
    pub fn first_or_whole<'t>(&self, text: &'t str) -> Option<&'t str> {
        self.captures(text).and_then(|c| first_or_whole(&c))
    }

    /// The first group of each match in `text`, else the whole match.
    pub fn firsts_or_wholes<'t>(&self, text: &'t str) -> impl Iterator<Item = &'t str> {
        self.captures_iter(text).filter_map(|c| first_or_whole(&c))
    }

    /// Its named groups.
    pub fn groups(&self) -> impl Iterator<Item = &str> {
        self.0.capture_names().flatten()
    }

    /// The named groups that took part in the first match in `text`, each with its text; `None` when nothing matches.
    pub fn fields<'t>(&self, text: &'t str) -> Option<Vec<(&str, &'t str)>> {
        let c = self.captures(text)?;
        Some(self.0.capture_names().flatten().filter_map(|n| Some((n, c.name(n)?.as_str()))).collect())
    }

    /// The named group `name` of the first match in `text`, when it took part in it.
    pub fn named<'t>(&self, text: &'t str, name: &str) -> Option<&'t str> {
        self.captures(text)?.name(name).map(|m| m.as_str())
    }

    /// `text` with its first match replaced (`$1` names a group).
    pub fn replace<'t>(&self, text: &'t str, with: impl Replacer) -> Cow<'t, str> {
        self.0.try_replacen(text, 1, with).unwrap_or(Cow::Borrowed(text))
    }

    /// `text` with every match replaced (`$1` names a group).
    pub fn replace_all<'t>(&self, text: &'t str, with: impl Replacer) -> Cow<'t, str> {
        self.0.try_replacen(text, 0, with).unwrap_or(Cow::Borrowed(text))
    }
}

fn first_or_whole<'t>(c: &Captures<'t>) -> Option<&'t str> {
    c.get(1).or_else(|| c.get(0)).map(|m| m.as_str())
}

/// `text` as an expression that matches exactly it, inside a character class too.
pub fn escape(text: &str) -> String {
    regex::escape(text)
}

/// A pattern is written as a string and compiled as it is read.
impl<'de> Deserialize<'de> for Pattern {
    #[expect(clippy::disallowed_methods, reason = "the one place an expression compiles")]
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Pattern, D::Error> {
        Pattern::new(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

impl serde::Serialize for Pattern {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl PartialEq for Pattern {
    fn eq(&self, other: &Pattern) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Eq for Pattern {}

impl fmt::Display for Pattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// An expression written in Forge's own code, compiled on its first use:
/// `static LOCATION: Fixed = pattern::fixed(r"^(\S+):(\d+)");`.
#[derive(Debug)]
pub struct Fixed {
    source: &'static str,
    compiled: OnceLock<Pattern>,
}

/// The constant expression `source`: a tool's output, a project's file.
pub const fn fixed(source: &'static str) -> Fixed {
    Fixed { source, compiled: OnceLock::new() }
}

impl Deref for Fixed {
    type Target = Pattern;

    #[expect(clippy::disallowed_methods, reason = "the one place an expression compiles")]
    fn deref(&self) -> &Pattern {
        self.compiled.get_or_init(|| Pattern::new(self.source).expect("a constant expression compiles"))
    }
}
