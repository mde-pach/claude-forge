//! Line diffs (08.12): git's Myers diff with its line heuristics, the one diff that says which lines a change added
//! or removed.

use std::ops::Range;

use imara_diff::{Algorithm, Diff, InternedInput};

/// The lines `now` changed against `before`: each hunk's lines of `before` (removed) and of `now` (added), as
/// 0-based ranges.
pub fn hunks(before: &str, now: &str) -> Vec<(Range<u32>, Range<u32>)> {
    let input = InternedInput::new(before, now);
    let mut diff = Diff::compute(Algorithm::Myers, &input);
    diff.postprocess_lines(&input);
    diff.hunks().map(|h| (h.before, h.after)).collect()
}

/// The lines of `before` that `now` removed.
pub fn removed<'t>(before: &'t str, now: &str) -> Vec<&'t str> {
    let lines: Vec<&str> = before.lines().collect();
    let mut out = Vec::new();
    for (gone, _) in hunks(before, now) {
        let (a, b) = (gone.start as usize, (gone.end as usize).min(lines.len()));
        out.extend(lines.get(a..b).unwrap_or_default());
    }
    out
}
