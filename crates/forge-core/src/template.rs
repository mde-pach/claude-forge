//! `{name}` templates: the one reading and filling of every `{name}` a pack writes (an operation word, a message, a
//! script, a pattern, a path). `{name}` is a placeholder when `name` is not empty and holds no brace or whitespace;
//! a `{{…}}` span (a Go template's action) is literal text; any other brace is kept.
//!
//! A [`Template`] is parsed once, where its text is read, over the vocabulary of its place (a [`Hole`] type): a
//! `{name}` the place does not define is an error there, so filling it cannot meet an unknown name. It is filled in one
//! pass: a value is never read for placeholders again.

use std::borrow::Cow;
use std::convert::Infallible;
use std::fmt;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};

/// The placeholders one place defines, as a type: each value is one placeholder, which whoever fills the template
/// matches on.
pub trait Hole: Sized {
    /// The placeholder `{name}` stands for; else what the place takes instead, for the author ([`one_of`]).
    fn parse(name: &str) -> Result<Self, String>;

    /// Whether `{name}`, written after `before`, is this place's own syntax rather than a placeholder: a regular
    /// expression's `{6}`, a shell's `${HOME}`.
    fn is_text(_before: &str, _name: &str) -> bool {
        false
    }

    /// Whether the text is in a language with braces of its own (a script, a program), where `\{name}` writes `{name}`
    /// for a name that is a placeholder's.
    const ESCAPED: bool = false;
}

/// Whether `written`, between the braces of a text in another language, is meant as one of the placeholders `names`:
/// it is one, or one of three letters or more with a letter added, left out or swapped with its neighbour.
pub fn means<'n>(written: &str, names: impl IntoIterator<Item = &'n str>) -> bool {
    names.into_iter().any(|name| written == name || misspells(written, name))
}

fn misspells(written: &str, name: &str) -> bool {
    let (w, n): (Vec<char>, Vec<char>) = (written.chars().collect(), name.chars().collect());
    let without = |long: &[char], short: &[char]| {
        (0..long.len()).any(|i| long[..i].iter().chain(&long[i + 1..]).eq(short.iter()))
    };
    let swapped = || {
        (1..n.len()).any(|i| {
            let mut n = n.clone();
            n.swap(i - 1, i);
            n == w
        })
    };
    n.len() >= 3
        && match w.len().cmp(&n.len()) {
            std::cmp::Ordering::Equal => swapped(),
            std::cmp::Ordering::Greater => without(&w, &n),
            std::cmp::Ordering::Less => without(&n, &w),
        }
}

/// The closed list of placeholders one text takes, an enum whoever fills the template matches on;
/// `in program`, a text in another language (a file's content), whose braces are its own unless they hold a
/// placeholder, well or badly spelt.
#[macro_export]
macro_rules! holes {
    (@program $written:ident) => {
        !$crate::template::means($written, <Self as strum::VariantNames>::VARIANTS.iter().copied())
    };
    ($($(#[$doc:meta])* $vis:vis $name:ident $(in $form:ident)? { $($(#[$each:meta])* $hole:ident),+ $(,)? })+) => {
        $(
            $(#[$doc])*
            #[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString, strum::VariantNames)]
            #[strum(serialize_all = "snake_case")]
            $vis enum $name {
                $($(#[$each])* $hole,)+
            }

            impl $crate::template::Hole for $name {
                fn parse(name: &str) -> Result<$name, String> {
                    $crate::template::one_of(name)
                }

                $(
                    fn is_text(_before: &str, written: &str) -> bool {
                        $crate::holes!(@$form written)
                    }

                    const ESCAPED: bool = true;
                )?
            }
        )+
    };
}

/// [`Hole::parse`] of a closed list of names: `H`'s strum words.
pub fn one_of<H: FromStr + strum::VariantNames>(name: &str) -> Result<H, String> {
    name.parse().map_err(|_| only(H::VARIANTS))
}

/// What a place takes, for the author: the placeholders `names`.
pub fn only(names: &[impl AsRef<str>]) -> String {
    let names: Vec<String> = names.iter().map(|name| format!("{{{}}}", name.as_ref())).collect();
    format!("only {} can stand here", names.join(", "))
}

/// A placeholder its place does not define.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{{{name}}} is no placeholder here: {reason}")]
pub struct TemplateError {
    /// The name between the braces.
    pub name: String,
    /// What the place takes.
    pub reason: String,
}

#[derive(Debug, Clone)]
enum Piece<H> {
    Text(String),
    Hole(H),
}

/// A text with placeholders of the vocabulary `H`, parsed. Its text as written is its `Display`; two are equal when
/// they are written the same.
#[derive(Debug, Clone, JsonSchema)]
#[schemars(with = "String", inline, description = "", bound = "")]
pub struct Template<H> {
    written: String,
    pieces: Vec<Piece<H>>,
}

impl<H: Hole> Template<H> {
    /// Reads `text`; a `{name}` that `H` does not define is an error.
    pub fn parse(text: &str) -> Result<Template<H>, TemplateError> {
        Template::read(text, Braces::Text)
    }

    /// Reads `text`, whose other braces are `braces`.
    pub fn read(text: &str, braces: Braces) -> Result<Template<H>, TemplateError> {
        let mut pieces: Vec<Piece<H>> = Vec::new();
        let push_text = |pieces: &mut Vec<Piece<H>>, t: &str| match pieces.last_mut() {
            Some(Piece::Text(last)) => last.push_str(t),
            _ => pieces.push(Piece::Text(t.to_owned())),
        };
        let mut before = 0;
        for part in scan(text, braces) {
            match part {
                Part::Text(t) => {
                    push_text(&mut pieces, t);
                    before += t.len();
                }
                Part::Placeholder(name) => {
                    let len = name.len() + 2;
                    if H::is_text(&text[..before], name) {
                        push_text(&mut pieces, &text[before..before + len]);
                    } else if let Some(Piece::Text(last)) = pieces.last_mut().filter(|_| H::ESCAPED)
                        && last.ends_with('\\')
                    {
                        last.pop();
                        last.push_str(&text[before..before + len]);
                    } else {
                        let escape =
                            if H::ESCAPED { format!("; \\{{{name}}} writes it as text") } else { String::new() };
                        let refused =
                            |reason| TemplateError { name: name.to_owned(), reason: format!("{reason}{escape}") };
                        pieces.push(Piece::Hole(H::parse(name).map_err(refused)?));
                    }
                    before += len;
                }
            }
        }
        Ok(Template { written: text.to_owned(), pieces })
    }
}

impl<H> Template<H> {
    /// The text as written.
    pub fn as_str(&self) -> &str {
        &self.written
    }

    /// Whether it starts with a placeholder.
    pub(crate) fn opens_with_hole(&self) -> bool {
        matches!(self.pieces.first(), Some(Piece::Hole(_)))
    }

    /// The text with each placeholder's value in its place.
    pub fn fill<'v>(&'v self, mut value: impl FnMut(&'v H) -> Cow<'v, str>) -> String {
        match self.try_fill(|h| Ok::<_, Infallible>(value(h))) {
            Ok(s) => s,
            Err(never) => match never {},
        }
    }

    /// [`Template::fill`] with values that may not be had: the first error ends it.
    pub fn try_fill<'v, E>(&'v self, mut value: impl FnMut(&'v H) -> Result<Cow<'v, str>, E>) -> Result<String, E> {
        let mut out = String::with_capacity(self.written.len());
        for piece in &self.pieces {
            match piece {
                Piece::Text(t) => out.push_str(t),
                Piece::Hole(h) => out.push_str(&value(h)?),
            }
        }
        Ok(out)
    }

    /// The text with each line that holds a placeholder given once per value of `values`, filled with it; the other
    /// lines once.
    pub fn fill_lines<'v, V>(&'v self, values: &'v [V], value: impl Fn(&'v H, &'v V) -> Cow<'v, str>) -> String {
        let mut out = String::new();
        let mut line: Vec<Piece<&'v H>> = Vec::new();
        let mut end = |line: &mut Vec<Piece<&'v H>>| {
            let has_hole = line.iter().any(|p| matches!(p, Piece::Hole(_)));
            let copy = |out: &mut String, v: Option<&'v V>| {
                for piece in line.iter() {
                    match (piece, v) {
                        (Piece::Text(t), _) => out.push_str(t),
                        (Piece::Hole(h), Some(v)) => out.push_str(&value(h, v)),
                        (Piece::Hole(_), None) => {}
                    }
                }
            };
            if has_hole {
                values.iter().for_each(|v| copy(&mut out, Some(v)));
            } else {
                copy(&mut out, None);
            }
            line.clear();
        };
        for piece in &self.pieces {
            match piece {
                Piece::Hole(h) => line.push(Piece::Hole(h)),
                Piece::Text(t) => {
                    for part in t.split_inclusive('\n') {
                        line.push(Piece::Text(part.to_owned()));
                        if part.ends_with('\n') {
                            end(&mut line);
                        }
                    }
                }
            }
        }
        end(&mut line);
        out
    }

    /// Its placeholders, in order, each as often as it is written.
    pub fn holes(&self) -> impl Iterator<Item = &H> {
        self.pieces.iter().filter_map(|p| match p {
            Piece::Hole(h) => Some(h),
            Piece::Text(_) => None,
        })
    }

    /// The placeholder a text that is only one placeholder is (`{name}`).
    pub fn lone(&self) -> Option<&H> {
        match self.pieces.as_slice() {
            [Piece::Hole(h)] => Some(h),
            _ => None,
        }
    }
}

impl<H> PartialEq for Template<H> {
    fn eq(&self, other: &Template<H>) -> bool {
        self.written == other.written
    }
}

impl<H> Eq for Template<H> {}

impl<H> fmt::Display for Template<H> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.written)
    }
}

/// A template is written as a string and parsed as it is read.
impl<'de, H: Hole> Deserialize<'de> for Template<H> {
    #[expect(clippy::disallowed_methods, reason = "the wire form of a template")]
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Template<H>, D::Error> {
        Template::parse(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

/// Written as its text, so what holds one is kept in Forge's state and read back.
impl<H> serde::Serialize for Template<H> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.written)
    }
}

/// What the braces of a text that are no placeholder are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Braces {
    /// Text; a `{{…}}` span is text whole.
    Text,
    /// Alternatives, a glob's or a shell's: `{a,b}` is text, and `{{` opens two of them.
    Alternatives,
}

/// A piece of a template.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part<'a> {
    /// Literal text.
    Text(&'a str),
    /// A `{name}` placeholder, by name.
    Placeholder(&'a str),
}

/// The pieces of `template`, in order, its other braces being `braces`.
fn scan(template: &str, braces: Braces) -> Vec<Part<'_>> {
    let mut out = Vec::new();
    let (mut text_from, mut i) = (0, 0);
    while let Some(off) = template[i..].find('{') {
        let s = i + off;
        if braces == Braces::Text && template[s..].starts_with("{{") {
            i = template[s + 2..].find("}}").map_or(template.len(), |e| s + 2 + e + 2);
            continue;
        }
        let after = &template[s + 1..];
        match after.find(['}', '{', ' ', '\n', '\t']) {
            Some(end) if braces == Braces::Alternatives && after[..end].contains(',') => i = s + 1,
            Some(end) if after.as_bytes()[end] == b'}' && end > 0 => {
                if s > text_from {
                    out.push(Part::Text(&template[text_from..s]));
                }
                out.push(Part::Placeholder(&after[..end]));
                text_from = s + 1 + end + 1;
                i = text_from;
            }
            _ => i = s + 1,
        }
    }
    if text_from < template.len() {
        out.push(Part::Text(&template[text_from..]));
    }
    out
}
