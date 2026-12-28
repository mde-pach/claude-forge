//! The one regular expression (03.61): the Rust `regex` syntax with look-around and backreferences. A [`Pattern`]
//! is checked where its text is read and compiled once, on its first match: the packs hold hundreds, and a run asks a
//! few. Matching never fails: a match that exceeds the engine's backtracking
//! limit counts as no match. The engine behind it is not reachable, so no caller decides that again.

use std::borrow::Cow;
use std::fmt;
use std::ops::Deref;
use std::sync::{Arc, OnceLock};

use fancy_regex::{Expander, Regex, Replacer};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};

use crate::lines::Traced;

/// What a match captured, by group number or name.
pub type Captures<'t> = fancy_regex::Captures<'t, str>;

/// One matched span of a text.
pub type Match<'t> = fancy_regex::Match<'t>;

/// A search passed the engine's backtracking limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GaveUp;

/// What a text starts with that is a regular expression where a plain text could stand.
pub const RE: &str = "re:";

/// What makes `^` and `$` the ends of a line, whichever way it ends.
const TEXT: &str = "(?mR)";

/// A text that is not a regular expression.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the regular expression {pattern:?} does not compile: {reason}")]
pub struct PatternError {
    /// The text.
    pub pattern: String,
    /// Why it does not compile.
    pub reason: String,
}

/// A regular expression that compiles. Two are equal when they are written the same.
#[derive(Debug, Clone, JsonSchema)]
#[schemars(with = "String", inline, description = "")]
pub struct Pattern(Arc<Expression>);

#[derive(Debug)]
struct Expression {
    source: String,
    compiled: OnceLock<Regex>,
}

impl Pattern {
    /// Reads `source`: its syntax alone when that says it compiles ([`is_plain`]), else by compiling it.
    pub fn new(source: &str) -> Result<Pattern, PatternError> {
        let compiled = if is_plain(source) {
            OnceLock::new()
        } else {
            let error = |e: fancy_regex::Error| PatternError { pattern: source.to_owned(), reason: e.to_string() };
            OnceLock::from(compile(source).map_err(error)?)
        };
        Ok(Pattern(Arc::new(Expression { source: source.to_owned(), compiled })))
    }

    fn regex(&self) -> &Regex {
        self.0.compiled.get_or_init(|| compile(&self.0.source).expect("a plain expression compiles"))
    }

    /// Compiles `source`, matching letters of either case: the expression `(?i)<source>`.
    #[expect(clippy::disallowed_methods, reason = "the one place an expression compiles")]
    pub fn ignoring_case(source: &str) -> Result<Pattern, PatternError> {
        Pattern::new(&format!("(?i){source}"))
    }

    /// Compiles `source` for a whole text: its `^` and `$` are the ends of a line, its `\A` and `\z` those of the text.
    #[expect(clippy::disallowed_methods, reason = "the one place an expression compiles")]
    pub fn of_text(source: &str) -> Result<Pattern, PatternError> {
        let source = source.strip_prefix(TEXT).unwrap_or(source);
        // the error is of the text as it is written, its positions too
        Pattern::new(&format!("{TEXT}{source}")).map_err(|e| Pattern::new(source).err().unwrap_or(e))
    }

    /// The expression of a text that says it is one (`re:^warn_`); `None` for any other text.
    #[expect(clippy::disallowed_methods, reason = "the one place an expression compiles")]
    pub fn after_re(text: &str) -> Option<Result<Pattern, PatternError>> {
        text.strip_prefix(RE).map(Pattern::new)
    }

    /// The expression as written.
    pub fn as_str(&self) -> &str {
        &self.0.source
    }

    /// How many groups it has, the whole match (group 0) aside.
    pub fn group_count(&self) -> usize {
        self.regex().captures_len() - 1
    }

    /// Whether the expression matches somewhere in `text`.
    pub fn is_match(&self, text: &str) -> bool {
        self.regex().is_match(text).unwrap_or(false)
    }

    /// The first match in `text`.
    pub fn find<'t>(&self, text: &'t str) -> Option<Match<'t>> {
        self.regex().find(text).ok().flatten()
    }

    /// Every match in `text`, in order.
    pub fn find_iter<'t>(&self, text: &'t str) -> impl Iterator<Item = Match<'t>> {
        self.regex().find_iter(text).map_while(Result::ok)
    }

    /// The groups of the first match in `text`.
    pub fn captures<'t>(&self, text: &'t str) -> Option<Captures<'t>> {
        self.regex().captures(text).ok().flatten()
    }

    /// The groups of the first match in `text` that starts at `from` or after it, what is before being seen; `Err`: the
    /// engine gave up.
    pub fn captures_from<'t>(&self, text: &'t str, from: usize) -> Result<Option<Captures<'t>>, GaveUp> {
        self.regex().captures_from_pos(text, from).map_err(|_| GaveUp)
    }

    /// The groups of every match in `text`, in order.
    pub fn captures_iter<'t>(&self, text: &'t str) -> impl Iterator<Item = Captures<'t>> {
        self.regex().captures_iter(text).map_while(Result::ok)
    }

    /// The first group of each match in `text` it takes part in; the whole match when the pattern has no group.
    pub fn firsts_or_wholes<'t>(&self, text: &'t str) -> impl Iterator<Item = Match<'t>> {
        let group = usize::from(self.group_count() > 0);
        self.captures_iter(text).filter_map(move |c| c.get(group))
    }

    /// The index of the first line of `text` it matches.
    pub fn line_in(&self, text: &str) -> Option<usize> {
        text.lines().position(|line| self.is_match(line))
    }

    /// Its named groups.
    pub fn groups(&self) -> impl Iterator<Item = &str> {
        self.regex().capture_names().flatten()
    }

    /// The named groups that took part in the first match in `text`, each with its text; `None` when nothing matches.
    pub fn fields<'t>(&self, text: &'t str) -> Option<Vec<(&str, &'t str)>> {
        self.captures(text).map(|c| self.named_in(&c))
    }

    /// The named groups that took part in the match `c` of it, each with its text.
    pub fn named_in<'t>(&self, c: &Captures<'t>) -> Vec<(&str, &'t str)> {
        self.regex().capture_names().flatten().filter_map(|n| Some((n, c.name(n)?.as_str()))).collect()
    }

    /// The named group `name` of the first match in `text`, when it took part in it.
    pub fn named<'t>(&self, text: &'t str, name: &str) -> Option<&'t str> {
        self.captures(text)?.name(name).map(|m| m.as_str())
    }

    /// `text` with its first match replaced (`$1` names a group).
    pub fn replace<'t>(&self, text: &'t str, with: impl Replacer) -> Cow<'t, str> {
        self.regex().try_replacen(text, 1, with).unwrap_or(Cow::Borrowed(text))
    }

    /// `text` with every match replaced (`$1` names a group).
    pub fn replace_all<'t>(&self, text: &'t str, with: impl Replacer) -> Cow<'t, str> {
        self.regex().try_replacen(text, 0, with).unwrap_or(Cow::Borrowed(text))
    }
}

#[expect(clippy::disallowed_methods, reason = "the one place an expression compiles")]
fn compile(source: &str) -> Result<Regex, fancy_regex::Error> {
    Regex::new(source)
}

/// Whether the syntax of `source` says it compiles: it holds only what both engines read alike (no look-around,
/// backreference, Unicode class, escape of another letter, flag but `i`, `m`, `s`, `x` and `R`, or class with more than
/// characters, ranges and escapes), and counts too small to make it too large.
fn is_plain(source: &str) -> bool {
    let mut rest = source;
    let (mut class, mut counts) = (false, 1);
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        let plain = match c {
            '\\' => {
                let escaped = rest.chars().next();
                rest = &rest[escaped.map_or(0, char::len_utf8)..];
                escaped.is_some_and(|e| !e.is_alphanumeric() || "dDwWsSbBnrtAz".contains(e))
            }
            '[' if class => false,
            '[' => {
                class = true;
                !rest.trim_start_matches('^').starts_with(']')
            }
            ']' => {
                class = false;
                true
            }
            '&' | '~' | '-' if class => !rest.starts_with(c),
            '(' if !class && rest.starts_with('?') => {
                let after = rest[1..].trim_start_matches(['i', 'm', 's', 'x', 'R']);
                after.starts_with([':', ')']) || rest.starts_with("?P<") || rest.starts_with("?<")
            }
            '{' if !class => {
                let count = rest.split(['}', ',']).take(2).filter_map(|n| n.parse::<u32>().ok()).max();
                counts *= count.unwrap_or(1).clamp(1, 100);
                counts < 100
            }
            _ => true,
        };
        if !plain {
            return false;
        }
    }
    regex_syntax::ast::parse::Parser::new().parse(source).is_ok()
}

/// What stands for a pattern's match: a text whose `$1`, `${1}` and `${name}` are groups the pattern has (`$$`: a `$`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replacement {
    pattern: Pattern,
    with: String,
}

/// Written as it is read: `[pattern, text]`.
impl serde::Serialize for Replacement {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        (&self.pattern, &self.with).serialize(s)
    }
}

impl Replacement {
    /// `with` in the place of what `pattern` matches; a group the pattern has not is an error.
    pub fn new(pattern: Pattern, with: String) -> Result<Replacement, String> {
        match Expander::default().check(&with, pattern.regex()) {
            Ok(()) => Ok(Replacement { pattern, with }),
            Err(e) => Err(format!("{with:?} names a group {:?} has not ({e})", pattern.as_str())),
        }
    }

    /// `text` with its first match replaced; `None` when nothing matches.
    pub fn first(&self, text: &str) -> Option<String> {
        self.pattern.is_match(text).then(|| self.pattern.replace(text, self.with.as_str()).into_owned())
    }

    /// `text` with every match replaced, what stands for one on the line it started on.
    pub fn all(&self, text: &Traced) -> Traced {
        let Ok(all) = self.pattern.regex().captures_iter(text.text.as_str()).collect::<Result<Vec<_>, _>>() else {
            return text.clone();
        };
        let (mut out, mut at) = (Traced::default(), 0);
        for found in all {
            let Some(whole) = found.get(0) else { continue };
            out.push(text, at..whole.start());
            let mut with = String::new();
            found.expand(&self.with, &mut with);
            out.push_at(&with, text.line_at(whole.start()));
            at = whole.end();
        }
        out.push(text, at..text.text.len());
        out
    }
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

/// As it is written, without what [`Pattern::of_text`] adds.
impl fmt::Display for Pattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str().strip_prefix(TEXT).unwrap_or(self.as_str()))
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
