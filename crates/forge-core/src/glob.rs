//! The one glob dialect (spec 03 Formats, spec 04): `**/` zero or more directories, `*` a run of characters, `?` one
//! character, `[0-9]` / `[!x]` one character of a class, nested `{a,b}` alternatives; a leading `!` excludes in
//! [`Globs`]; a glob ending in `/` matches a directory holding the file ([`Glob::matches_dir_of`]). Globs match `/`-separated paths as whole strings.
//!
//! `*` and `?` stay within one path segment everywhere (spec 03 Formats; 04.96 for permission paths); only `**`
//! crosses `/`. One choice is explicit in a [`Dialect`], never implied by the call site: [`Hidden`], whether
//! wildcards may match into a hidden segment (one starting with `.`). Spec 03: at every site that matches repository
//! files they may not; a hidden segment is reached only by naming it literally (03.16), and that literal opens the
//! segment for that glob alone: each glob of a list is judged on its own.
//!
//! A glob that fails to compile is an error at construction: it never silently matches nothing (or the empty path).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use fancy_regex::Regex;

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
    /// Repository file globs (conditions, roles, languages, setups, rule scopes; spec 03 and 04).
    pub const FILES: Dialect = Dialect { hidden: Hidden::Skipped };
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
    Regex(Regex),
}

/// One compiled glob.
#[derive(Debug, Clone)]
pub struct Glob {
    pattern: String,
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
            let source = format!("^{}$", Compiler { dialect }.source(&pattern.chars().collect::<Vec<_>>(), true));
            Matcher::Regex(
                Regex::new(&source).map_err(|e| GlobError { pattern: pattern.to_owned(), reason: e.to_string() })?,
            )
        } else {
            Matcher::Literal
        };
        Ok(Glob { pattern: pattern.to_owned(), base: 0, matcher })
    }

    /// This glob under the directory `dir`, written `dir/<glob>`: `dir` is literal, so it cannot fail.
    pub fn anchored(&self, dir: &str) -> Glob {
        let pattern = format!("{dir}/{}", self.pattern);
        Glob { base: pattern.len() - self.pattern.len() + self.base, pattern, matcher: self.matcher.clone() }
    }

    /// Whether `path` matches. A match that exceeds the regex engine's backtracking limit counts as no match.
    pub fn is_match(&self, path: &str) -> bool {
        let (Some(dir), Some(rest)) = (path.get(..self.base), path.get(self.base..)) else {
            return false;
        };
        dir == &self.pattern[..self.base]
            && match &self.matcher {
                Matcher::Literal => &self.pattern[self.base..] == rest,
                Matcher::Regex(r) => r.is_match(rest).unwrap_or(false),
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

    /// Whether it matches `path`; one ending in `/` matches when it matches a directory holding `path` (spec 03
    /// Formats).
    pub fn matches_dir_of(&self, path: &str) -> bool {
        if self.pattern.ends_with('/') {
            path.match_indices('/').any(|(i, _)| self.is_match(&path[..=i]))
        } else {
            self.is_match(path)
        }
    }
}

/// Whether a pattern has a wildcard (`*`, `?`, a class or alternatives).
pub fn has_wildcard(pattern: &str) -> bool {
    pattern.contains(['*', '?', '[', '{'])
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

/// A list of globs where `!glob` entries exclude: a path matches when it matches an including entry and no
/// excluding one. The patterns stay readable, for an evaluator that gives a trailing `/` its directory meaning.
#[derive(Debug, Clone, Default)]
pub struct Globs {
    entries: Vec<GlobEntry>,
}

impl Globs {
    /// Compiles every pattern in `dialect`.
    pub fn new<S: AsRef<str>>(patterns: &[S], dialect: Dialect) -> Result<Globs, GlobError> {
        let entries = patterns
            .iter()
            .map(|p| {
                let p = p.as_ref();
                Ok(match p.strip_prefix('!') {
                    Some(x) => GlobEntry { polarity: Polarity::Exclude, glob: Glob::new(x, dialect)? },
                    None => GlobEntry { polarity: Polarity::Include, glob: Glob::new(p, dialect)? },
                })
            })
            .collect::<Result<_, GlobError>>()?;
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
        let hit = |p: Polarity| self.entries.iter().any(|e| e.polarity == p && e.glob.is_match(path));
        hit(Polarity::Include) && !hit(Polarity::Exclude)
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

struct Compiler {
    dialect: Dialect,
}

impl Compiler {
    /// `(?!\.)` before a wildcard that starts a segment, when hidden segments are skipped.
    fn guard(&self, seg_start: bool) -> &'static str {
        if seg_start && self.dialect.hidden == Hidden::Skipped { r"(?!\.)" } else { "" }
    }

    /// A segment that is not hidden (when hidden segments are skipped), possibly empty.
    fn any_segment(&self) -> String {
        format!("{}[^/]*", self.guard(true))
    }

    /// Regex source for `g`; `seg_start` says whether `g` starts at the beginning of a path segment.
    fn source(&self, g: &[char], mut seg_start: bool) -> String {
        let find = |c: char, from: usize| g.iter().skip(from).position(|&x| x == c).map(|p| p + from);
        let mut out = String::new();
        let mut i = 0;
        while i < g.len() {
            let c = g[i];
            match c {
                '*' => {
                    let mut j = i;
                    while j < g.len() && g[j] == '*' {
                        j += 1;
                    }
                    let double = j - i >= 2;
                    if double && seg_start && g.get(j) == Some(&'/') {
                        // `**/`: zero or more directories.
                        out.push_str(&format!("(?:{}/)*", self.any_segment()));
                        i = j + 1;
                        continue;
                    }
                    out.push_str(self.guard(seg_start));
                    if double {
                        // Any run, crossing `/`; a segment it enters must not be hidden.
                        out.push_str(&format!("(?:[^/]|/{})*", self.guard(true)));
                    } else {
                        out.push_str("[^/]*");
                    }
                    seg_start = false;
                    i = j;
                    continue;
                }
                '?' => {
                    out.push_str(self.guard(seg_start));
                    out.push_str("[^/]");
                    seg_start = false;
                }
                '[' if find(']', i + 2).is_some() => {
                    let end = find(']', i + 2).unwrap_or(g.len());
                    let mut body: String = g[i + 1..end].iter().collect();
                    let negated = body.starts_with('!') || body.starts_with('^');
                    if negated {
                        body.remove(0);
                    }
                    let body: String = body
                        .chars()
                        .map(|ch| {
                            if matches!(ch, '\\' | ']' | '^' | '[' | '&' | '~') {
                                format!("\\{ch}")
                            } else {
                                ch.to_string()
                            }
                        })
                        .collect();
                    out.push_str(self.guard(seg_start));
                    out.push_str(&format!("(?!/)[{}{body}]", if negated { "^" } else { "" }));
                    seg_start = false;
                    i = end;
                }
                '{' => {
                    let mut alts = Vec::new();
                    let mut depth = 0;
                    let mut start = i + 1;
                    let mut end = None;
                    let mut k = i + 1;
                    while k < g.len() && end.is_none() {
                        match g[k] {
                            '{' => depth += 1,
                            '}' if depth > 0 => depth -= 1,
                            '}' => end = Some(k),
                            ',' if depth == 0 => {
                                alts.push(&g[start..k]);
                                start = k + 1;
                            }
                            _ => {}
                        }
                        k += 1;
                    }
                    match end {
                        None => {
                            out.push_str(r"\{");
                            seg_start = false;
                        }
                        Some(end) => {
                            alts.push(&g[start..end]);
                            let parts: Vec<String> = alts.iter().map(|a| self.source(a, seg_start)).collect();
                            out.push_str(&format!("(?:{})", parts.join("|")));
                            seg_start = alts.iter().all(|a| a.last() == Some(&'/'));
                            i = end;
                        }
                    }
                }
                '/' => {
                    out.push('/');
                    seg_start = true;
                }
                other => {
                    let mut buf = [0u8; 4];
                    out.push_str(&fancy_regex::escape(other.encode_utf8(&mut buf)));
                    seg_start = false;
                }
            }
            i += 1;
        }
        out
    }
}
