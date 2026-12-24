//! The lines of a text: git's Myers diff with its line heuristics, the one diff that says which lines a change added
//! or removed (08.12); a line's number; the logical lines of a file whose lines continue.

use std::ops::Range;

use imara_diff::{Algorithm, BasicLineDiffPrinter, Diff, InternedInput, UnifiedDiffConfig};

/// The diff of `input`, its hunks placed as git places them.
fn diff(input: &InternedInput<&str>) -> Diff {
    let mut diff = Diff::compute(Algorithm::Myers, input);
    diff.postprocess_lines(input);
    diff
}

/// The lines `now` changed against `before`: each hunk's lines of `before` (removed) and of `now` (added), as
/// 0-based ranges.
pub fn hunks(before: &str, now: &str) -> Vec<(Range<u32>, Range<u32>)> {
    let input = InternedInput::new(before, now);
    diff(&input).hunks().map(|h| (h.before, h.after)).collect()
}

/// The unified diff turning `before` into `after` (`None`: no file): `--- a/<name>`, `+++ b/<name>` and the hunks.
pub fn unified(name: &str, before: Option<&str>, after: Option<&str>) -> String {
    let side =
        |text: Option<&str>, prefix: &str| text.map_or_else(|| "/dev/null".to_owned(), |_| format!("{prefix}/{name}"));
    let input = InternedInput::new(before.unwrap_or_default(), after.unwrap_or_default());
    let printer = BasicLineDiffPrinter(&input.interner);
    let hunks = diff(&input).unified_diff(&printer, UnifiedDiffConfig::default(), &input).to_string();
    format!("--- {}\n+++ {}\n{hunks}", side(before, "a"), side(after, "b"))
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

/// How `text` ends its lines: as its first one does.
fn ending(text: &str) -> &'static str {
    match text.split_once('\n') {
        Some((first, _)) if first.ends_with('\r') => "\r\n",
        _ => "\n",
    }
}

/// `text` with its lines `at` (from 0) replaced by `with`: the other lines keep their bytes, the new ones end as
/// `text`'s lines do.
pub fn splice<S: AsRef<str>>(text: &str, at: Range<usize>, with: &[S]) -> String {
    let all: Vec<&str> = text.split_inclusive('\n').collect();
    let (from, to) = (at.start.min(all.len()), at.end.min(all.len()));
    let ending = ending(text);
    let mut out = all[..from].concat();
    if !with.is_empty() && !out.is_empty() && !out.ends_with('\n') {
        out.push_str(ending);
    }
    for line in with {
        out.push_str(line.as_ref());
        out.push_str(ending);
    }
    out.push_str(&all[to..].concat());
    out
}

/// `text`, written with `\n`, with the line endings of `original`.
pub fn with_endings_of(original: &str, text: String) -> String {
    if ending(original) == "\r\n" { text.replace('\n', "\r\n") } else { text }
}

/// The number, from 1, of the line at `index` (from 0).
pub fn number(index: usize) -> u32 {
    u32::try_from(index + 1).unwrap_or(u32::MAX)
}

/// The number, from 1, of the line holding the byte `offset` of `text`.
pub fn at_offset(text: &str, offset: usize) -> u32 {
    number(text.as_bytes()[..offset.min(text.len())].iter().filter(|b| **b == b'\n').count())
}

/// One logical line: its text, and where each of the file's lines it joins starts in it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Logical {
    /// The text.
    pub text: String,
    /// Each joined line's offset in `text` and its number, from 1.
    starts: Vec<(usize, u32)>,
}

impl Logical {
    /// The number, from 1, of the file's line holding the byte `offset` of the text.
    pub fn line_at(&self, offset: usize) -> u32 {
        self.starts.iter().take_while(|(start, _)| *start <= offset).last().map_or(1, |(_, line)| *line)
    }

    fn join(&mut self, part: &str, line: u32) {
        if !self.text.is_empty() {
            self.text.push(' ');
        }
        self.starts.push((self.text.len(), line));
        self.text.push_str(part);
    }
}

/// The logical lines of `text`, blank ones left out: a line `continued` says where its text ends goes on with the
/// next one, joined by a space; the lines `comment` takes are left out, between continued lines too.
pub fn logical(text: &str, comment: impl Fn(&str) -> bool, continued: impl Fn(&str) -> Option<usize>) -> Vec<Logical> {
    let mut out = Vec::new();
    let mut current = Logical::default();
    for (i, line) in text.lines().enumerate().filter(|(_, l)| !comment(l)) {
        let end = continued(line);
        current.join(&line[..end.unwrap_or(line.len())], number(i));
        if end.is_none() {
            out.push(std::mem::take(&mut current));
        }
    }
    out.push(current);
    out.retain(|l| !l.text.trim().is_empty());
    out
}
