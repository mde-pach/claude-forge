//! The one glob dialect (spec 03 Formats, spec 04): `**/` zero or more directories, `*` a run of characters, `?` one
//! character, `[0-9]` / `[!x]` one character of a class, nested `{a,b}` alternatives; a leading `!` excludes in
//! [`Globs`]; a glob ending in `/` matches a directory holding the file, at every site ([`Glob::is_match`]). Globs
//! match `/`-separated paths as whole strings.
//!
//! `*` and `?` stay within one path segment everywhere (spec 03 Formats; 04.96 for permission paths); only `**`
//! crosses `/`. One choice is explicit in a [`Dialect`], never implied by the call site: whether
//! wildcards may match into a hidden segment (one starting with `.`). Spec 03: at every site that matches repository
//! files they may not ([`Dialect::Files`]); a hidden segment is reached only by naming it literally (03.16), and that
//! literal opens the segment for that glob alone: each glob of a list is judged on its own. A glob of names (a
//! language's file names, 03.39) and a glob of this machine's paths ([`expand`]: launch candidates, environment
//! folders, `kept_by`) match hidden names too ([`Dialect::Names`]).
//!
//! A glob that fails to compile is an error at construction: it never silently matches nothing (or the empty path).
//!
//! A glob is a linear-time regex, compiled on its first match: a run asks few of the packs' globs. The hidden-segment
//! rule needs a lookahead, which only a backtracking engine runs; it can only refuse a path that has a hidden
//! segment, so such paths alone are matched by a second, guarded regex.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use crate::template::{Braces, Hole, Template, TemplateError};

/// How a glob is read: whether its wildcards match a hidden segment (one starting with `.`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dialect {
    /// A glob of repository files (conditions, roles, setups, rule scopes; spec 03 and 04): they never do, such a
    /// segment must be written literally.
    Files,
    /// A glob of names or of this machine's paths: they do, as any other (03.39, 03.67, 06.123).
    Names,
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
    Regex(Arc<Engines>),
}

/// The expressions of a glob with a wildcard, each checked with the glob and compiled on its first match.
#[derive(Debug)]
struct Engines {
    /// The glob without the hidden-segment guards: exact for a path with no hidden segment.
    plain: String,
    /// The glob with them, when its dialect skips hidden segments and it has a wildcard a guard applies to.
    guarded: Option<String>,
    of_plain: OnceLock<regex::Regex>,
    of_guarded: OnceLock<fancy_regex::Regex>,
}

impl Engines {
    #[expect(clippy::disallowed_methods, reason = "a glob compiles into an engine here alone")]
    fn is_match(&self, path: &str) -> bool {
        const CHECKED: &str = "a glob whose syntax was checked compiles";
        match &self.guarded {
            Some(guarded) if has_hidden_segment(path) => {
                let engine = self.of_guarded.get_or_init(|| fancy_regex::Regex::new(guarded).expect(CHECKED));
                engine.is_match(path).unwrap_or(false)
            }
            _ => self.of_plain.get_or_init(|| regex::Regex::new(&self.plain).expect(CHECKED)).is_match(path),
        }
    }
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
            let plain = Compiler { dialect: Dialect::Names, guards: false }.source(&chars, true).map_err(error)?;
            let plain = format!("^{plain}$");
            regex_syntax::ast::parse::Parser::new().parse(&plain).map_err(|e| error(e.kind().to_string()))?;
            let guarded = Compiler { dialect, guards: true }.source(&chars, true).map_err(error)?;
            let guarded = guarded.contains(GUARD).then(|| format!("^{guarded}$"));
            let (of_plain, of_guarded) = (OnceLock::new(), OnceLock::new());
            Matcher::Regex(Arc::new(Engines { plain, guarded, of_plain, of_guarded }))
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
                Matcher::Regex(engines) => engines.is_match(rest),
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
        Glob::new(&String::deserialize(d)?, Dialect::Files).map_err(serde::de::Error::custom)
    }
}

/// Written as its text, so what holds one is kept in Forge's state and read back: a glob of repository files.
impl serde::Serialize for Glob {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.pattern)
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

/// What stands for a placeholder of a [`GlobTemplate`].
#[derive(Debug, Clone)]
pub enum Filling<'a> {
    /// A text (a directory, a name) that matches itself, whatever characters it holds.
    Text(Cow<'a, str>),
    /// A glob, whose wildcards stay wildcards (a project's own setting is one).
    Glob(&'a Glob),
}

/// A `{name}` in a glob that is no placeholder of its place, or a text that is no glob once filled.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GlobTemplateError {
    /// A placeholder the place does not define.
    #[error(transparent)]
    Placeholder(#[from] TemplateError),
    /// The text is no glob.
    #[error(transparent)]
    Glob(#[from] GlobError),
}

/// A glob with placeholders of the vocabulary `H` (`{dir}/**/*.py`), parsed once: `{a,b}` stays alternatives, and an
/// unknown `{name}` or a text that is no glob is an error there. Filling it cannot fail.
#[derive(Debug, Clone, PartialEq, Eq, schemars::JsonSchema)]
#[schemars(with = "String", inline, description = "", bound = "")]
pub struct GlobTemplate<H> {
    template: Template<H>,
    dialect: Dialect,
}

/// What stands for each placeholder while a template is checked: a character no pack writes.
const SAMPLE: char = '\u{f8ff}';

impl<H: Hole> GlobTemplate<H> {
    /// Reads `text` in `dialect`.
    pub fn parse(text: &str, dialect: Dialect) -> Result<GlobTemplate<H>, GlobTemplateError> {
        let template = Template::read(text, Braces::Alternatives)?;
        let sample: Vec<char> = template.fill(|_| Cow::Owned(SAMPLE.to_string())).chars().collect();
        let error = |reason: &str| GlobError { pattern: text.to_owned(), reason: reason.to_owned() };
        let mut i = 0;
        while i < sample.len() {
            let class = if sample[i] == '[' { class_end(&sample, i) } else { None };
            if class.is_some_and(|end| sample[i..end].contains(&SAMPLE)) {
                return Err(error("a placeholder inside a `[…]` class").into());
            }
            i = class.unwrap_or(i) + 1;
        }
        let sample: String = sample.into_iter().collect();
        Glob::compile(&sample, dialect).map_err(|e| error(&e.reason))?;
        Ok(GlobTemplate { template, dialect })
    }
}

impl<H> GlobTemplate<H> {
    /// The glob with each placeholder's value in its place. An empty value is no path segment (`{dir}/**` with `dir`
    /// empty is `**`); the template's leading and trailing `/` are kept (a trailing `/` is a directory glob's), and the
    /// leading `/` of an absolute directory.
    pub fn fill<'v>(&'v self, mut value: impl FnMut(&'v H) -> Filling<'v>) -> Glob {
        let mut first: Option<bool> = None;
        let filled = self.template.fill(|h| {
            let text = match value(h) {
                Filling::Text(t) => Cow::Owned(escape(&t)),
                Filling::Glob(g) => Cow::Borrowed(g.pattern.as_str()),
            };
            first.get_or_insert(text.starts_with('/'));
            text
        });
        let written = self.template.to_string();
        let body = filled.split('/').filter(|s| !s.is_empty()).collect::<Vec<_>>().join("/");
        let absolute = written.starts_with('/') || (self.template.opens_with_hole() && first == Some(true));
        let lead = if absolute { "/" } else { "" };
        let trail = if written.ends_with('/') && !body.is_empty() { "/" } else { "" };
        Glob::new(&format!("{lead}{body}{trail}"), self.dialect)
            .expect("a checked template filled with literal text and globs is a glob")
    }

    /// Its placeholders, in order, each as often as it is written.
    pub fn holes(&self) -> impl Iterator<Item = &H> {
        self.template.holes()
    }
}

/// Pack data writes a glob template of repository files as text, parsed as it is read.
impl<'de, H: Hole> serde::Deserialize<'de> for GlobTemplate<H> {
    #[expect(clippy::disallowed_methods, reason = "a glob compiles into an engine here alone")]
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<GlobTemplate<H>, D::Error> {
        GlobTemplate::parse(&String::deserialize(d)?, Dialect::Files).map_err(serde::de::Error::custom)
    }
}

impl<H> std::fmt::Display for GlobTemplate<H> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.template.fmt(f)
    }
}

/// The path `path` as an entry of a list of globs ([`Globs`]) that matches it alone: itself, unless a character of it
/// has a meaning there.
pub fn literal_path(path: &str) -> Cow<'_, str> {
    match path.strip_prefix('!') {
        Some(rest) => Cow::Owned(format!("{{!}}{}", escape(rest))),
        None if has_wildcard(path) => Cow::Owned(escape(path)),
        None => Cow::Borrowed(path),
    }
}

/// `text` as glob text that matches exactly it: each character with a meaning in a glob as a class of its own.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '*' | '?' | '[' | ']' | '{' | '}' | ',') {
            out.extend(['[', c, ']']);
        } else {
            out.push(c);
        }
    }
    out
}

/// Where the class opened by the `[` at `i` closes, when it does: its first character is one of it, a `]` too.
fn class_end(g: &[char], i: usize) -> Option<usize> {
    g.iter().skip(i + 2).position(|&x| x == ']').map(|n| n + i + 2)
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
/// glob of one name ([`Dialect::Names`]: hidden names too), `**` any folders (a link not followed). Matches come in
/// name order, so every machine chooses alike; a literal path is itself when it exists. A segment that does not
/// compile matches nothing.
pub fn expand(base: &Path, pattern: &str) -> Vec<PathBuf> {
    let start = if pattern.starts_with('/') { PathBuf::from("/") } else { base.to_path_buf() };
    let mut found = vec![start];
    for seg in pattern.split('/').filter(|s| !s.is_empty() && *s != ".") {
        if !has_wildcard(seg) {
            found.iter_mut().for_each(|p| p.push(seg));
            continue;
        }
        if seg == "**" {
            found = found.into_iter().flat_map(with_folders).collect();
            continue;
        }
        let Ok(glob) = Glob::new(seg, Dialect::Names) else { return Vec::new() };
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

/// `dir`, then every folder below it, each before its own.
fn with_folders(dir: PathBuf) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(&dir).into_iter().flatten().flatten();
    let folders = entries.filter(|e| e.file_type().is_ok_and(|t| t.is_dir()));
    let mut below: Vec<PathBuf> = folders.map(|e| e.path()).collect();
    below.sort();
    std::iter::once(dir).chain(below.into_iter().flat_map(with_folders)).collect()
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

impl Polarity {
    /// What the leading `!` of a written entry says, and the entry without it.
    pub fn read(entry: &str) -> (Polarity, &str) {
        entry.strip_prefix('!').map_or((Polarity::Include, entry), |rest| (Polarity::Exclude, rest))
    }
}

/// One glob of a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobEntry {
    /// Whether it adds or removes.
    pub polarity: Polarity,
    /// The glob, without its `!`.
    pub glob: Glob,
}

impl GlobEntry {
    /// One written entry of a list: `!glob` excludes, any other includes.
    pub fn parse(text: &str, dialect: Dialect) -> Result<GlobEntry, GlobError> {
        let (polarity, glob) = Polarity::read(text);
        Ok(GlobEntry { polarity, glob: Glob::new(glob, dialect)? })
    }
}

/// A list of globs where `!glob` entries exclude: a path matches when it matches an including entry and no
/// excluding one. The patterns stay readable, for an evaluator that gives a trailing `/` its directory meaning.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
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

/// Written as its patterns.
impl serde::Serialize for Globs {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(self.patterns())
    }
}

/// Read from its patterns: globs of repository files.
impl<'de> serde::Deserialize<'de> for Globs {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Globs, D::Error> {
        Globs::new(&Vec::<String>::deserialize(d)?, Dialect::Files).map_err(serde::de::Error::custom)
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
        if seg_start && self.dialect == Dialect::Files { GUARD } else { "" }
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
        let end = class_end(g, i)?;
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
        let mut class = i;
        for (k, &c) in g.iter().enumerate().skip(i + 1) {
            match c {
                // A brace or comma inside a class is a character of it.
                _ if k <= class => {}
                '[' => class = class_end(g, k).unwrap_or(class),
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
