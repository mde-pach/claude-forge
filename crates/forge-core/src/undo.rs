//! The way back from an edited text to the one it was made from, kept by line: what each changed part was, and how to
//! find it again. A person may change the rest of the file meanwhile; a part they changed themselves is not found.

use serde::{Deserialize, Serialize};

use crate::hash::Sha256Hex;
use crate::lines::{ending_near, hunks};

/// One changed part of a text.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hunk {
    /// Its first line in the edited text (from 1).
    pub at: u32,
    /// How many lines it has there.
    pub lines: u32,
    /// The hash of these lines, their endings included.
    pub hash: Sha256Hex,
    /// The lines it was made from.
    pub was: String,
}

fn hash(lines: &[&str]) -> Sha256Hex {
    Sha256Hex::of_bytes(lines.concat().as_bytes())
}

fn size(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// What turns `after` back into `before`.
pub fn back(before: &str, after: &str) -> Vec<Hunk> {
    let old: Vec<&str> = before.split_inclusive('\n').collect();
    let new: Vec<&str> = after.split_inclusive('\n').collect();
    let hunk = |o: std::ops::Range<usize>, n: std::ops::Range<usize>| Hunk {
        at: size(n.start + 1),
        lines: size(n.len()),
        hash: hash(&new[n]),
        was: old[o].concat(),
    };
    let mut out: Vec<Hunk> = Vec::new();
    let mut end = 0;
    for (o, n) in hunks(before, after) {
        let (mut o, mut n) = (o.start as usize..o.end as usize, n.start as usize..n.end as usize);
        // lines only taken away have no place of their own: the line beside them, which both texts hold, is theirs
        if n.is_empty() && n.end < new.len() {
            (o.end, n.end) = (o.end + 1, n.end + 1);
        } else if n.is_empty() && n.start > end {
            (o.start, n.start) = (o.start - 1, n.start - 1);
        } else if n.is_empty() && !new.is_empty() {
            return vec![hunk(0..old.len(), 0..new.len())];
        }
        end = n.end;
        out.push(hunk(o, n));
    }
    out
}

/// `text` with each of `hunks` put back, wherever its lines are now; `None` when one is not there any more.
pub fn undone(text: &str, hunks: &[Hunk]) -> Option<String> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut out = String::new();
    // the first line not gone through; the last part found: where it was, where it is
    let (mut from, mut was, mut now) = (0, 0, 0);
    for h in hunks {
        let n = h.lines as usize;
        let last = lines.len().checked_sub(n)?;
        let place = (h.at as usize).checked_sub(1)?;
        let expected = (now + place).saturating_sub(was);
        let here = |i: &usize| hash(&lines[*i..*i + n]) == h.hash;
        let at = Some(expected)
            .filter(|i| (from..=last).contains(i) && here(i))
            .or_else(|| (from..=last).filter(here).min_by_key(|i| i.abs_diff(expected)))?;
        out.push_str(&lines[from..at].concat());
        out.push_str(&h.was);
        from = at + n;
        if from < lines.len() && !h.was.is_empty() && !h.was.ends_with('\n') {
            out.push_str(ending_near(text, 0));
        }
        (was, now) = (place, at);
    }
    out.push_str(&lines[from..].concat());
    Some(out)
}
