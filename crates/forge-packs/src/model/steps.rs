//! A part of a text, cut out of it in steps: each value found knows the line of the file it comes from ([`Traced`]). A
//! role's values, an ecosystem's ranges, the names a file declares, the lines a package read or a comparison takes and
//! the codes an operation lists are all read here.

use std::ops::Range;

use forge_core::lines::Traced;
use forge_core::pattern::Replacement;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};

use crate::fields::refused_at;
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

/// A part of a text: from a line matching `from` to its end, else to the end of the text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "Block", into = "Block")]
#[schemars(with = "Block", rename = "Block")]
pub struct Part {
    /// Its first line.
    pub from: Pattern,
    /// Its end.
    pub end: End,
}

/// A block as written: `from`, then `through`, `until` or `balance`, one of them.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Block {
    from: Pattern,
    through: Option<Pattern>,
    until: Option<Pattern>,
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
            _ => return Err("a block ends by through, until or balance, one of them".to_owned()),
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

    /// Each such part of `text`, without the ending of its last line.
    pub fn of(&self, text: &Traced) -> Vec<Traced> {
        let ends = text.text.match_indices('\n').map(|(i, _)| i + 1);
        let starts: Vec<usize> = std::iter::once(0).chain(ends).collect();
        let lines: Vec<&str> = text.text.lines().collect();
        let bytes = |r: Range<usize>| starts[r.start]..starts[r.end - 1] + lines[r.end - 1].len();
        self.ranges(&lines).into_iter().map(|r| text.part(bytes(r))).collect()
    }
}

/// The occurrences of `c` in a line.
fn count(l: &str, c: char) -> i64 {
    i64::try_from(l.matches(c).count()).unwrap_or(i64::MAX)
}

/// One step an item goes through.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum Step {
    /// Each match's first group (else the whole match) is an item; an item with no match is dropped.
    Capture(Pattern),
    /// Every match is replaced (`[pattern, text]`, where `$1` names a group).
    #[serde(deserialize_with = "replacement")]
    #[schemars(with = "(Pattern, String)")]
    Replace(Replacement),
    /// An item that does not match is invalid.
    Keep(Pattern),
    /// Each such part of an item is one; no steps written today say it, `names` does by its `within`.
    #[serde(skip)]
    Part(Part),
}

fn replacement<'de, D: Deserializer<'de>>(d: D) -> Result<Replacement, D::Error> {
    let (pattern, with) = <(Pattern, String)>::deserialize(d)?;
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
