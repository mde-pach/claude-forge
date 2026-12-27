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

/// [`hunks`] of lines given one by one.
fn hunks_of<'t>(
    before: impl Iterator<Item = &'t str>,
    now: impl Iterator<Item = &'t str>,
) -> Vec<(Range<usize>, Range<usize>)> {
    let mut input = InternedInput::default();
    input.update_before(before);
    input.update_after(now);
    let at = |r: Range<u32>| r.start as usize..r.end as usize;
    diff(&input).hunks().map(|h| (at(h.before), at(h.after))).collect()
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

/// A line's own ending: `""` for a last line without one.
fn ending(line: &str) -> &str {
    &line[line.trim_end_matches('\n').trim_end_matches('\r').len()..]
}

/// How a line put before the line `at` (from 0) of `all` ends: as the line before it does, else the next one with an
/// ending.
fn ending_at<'t>(all: &[&'t str], at: usize) -> &'t str {
    let (before, after) = all.split_at(at.min(all.len()));
    let ended = |l: &&'t str| Some(ending(l)).filter(|e| !e.is_empty());
    before.iter().rev().find_map(ended).or_else(|| after.iter().find_map(ended)).unwrap_or("\n")
}

/// How a line put at the byte `offset` of `text` ends: as its neighbours do.
pub fn ending_near(text: &str, offset: usize) -> &str {
    let all: Vec<&str> = text.split_inclusive('\n').collect();
    ending_at(&all, text[..offset].matches('\n').count() + 1)
}

/// `text` with its lines `at` (from 0) replaced by `with`: the other lines keep their bytes, the new ones end as
/// their neighbours do.
pub fn splice<S: AsRef<str>>(text: &str, at: Range<usize>, with: &[S]) -> String {
    let all: Vec<&str> = text.split_inclusive('\n').collect();
    let (from, to) = (at.start.min(all.len()), at.end.min(all.len()));
    let ending = ending_at(&all, from);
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

/// The byte order mark a file may start with.
const BOM: char = '\u{feff}';

/// `text`, made from `original` by an editor that ends lines in its own way, with the lines both hold as `original`
/// writes them, its byte order mark too: a line's ending is the file's, and a new line ends as its neighbours do.
pub fn with_endings_of(original: &str, text: String) -> String {
    let (mark, original) = match original.strip_prefix(BOM) {
        Some(rest) => (&original[..BOM.len_utf8()], rest),
        None => ("", original),
    };
    let old: Vec<&str> = original.split_inclusive('\n').collect();
    let new: Vec<&str> = text.strip_prefix(BOM).unwrap_or(&text).split_inclusive('\n').collect();
    let bare = |l: &&str| l.len() - ending(l).len();
    let changed = hunks_of(old.iter().map(|l| &l[..bare(l)]), new.iter().map(|l| &l[..bare(l)]));
    let mut out = mark.to_owned();
    let (mut o, mut n) = (0, 0);
    for (gone, added) in changed.into_iter().chain([(old.len()..old.len(), new.len()..new.len())]) {
        while n < added.start {
            // a line both hold: only a last one without an ending, which is not last any more, gets one
            out.push_str(old[o]);
            if ending(old[o]).is_empty() && n + 1 < new.len() {
                out.push_str(ending_at(&old, o));
            }
            (o, n) = (o + 1, n + 1);
        }
        for line in &new[added.clone()] {
            out.push_str(&line[..bare(line)]);
            if !ending(line).is_empty() {
                out.push_str(ending_at(&old, o));
            }
        }
        (o, n) = (gone.end, added.end);
    }
    out
}

/// The two sides of a text git left in conflict (`<<<<<<<`, `=======`, `>>>>>>>`), each whole; `None` when it holds no
/// conflict.
pub fn sides(text: &str) -> Option<[String; 2]> {
    #[derive(Clone, Copy, PartialEq)]
    enum In {
        Both,
        Ours,
        Base,
        Theirs,
    }
    let marks = |line: &str, mark: &str| {
        line.strip_prefix(mark).is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\r', '\n']))
    };
    let (mut ours, mut theirs, mut now, mut found) = (String::new(), String::new(), In::Both, false);
    for line in text.split_inclusive('\n') {
        now = match now {
            In::Both if marks(line, "<<<<<<<") => In::Ours,
            In::Ours if marks(line, "|||||||") => In::Base,
            In::Ours | In::Base if marks(line, "=======") => In::Theirs,
            In::Theirs if marks(line, ">>>>>>>") => {
                found = true;
                In::Both
            }
            _ => {
                if matches!(now, In::Both | In::Ours) {
                    ours.push_str(line);
                }
                if matches!(now, In::Both | In::Theirs) {
                    theirs.push_str(line);
                }
                continue;
            }
        };
    }
    (found && now == In::Both).then_some([ours, theirs])
}

/// The number, from 1, of the line at `index` (from 0).
pub fn number(index: usize) -> u32 {
    u32::try_from(index + 1).unwrap_or(u32::MAX)
}

/// The number, from 1, of the line holding the byte `offset` of `text`.
pub fn at_offset(text: &str, offset: usize) -> u32 {
    number(text.as_bytes()[..offset.min(text.len())].iter().filter(|b| **b == b'\n').count())
}

/// A text taken or made from a file's, which knows the file's line each of its own comes from: a part of it, its lines
/// joined, or it with some of it replaced.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Traced {
    /// The text.
    pub text: String,
    /// Where the lines of the file start in `text`, each with its number, from 1.
    starts: Vec<(usize, u32)>,
}

impl Traced {
    /// The whole text of a file.
    pub fn of(text: &str) -> Traced {
        let ends = text.match_indices('\n').map(|(i, _)| i + 1);
        let starts = std::iter::once(0).chain(ends).enumerate().map(|(i, at)| (at, number(i))).collect();
        Traced { text: text.to_owned(), starts }
    }

    /// The number, from 1, of the file's line holding the byte `offset` of the text.
    pub fn line_at(&self, offset: usize) -> u32 {
        let next = self.starts.partition_point(|(start, _)| *start <= offset);
        next.checked_sub(1).map_or(1, |i| self.starts[i].1)
    }

    /// The number, from 1, of the file's line it starts on.
    pub fn line(&self) -> u32 {
        self.line_at(0)
    }

    /// The bytes `range` of it.
    pub fn part(&self, range: Range<usize>) -> Traced {
        let mut out = Traced::default();
        out.push(self, range);
        out
    }

    /// Adds the bytes `range` of `from`, on the lines they are on there.
    pub(crate) fn push(&mut self, from: &Traced, range: Range<usize>) {
        let at = self.text.len();
        self.starts.push((at, from.line_at(range.start)));
        let first = from.starts.partition_point(|(start, _)| *start <= range.start);
        let inside = from.starts[first..].iter().take_while(|(start, _)| *start < range.end);
        self.starts.extend(inside.map(|(start, line)| (at + start - range.start, *line)));
        self.text.push_str(&from.text[range]);
    }

    /// Adds `text`, written on the line `line` of the file.
    pub(crate) fn push_at(&mut self, text: &str, line: u32) {
        self.starts.push((self.text.len(), line));
        self.text.push_str(text);
    }
}

/// The logical lines of `text`, blank ones left out: a line `continued` says where its text ends goes on with the
/// next one, joined by a space; the lines `comment` takes are left out, between continued lines too.
pub fn logical(text: &str, comment: impl Fn(&str) -> bool, continued: impl Fn(&str) -> Option<usize>) -> Vec<Traced> {
    let mut out = Vec::new();
    let mut current = Traced::default();
    for (i, line) in text.lines().enumerate().filter(|(_, l)| !comment(l)) {
        let end = continued(line);
        if !current.text.is_empty() {
            current.text.push(' ');
        }
        current.push_at(&line[..end.unwrap_or(line.len())], number(i));
        if end.is_none() {
            out.push(std::mem::take(&mut current));
        }
    }
    out.push(current);
    out.retain(|l| !l.text.trim().is_empty());
    out
}
