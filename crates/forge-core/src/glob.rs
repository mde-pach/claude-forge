//! The one glob dialect (spec 03 Formats, spec 04): `**/` zero or more directories, `*` a run of characters, `?` one
//! character, `[0-9]` / `[!x]` one character of a class, nested `{a,b}` alternatives; a leading `!` excludes in
//! [`Globs`]; a glob ending in `/` matches a directory holding the file, at every site ([`Glob::is_match`]). Globs
//! match `/`-separated paths as whole strings.
//!
//! `*` and `?` stay within one path segment everywhere (spec 03 Formats; 04.96 for permission paths); only `**`
//! crosses `/`. One choice is explicit in a [`Dialect`], never implied by the call site: [`Hidden`], whether
//! wildcards may match into a hidden segment (one starting with `.`). Spec 03: at every site that matches repository
//! files they may not ([`Dialect::FILES`]); a hidden segment is reached only by naming it literally (03.16), and that
//! literal opens the segment for that glob alone: each glob of a list is judged on its own. A glob of names (a
//! language's file names, 03.39) and a glob of this machine's paths ([`expand`]: launch candidates, environment
//! folders, `kept_by`) match hidden names too ([`Dialect::NAMES`]).
//!
//! A glob that fails to compile is an error at construction: it never silently matches nothing (or the empty path).
//!
//! A glob compiles to a linear-time regex. The hidden-segment rule needs a lookahead, which only a backtracking
//! engine runs; it can only refuse a path that has a hidden segment, so such paths alone are matched by a second,
//! guarded regex.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// Whether wildcards match into hidden segments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hidden {
    /// A wildcard never matches a segment starting with `.`; such a segment must be written literally.
    Skipped,
    /// Wildcards match hidden segments like any other.
    Matched,
}

/// How a glob is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Dialect {
    /// Whether wildcards reach hidden segments.
    pub hidden: Hidden,
}

impl Dialect {
    /// Repository file globs (conditions, roles, setups, rule scopes; spec 03 and 04).
    pub const FILES: Dialect = Dialect { hidden: Hidden::Skipped };
    /// Globs of names and of this machine's paths: a wildcard matches a hidden name too (03.39, 03.67, 06.123).
    pub const NAMES: Dialect = Dialect { hidden: Hidden::Matched };
}

/// A glob that does not compile.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid glob {pattern:?}: {reason}")]
pub struct GlobError {
    /// The glob.
    pub pattern: String,
    /// Why it does not compile.
    pub reason: String,
}

#[derive(Debug, Clone)]
enum Matcher {
    Literal,
    Regex {
        /// The glob without the hidden-segment guards: exact for a path with no hidden segment.
        plain: regex::Regex,
        /// The glob with them, when its dialect skips hidden segments and it has a wildcard a guard applies to.
        guarded: Option<fancy_regex::Regex>,
    },
}

/// One compiled glob.
#[derive(Debug, Clone)]
pub struct Glob {
    pattern: String,
    dialect: Dialect,
    /// The literal text every match ends with (after the last wildcard): checked before the regex runs.
    tail: usize,
    /// The length of the literal directory it was anchored under ([`Glob::anchored`]); the matcher matches the rest.
    base: usize,
    matcher: Matcher,
}

impl Glob {
    /// Compiles `pattern` in `dialect`. A process compiles each (pattern, dialect) once: packs repeat the same
    /// globs across many items, and a compiled glob is cheap to clone.
    pub fn new(pattern: &str, dialect: Dialect) -> Result<Glob, GlobError> {
        static COMPILED: OnceLock<Mutex<HashMap<(String, Dialect), Glob>>> = OnceLock::new();
        let compiled = COMPILED.get_or_init(Mutex::default);
        let key = (pattern.to_owned(), dialect);
        if let Some(glob) = compiled.lock().ok().and_then(|map| map.get(&key).cloned()) {
            return Ok(glob);
        }
        let glob = Glob::compile(pattern, dialect)?;
        if let Ok(mut map) = compiled.lock() {
            map.insert(key, glob.clone());
        }
        Ok(glob)
    }

    fn compile(pattern: &str, dialect: Dialect) -> Result<Glob, GlobError> {
        let matcher = if has_wildcard(pattern) {
            let chars: Vec<char> = pattern.chars().collect();
            let error = |reason: String| GlobError { pattern: pattern.to_owned(), reason };
            let plain = Compiler { dialect: Dialect { hidden: Hidden::Matched }, guards: false }
                .source(&chars, true)
                .map_err(error)?;
            let plain = regex::Regex::new(&format!("^{plain}$")).map_err(|e| error(e.to_string()))?;
            let guarded = Compiler { dialect, guards: true }.source(&chars, true).map_err(error)?;
            let guarded = if guarded.contains(GUARD) {
                Some(fancy_regex::Regex::new(&format!("^{guarded}$")).map_err(|e| error(e.to_string()))?)
            } else {
                None
            };
            Matcher::Regex { plain, guarded }
        } else {
            Matcher::Literal
        };
        // `**/` matches no directory at all: the `/` after it is not part of every match.
        let after = pattern.rfind(['*', '?', '[', ']', '{', '}']).map_or(0, |i| i + 1);
        let after =
            if pattern[..after].ends_with("**") && pattern[after..].starts_with('/') { after + 1 } else { after };
        let tail = pattern.len() - after;
        Ok(Glob { pattern: pattern.to_owned(), dialect, tail, base: 0, matcher })
    }

    /// This glob under the directory `dir`, written `dir/<glob>`: `dir` is literal, so it cannot fail.
    pub fn anchored(&self, dir: &str) -> Glob {
        let pattern = format!("{dir}/{}", self.pattern);
        Glob {
            base: pattern.len() - self.pattern.len() + self.base,
            pattern,
            dialect: self.dialect,
            tail: self.tail,
            matcher: self.matcher.clone(),
        }
    }

    /// Whether `path` matches; a glob ending in `/` matches when it matches a directory holding `path` (spec 03
    /// Formats). A match that exceeds the regex engine's backtracking limit counts as no match.
    pub fn is_match(&self, path: &str) -> bool {
        if self.pattern.ends_with('/') {
            path.match_indices('/').any(|(i, _)| self.matches_whole(&path[..=i]))
        } else {
            self.matches_whole(path)
        }
    }

    /// Whether `path`, as a whole, matches.
    fn matches_whole(&self, path: &str) -> bool {
        let (Some(dir), Some(rest)) = (path.get(..self.base), path.get(self.base..)) else {
            return false;
        };
        dir == &self.pattern[..self.base]
            && rest.ends_with(&self.pattern[self.pattern.len() - self.tail..])
            && match &self.matcher {
                Matcher::Literal => &self.pattern[self.base..] == rest,
                Matcher::Regex { guarded: Some(g), .. } if has_hidden_segment(rest) => {
                    g.is_match(rest).unwrap_or(false)
                }
                Matcher::Regex { plain, .. } => plain.is_match(rest),
            }
    }

    /// The glob as written.
    pub fn as_str(&self) -> &str {
        &self.pattern
    }

    /// Whether it has no wildcard: it names one path.
    pub fn is_literal(&self) -> bool {
        matches!(self.matcher, Matcher::Literal)
    }
}

/// Pack data writes a glob of repository files as text; one that does not compile is refused where it is read (a
/// load issue).
impl<'de> serde::Deserialize<'de> for Glob {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Glob, D::Error> {
        Glob::new(&String::deserialize(d)?, Dialect::FILES).map_err(serde::de::Error::custom)
    }
}

/// Two globs are equal when they are written the same in the same dialect: they match the same paths.
impl PartialEq for Glob {
    fn eq(&self, other: &Glob) -> bool {
        self.pattern == other.pattern && self.dialect == other.dialect
    }
}

impl Eq for Glob {}

impl std::fmt::Display for Glob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.pattern)
    }
}

/// Whether a path has a segment starting with `.`: the only paths the hidden-segment guards can refuse.
fn has_hidden_segment(path: &str) -> bool {
    path.starts_with('.') || path.contains("/.")
}

/// Whether a text is a glob rather than one literal path: it has a wildcard (`*`, `?`, a class `[…]` or
/// alternatives `{a,b}`, spec 03 Formats). Every site asks this one question.
pub fn has_wildcard(pattern: &str) -> bool {
    pattern.contains(['*', '?', '[', '{'])
}

/// The paths on this machine `pattern` matches: a path relative to `base` (or absolute) whose segments are each a
/// glob of one name ([`Dialect::NAMES`]: hidden names too). Matches come in name order, so every machine chooses
/// alike; a literal path is itself when it exists. A segment that does not compile matches nothing.
pub fn expand(base: &Path, pattern: &str) -> Vec<PathBuf> {
    let start = if pattern.starts_with('/') { PathBuf::from("/") } else { base.to_path_buf() };
    let mut found = vec![start];
    for seg in pattern.split('/').filter(|s| !s.is_empty() && *s != ".") {
        if !has_wildcard(seg) {
            found.iter_mut().for_each(|p| p.push(seg));
            continue;
        }
        let Ok(glob) = Glob::new(seg, Dialect::NAMES) else { return Vec::new() };
        found = found
            .iter()
            .flat_map(|dir| {
                let mut names: Vec<String> = std::fs::read_dir(dir)
                    .into_iter()
                    .flatten()
                    .filter_map(|e| e.ok()?.file_name().into_string().ok())
                    .filter(|n| glob.is_match(n))
                    .collect();
                names.sort();
                names.into_iter().map(|n| dir.join(n)).collect::<Vec<_>>()
            })
            .collect();
    }
    found.retain(|p| p.exists());
    found
}

/// The one match rule of a pattern list (spec 03 Formats, 04.7): an item matches when some including entry matches
/// it and no excluding (`!`) entry does, whatever their order. An empty list, or one of exclusions only, matches
/// nothing.
pub fn list_matches<E>(entries: &[E], polarity: impl Fn(&E) -> Polarity, mut hit: impl FnMut(&E) -> bool) -> bool {
    let mut included = false;
    for e in entries {
        match polarity(e) {
            Polarity::Exclude if hit(e) => return false,
            Polarity::Include if !included => included = hit(e),
            Polarity::Exclude | Polarity::Include => {}
        }
    }
    included
}

/// Whether a list entry adds to or removes from what the list matches (a leading `!` removes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Polarity {
    /// The entry adds what it matches.
    Include,
    /// The entry (`!glob`) removes what it matches.
    Exclude,
}

/// One glob of a list.
#[derive(Debug, Clone)]
pub struct GlobEntry {
    /// Whether it adds or removes.
    pub polarity: Polarity,
    /// The glob, without its `!`.
    pub glob: Glob,
}

impl GlobEntry {
    /// One written entry of a list: `!glob` excludes, any other includes.
    pub fn parse(text: &str, dialect: Dialect) -> Result<GlobEntry, GlobError> {
        Ok(match text.strip_prefix('!') {
            Some(x) => GlobEntry { polarity: Polarity::Exclude, glob: Glob::new(x, dialect)? },
            None => GlobEntry { polarity: Polarity::Include, glob: Glob::new(text, dialect)? },
        })
    }
}

/// A list of globs where `!glob` entries exclude: a path matches when it matches an including entry and no
/// excluding one. The patterns stay readable, for an evaluator that gives a trailing `/` its directory meaning.
#[derive(Debug, Clone, Default)]
pub struct Globs {
    entries: Vec<GlobEntry>,
}

impl Globs {
    /// Compiles every pattern in `dialect`.
    pub fn new<S: AsRef<str>>(patterns: &[S], dialect: Dialect) -> Result<Globs, GlobError> {
        let entries = patterns.iter().map(|p| GlobEntry::parse(p.as_ref(), dialect)).collect::<Result<_, _>>()?;
        Ok(Globs { entries })
    }

    /// The list of these entries.
    pub fn from_entries(entries: Vec<GlobEntry>) -> Globs {
        Globs { entries }
    }

    /// The entries, in written order.
    pub fn entries(&self) -> &[GlobEntry] {
        &self.entries
    }

    /// Whether `path` matches an including entry and no excluding one. An empty list matches nothing.
    pub fn is_match(&self, path: &str) -> bool {
        list_matches(&self.entries, |e| e.polarity, |e| e.glob.is_match(path))
    }

    /// Whether the list has no including entry.
    pub fn is_empty(&self) -> bool {
        !self.entries.iter().any(|e| e.polarity == Polarity::Include)
    }

    /// The patterns as written (with their `!`).
    pub fn patterns(&self) -> impl Iterator<Item = String> + '_ {
        self.entries.iter().map(|e| match e.polarity {
            Polarity::Include => e.glob.as_str().to_owned(),
            Polarity::Exclude => format!("!{}", e.glob.as_str()),
        })
    }
}

/// The hidden-segment guard.
const GUARD: &str = r"(?!\.)";

struct Compiler {
    dialect: Dialect,
    /// Whether the regex may use lookaheads (the backtracking engine): else a class excludes `/` by intersection.
    guards: bool,
}

impl Compiler {
    /// [`GUARD`] before a wildcard that starts a segment, when hidden segments are skipped.
    fn guard(&self, seg_start: bool) -> &'static str {
        if seg_start && self.dialect.hidden == Hidden::Skipped { GUARD } else { "" }
    }

    /// A segment that is not hidden (when hidden segments are skipped), possibly empty.
    fn any_segment(&self) -> String {
        format!("{}[^/]*", self.guard(true))
    }

    /// Regex source for `g`; `seg_start` says whether `g` starts at the beginning of a path segment. A `[` or `{`
    /// that is not closed is an error: the text is a pattern (it has a wildcard), and not a valid one.
    fn source(&self, g: &[char], mut seg_start: bool) -> Result<String, String> {
        let mut out = String::new();
        let mut i = 0;
        while i < g.len() {
            let (regex, len, next_seg_start) = match g[i] {
                '*' => self.stars(g, i, seg_start),
                '?' => (format!("{}[^/]", self.guard(seg_start)), 1, false),
                '[' => self.class(g, i, seg_start).ok_or("a `[` that is not closed")?,
                '{' => self.alternatives(g, i, seg_start)?.ok_or("a `{` that is not closed")?,
                '/' => ("/".to_owned(), 1, true),
                other => literal(other),
            };
            out.push_str(&regex);
            i += len;
            seg_start = next_seg_start;
        }
        Ok(out)
    }

    /// The run of `*` at `i`: `**/` is zero or more directories, `**` any run crossing `/` (a segment it enters
    /// must not be hidden), `*` any run within the segment.
    fn stars(&self, g: &[char], i: usize, seg_start: bool) -> Piece {
        let n = g[i..].iter().take_while(|&&c| c == '*').count();
        if n >= 2 && seg_start && g.get(i + n) == Some(&'/') {
            return (format!("(?:{}/)*", self.any_segment()), n + 1, true);
        }
        let run = if n >= 2 { format!("(?:[^/]|/{})*", self.guard(true)) } else { "[^/]*".to_owned() };
        (format!("{}{run}", self.guard(seg_start)), n, false)
    }

    /// The `[…]` class at `i` (`!` or `^` negates), or `None` when it is not closed.
    fn class(&self, g: &[char], i: usize, seg_start: bool) -> Option<Piece> {
        let end = g.iter().skip(i + 2).position(|&x| x == ']')? + i + 2;
        let body = &g[i + 1..end];
        let (negated, body) = match body.first() {
            Some('!' | '^') => ("^", &body[1..]),
            _ => ("", body),
        };
        let body: String = body
            .iter()
            .map(
                |&ch| if matches!(ch, '\\' | ']' | '^' | '[' | '&' | '~') { format!("\\{ch}") } else { ch.to_string() },
            )
            .collect();
        let class = if self.guards { format!("(?!/)[{negated}{body}]") } else { format!("[[{negated}{body}]&&[^/]]") };
        Some((format!("{}{class}", self.guard(seg_start)), end + 1 - i, false))
    }

    /// The `{a,b}` alternatives at `i` (nested braces kept whole), or `None` when it is not closed. The text after
    /// starts a segment when every alternative ends with `/`.
    fn alternatives(&self, g: &[char], i: usize, seg_start: bool) -> Result<Option<Piece>, String> {
        let mut alts = Vec::new();
        let mut depth = 0;
        let mut start = i + 1;
        for (k, &c) in g.iter().enumerate().skip(i + 1) {
            match c {
                '{' => depth += 1,
                '}' if depth > 0 => depth -= 1,
                '}' => {
                    alts.push(&g[start..k]);
                    let parts: Vec<String> =
                        alts.iter().map(|a| self.source(a, seg_start)).collect::<Result<_, _>>()?;
                    let next_seg_start = alts.iter().all(|a| a.last() == Some(&'/'));
                    return Ok(Some((format!("(?:{})", parts.join("|")), k + 1 - i, next_seg_start)));
                }
                ',' if depth == 0 => {
                    alts.push(&g[start..k]);
                    start = k + 1;
                }
                _ => {}
            }
        }
        Ok(None)
    }
}

/// A piece of regex source, the number of glob characters it stands for, and whether the text after it starts a
/// path segment.
type Piece = (String, usize, bool);

/// `c` matched as itself.
fn literal(c: char) -> Piece {
    let mut buf = [0u8; 4];
    (fancy_regex::escape(c.encode_utf8(&mut buf)).into_owned(), 1, false)
}
