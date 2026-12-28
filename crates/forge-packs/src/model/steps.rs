//! A part of a text, cut out of it in steps: each value found knows the line of the file it comes from ([`Traced`]). A
//! role's values, an ecosystem's ranges, the names a file declares, the lines a package read or a comparison takes and
//! the codes an operation lists are all read here.

use std::ops::Range;

use forge_core::lines::Traced;
use forge_core::pattern::Replacement;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::fields::{of_text, part, refused_at};
use crate::model::values::Pattern;

/// How a part of a text ends.
#[derive(Debug, Clone, PartialEq)]
pub enum End {
    /// It is one line.
    Line,
    /// At the first line matching it, from the part's own first, that line included.
    Through(Pattern),
    /// Before the next line matching it.
    Until(Pattern),
    /// When the opening character's count is balanced by the closing one's.
    Balance(char, char),
}

/// A part of a text, in whole lines: from a line matching `from` to its end, else to the end of the text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "Block", into = "Block")]
#[schemars(with = "Block", rename = "Part")]
pub struct Part {
    /// Its first line.
    pub from: Pattern,
    /// Its end.
    pub end: End,
}

/// A part of a text, in whole lines.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Block {
    /// The line the part starts with; every such line starts one. Alone: that one line.
    from: Pattern,
    /// It ends with this line, which can be the first one; or with the text.
    through: Option<Pattern>,
    /// It ends before this line, or with the text.
    until: Option<Pattern>,
    /// It ends with the line that closes what its first line opens: `()`.
    balance: Option<String>,
}

impl TryFrom<Block> for Part {
    type Error = String;

    fn try_from(b: Block) -> Result<Part, String> {
        let end = match (b.through, b.until, b.balance) {
            (Some(t), None, None) => End::Through(t),
            (None, Some(u), None) => End::Until(u),
            (None, None, Some(pair)) => match pair.chars().collect::<Vec<_>>().as_slice() {
                &[open, close] => End::Balance(open, close),
                _ => return Err(format!("balance is an opening and a closing character, not {pair:?}")),
            },
            (None, None, None) => End::Line,
            _ => return Err("a part ends by through, until or balance, one of them".to_owned()),
        };
        Ok(Part { from: b.from, end })
    }
}

impl From<Part> for Block {
    fn from(Part { from, end }: Part) -> Block {
        let (through, until, balance) = match end {
            End::Line => (None, None, None),
            End::Through(t) => (Some(t), None, None),
            End::Until(u) => (None, Some(u), None),
            End::Balance(open, close) => (None, None, Some([open, close].iter().collect())),
        };
        Block { from, through, until, balance }
    }
}

impl Part {
    /// The line after the part that starts at the line `at` of `lines`; `None`: none starts there.
    pub fn ends(&self, lines: &[&str], at: usize) -> Option<usize> {
        if !self.from.is_match(lines.get(at)?) {
            return None;
        }
        let mut rest = (at..).zip(&lines[at..]);
        let end = match &self.end {
            End::Line => Some(at + 1),
            End::Through(last) => rest.find(|(_, l)| last.is_match(l)).map(|(i, _)| i + 1),
            End::Until(next) => rest.skip(1).find(|(_, l)| next.is_match(l)).map(|(i, _)| i),
            End::Balance(open, close) => {
                let mut depth = 0;
                let balanced = |(_, l): &(usize, &&str)| {
                    depth += count(l, *open) - count(l, *close);
                    depth <= 0
                };
                rest.find(balanced).map(|(i, _)| i + 1)
            }
        };
        Some(end.unwrap_or(lines.len()))
    }

    /// Each such part of `lines`, one after the other.
    pub fn ranges(&self, lines: &[&str]) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        let mut at = 0;
        while at < lines.len() {
            let end = self.ends(lines, at);
            out.extend(end.map(|end| at..end));
            at = end.unwrap_or(at + 1);
        }
        out
    }

    /// The bytes of each such part of `text`, in whole lines.
    pub fn bytes(&self, text: &str) -> Vec<Range<usize>> {
        let lines: Vec<&str> = text.lines().collect();
        let starts: Vec<usize> = std::iter::once(0).chain(text.match_indices('\n').map(|(i, _)| i + 1)).collect();
        let at = |line: usize| starts.get(line).copied().unwrap_or(text.len());
        self.ranges(&lines).into_iter().map(|lines| at(lines.start)..at(lines.end)).collect()
    }

    /// Each such part of `text`, without the ending of its last line.
    pub fn of(&self, text: &Traced) -> Vec<Traced> {
        let ended = |part: &Range<usize>| {
            let part = &text.text[part.clone()];
            part.strip_suffix('\n').map_or(part, |part| part.strip_suffix('\r').unwrap_or(part)).len()
        };
        self.bytes(&text.text).into_iter().map(|part| text.part(part.start..part.start + ended(&part))).collect()
    }
}

/// The occurrences of `c` in a line.
fn count(l: &str, c: char) -> i64 {
    i64::try_from(l.matches(c).count()).unwrap_or(i64::MAX)
}

/// One step from a text to the values in it.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum Step {
    /// Each match is a value: its first group, else all of it.
    Capture(Pattern),
    /// What matches the first is replaced by the second, where `${1}` is a group.
    #[schemars(with = "(Pattern, String)")]
    Replace(Replacement),
    /// Only the values that match.
    Keep(Pattern),
    /// Only this part of it; of several, each is a value.
    #[serde(untagged)]
    Part(Part),
}

/// A step told by its own key; a part is told by its `from`.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Named {
    #[serde(deserialize_with = "of_text")]
    Capture(Pattern),
    #[serde(deserialize_with = "replacement")]
    Replace(Replacement),
    #[serde(deserialize_with = "of_text")]
    Keep(Pattern),
}

// each form is read with its own error, which an untagged one would lose
impl<'de> Deserialize<'de> for Step {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Step, D::Error> {
        let written = Value::deserialize(d)?;
        let read = if written.get("from").is_some() {
            part(&written, "").map(Step::Part)
        } else {
            part(&written, "").map(|named| match named {
                Named::Capture(re) => Step::Capture(re),
                Named::Replace(replacement) => Step::Replace(replacement),
                Named::Keep(re) => Step::Keep(re),
            })
        };
        read.map_err(serde::de::Error::custom)
    }
}

/// An expression of a step.
#[derive(Deserialize)]
struct Text(#[serde(deserialize_with = "of_text")] Pattern);

pub(crate) fn replacement<'de, D: Deserializer<'de>>(d: D) -> Result<Replacement, D::Error> {
    let (Text(pattern), with) = <(Text, String)>::deserialize(d)?;
    Replacement::new(pattern, with).map_err(|e| serde::de::Error::custom(refused_at("/1", e)))
}

/// `item` through `steps`, in order: the items it gives, `None` for each that became invalid.
pub fn run(steps: &[Step], item: Traced) -> Vec<Option<Traced>> {
    let mut items = vec![Some(item)];
    for step in steps {
        items = items.into_iter().flat_map(|x| x.map_or_else(|| vec![None], |x| step.apply(x))).collect();
    }
    items
}

impl Step {
    fn apply(&self, item: Traced) -> Vec<Option<Traced>> {
        match self {
            Step::Capture(re) => re.firsts_or_wholes(&item.text).map(|m| Some(item.part(m.range()))).collect(),
            Step::Replace(replacement) => vec![Some(replacement.all(&item))],
            Step::Keep(re) => vec![re.is_match(&item.text).then_some(item)],
            Step::Part(part) => part.of(&item).into_iter().map(Some).collect(),
        }
    }
}
