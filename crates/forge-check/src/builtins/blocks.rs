//! The blocks of a file's lines (§6.2 `files`): `compare.blocks` (lines a comparison leaves
//! out) and `names.within` (lines names are read in), compiled from [`forge_packs::files::Block`]:
//! from a line matching `from` through one matching `through`, until (before) one matching
//! `until`, or while `balance`'s brackets are open.

use regex::Regex;

/// How a block ends.
pub(super) enum End {
    Through(Regex),
    Until(Regex),
    Balance(char, char),
}

/// A block, compiled.
pub(super) struct Block {
    pub from: Regex,
    pub end: End,
}

/// The occurrences of `c` in a line.
pub(super) fn count(l: &str, c: char) -> i64 {
    l.matches(c).count() as i64
}

impl Block {
    /// None: a pattern that does not compile, or no end.
    pub fn of(b: &forge_packs::files::Block) -> Option<Block> {
        let re = |s: &str| Regex::new(s).ok();
        let end = if let Some(t) = &b.through {
            End::Through(re(t)?)
        } else if let Some(u) = &b.until {
            End::Until(re(u)?)
        } else {
            let mut cs = b.balance.as_deref()?.chars();
            End::Balance(cs.next()?, cs.next()?)
        };
        Some(Block {
            from: re(&b.from)?,
            end,
        })
    }

    /// Its occurrences in `lines`: their first and last line indexes.
    pub fn ranges(&self, lines: &[&str]) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < lines.len() {
            if !self.from.is_match(lines[i]) {
                i += 1;
                continue;
            }
            let start = i;
            let last = match &self.end {
                End::Through(re) => (i..lines.len())
                    .find(|&j| re.is_match(lines[j]))
                    .unwrap_or(lines.len() - 1),
                End::Until(re) => (i + 1..lines.len())
                    .find(|&j| re.is_match(lines[j]))
                    .map_or(lines.len() - 1, |j| j - 1),
                End::Balance(o, c) => {
                    let mut depth = 0;
                    let mut j = i;
                    loop {
                        depth += count(lines[j], *o) - count(lines[j], *c);
                        if depth <= 0 || j + 1 == lines.len() {
                            break j;
                        }
                        j += 1;
                    }
                }
            };
            out.push((start, last));
            i = last.max(start) + 1;
        }
        out
    }
}
