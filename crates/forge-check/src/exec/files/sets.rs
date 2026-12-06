//! What the forms share (04.57, 04.64): file sets (globs, `@role`, `!`, narrowed by `matching` and `content`), what
//! counts as a change of a file (`compare`), blocks of lines, path templates and the texts' placeholders.

use std::collections::{BTreeMap, BTreeSet};

use fancy_regex::Regex;
use forge_core::glob::{Dialect, Glob};
use serde::Deserialize;
use serde_json::Value;

use super::Tree;

/// `content: {pattern, lines}` as written.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct ContentW {
    pattern: String,
    lines: Option<usize>,
}

/// A block as written: from a line matching `from`, through / until / while `balance`'s brackets are open.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct BlockW {
    from: String,
    through: Option<String>,
    until: Option<String>,
    balance: Option<String>,
}

/// `compare` as written.
#[derive(Debug, Clone, Default, Deserialize)]
pub(super) struct CompareW {
    #[serde(default)]
    skip: Vec<String>,
    #[serde(default)]
    comments: bool,
    #[serde(default)]
    blocks: Vec<BlockW>,
    #[serde(default)]
    indent: bool,
    only: Option<String>,
}

/// The file set fields as written (04.57).
#[derive(Debug, Clone, Default, Deserialize)]
pub(super) struct SetW {
    pub(super) files: Option<Vec<String>>,
    pub(super) matching: Option<Vec<String>>,
    pub(super) content: Option<ContentW>,
    pub(super) compare: Option<CompareW>,
}

impl SetW {
    /// These fields, each absent one taken from `common` (the enforcement's own).
    pub(super) fn or(&self, common: &SetW) -> SetW {
        SetW {
            files: self.files.clone().or_else(|| common.files.clone()),
            matching: self.matching.clone().or_else(|| common.matching.clone()),
            content: self.content.clone().or_else(|| common.content.clone()),
            compare: self.compare.clone().or_else(|| common.compare.clone()),
        }
    }
}

pub(super) fn regex(source: &str) -> Result<Regex, String> {
    Regex::new(source).map_err(|e| format!("the regular expression {source:?} does not compile: {e}"))
}

/// The directory of a path (`""` at the root).
pub(super) fn dir_of(p: &str) -> &str {
    p.trim_end_matches('/').rsplit_once('/').map_or("", |(d, _)| d)
}

/// The file name of a path.
pub(super) fn name_of(p: &str) -> &str {
    p.rsplit_once('/').map_or(p, |(_, n)| n)
}

/// `a/b` from `a` and `b`, either possibly empty, empty segments collapsed.
pub(super) fn join(dir: &str, name: &str) -> String {
    dir.split('/').chain(name.split('/')).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("/")
}

/// `text` with each `{name}` of `vars` replaced; other placeholders stay.
pub(super) fn fill(text: &str, vars: &[(&str, &str)]) -> String {
    let mut out = text.to_owned();
    for (k, v) in vars {
        out = out.replace(&format!("{{{k}}}"), v);
    }
    out
}

/// One entry of a glob list.
#[derive(Debug)]
enum Entry {
    /// A glob over unit-relative paths.
    Glob(Glob),
    /// A glob anchored at the repository root (`/…`), over repository paths.
    Anchored(Glob),
    /// A role's files here, unit-relative, and whether its patterns name anything here.
    Role(BTreeSet<String>, bool),
}

/// A list of globs, `@role`s and `!` exclusions, over the unit's paths.
#[derive(Debug, Default)]
pub(super) struct Globs {
    include: Vec<Entry>,
    exclude: Vec<Entry>,
}

impl Globs {
    pub(super) fn new(tree: &Tree<'_>, patterns: &[String]) -> Result<Globs, String> {
        let mut out = Globs::default();
        for p in patterns {
            let (exclude, p) = match p.strip_prefix('!') {
                Some(x) => (true, x),
                None => (false, p.as_str()),
            };
            let entry = if let Some(role) = p.strip_prefix('@') {
                Entry::Role(tree.role(role), tree.role_named(role))
            } else if let Some(anchored) = p.strip_prefix('/') {
                Entry::Anchored(Glob::new(anchored, Dialect::FILES).map_err(|e| e.to_string())?)
            } else {
                Entry::Glob(Glob::new(p, Dialect::FILES).map_err(|e| e.to_string())?)
            };
            if exclude { out.exclude.push(entry) } else { out.include.push(entry) }
        }
        Ok(out)
    }

    fn hit(entry: &Entry, tree: &Tree<'_>, path: &str) -> bool {
        match entry {
            Entry::Glob(g) => g.is_match(path),
            Entry::Anchored(g) => g.is_match(&tree.repo(path)),
            Entry::Role(files, _) => files.contains(path),
        }
    }

    /// Whether an including entry can hold something here: a role whose patterns name nothing here holds nothing
    /// (04.58); one that names files that do not exist yet can.
    pub(super) fn holds_any(&self) -> bool {
        self.include.iter().any(|e| !matches!(e, Entry::Role(_, false)))
    }

    /// Whether `path` (unit-relative) matches an entry and no `!` entry.
    pub(super) fn has(&self, tree: &Tree<'_>, path: &str) -> bool {
        self.include.iter().any(|e| Self::hit(e, tree, path)) && !self.exclude.iter().any(|e| Self::hit(e, tree, path))
    }
}

/// A content test: a pattern over the first `lines` lines (all without).
#[derive(Debug)]
pub(super) struct Content {
    pattern: Regex,
    lines: Option<usize>,
}

impl Content {
    pub(super) fn new(w: &ContentW) -> Result<Content, String> {
        Ok(Content { pattern: regex(&w.pattern)?, lines: w.lines })
    }

    /// Whether the test holds on `text`, and its first group.
    pub(super) fn test(&self, text: Option<&str>) -> Option<Option<String>> {
        let text = text?;
        let head;
        let t = match self.lines {
            Some(n) => {
                head = text.lines().take(n).collect::<Vec<_>>().join("\n");
                head.as_str()
            }
            None => text,
        };
        let caps = self.pattern.captures(t).ok()??;
        Some(caps.get(1).map(|m| m.as_str().to_owned()))
    }
}

/// How a block ends.
#[derive(Debug)]
pub(super) enum End {
    Through(Regex),
    Until(Regex),
    Balance(char, char),
}

/// A block of lines, compiled.
#[derive(Debug)]
pub(super) struct Block {
    pub(super) from: Regex,
    pub(super) end: End,
}

/// The occurrences of `c` in a line.
fn count(l: &str, c: char) -> i64 {
    i64::try_from(l.matches(c).count()).unwrap_or(i64::MAX)
}

fn matches(re: &Regex, text: &str) -> bool {
    re.is_match(text).unwrap_or(false)
}

impl Block {
    pub(super) fn new(b: &BlockW) -> Result<Block, String> {
        let end = if let Some(t) = &b.through {
            End::Through(regex(t)?)
        } else if let Some(u) = &b.until {
            End::Until(regex(u)?)
        } else {
            let mut cs = b.balance.as_deref().unwrap_or_default().chars();
            match (cs.next(), cs.next()) {
                (Some(o), Some(c)) => End::Balance(o, c),
                _ => return Err(format!("the block from {:?} has no end", b.from)),
            }
        };
        Ok(Block { from: regex(&b.from)?, end })
    }

    /// Its occurrences in `lines`: their first and last line indexes.
    pub(super) fn ranges(&self, lines: &[&str]) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < lines.len() {
            if !matches(&self.from, lines[i]) {
                i += 1;
                continue;
            }
            let last = match &self.end {
                End::Through(re) => (i..lines.len()).find(|&j| matches(re, lines[j])).unwrap_or(lines.len() - 1),
                End::Until(re) => {
                    (i + 1..lines.len()).find(|&j| matches(re, lines[j])).map_or(lines.len() - 1, |j| j - 1)
                }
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
            out.push((i, last));
            i = last.max(i) + 1;
        }
        out
    }
}

/// The `comments` engine data (03.58): per key, file globs and the prefixes of a comment line.
#[derive(Debug, Default)]
pub(super) struct Comments(Vec<(Vec<Glob>, Vec<String>)>);

impl Comments {
    pub(super) fn of(tree: &Tree<'_>) -> Comments {
        #[derive(Deserialize)]
        struct EntryW {
            files: Vec<String>,
            prefixes: Vec<String>,
        }
        let Some(data) = tree.data("comments") else {
            return Comments::default();
        };
        Comments(
            data.values()
                .filter_map(|v| serde_json::from_value::<EntryW>(v.clone()).ok())
                .map(|e| {
                    let globs = e.files.iter().filter_map(|g| Glob::new(g, Dialect::FILES).ok()).collect();
                    (globs, e.prefixes)
                })
                .collect(),
        )
    }

    /// The prefixes of a comment line in `path`: its first entry's whose globs match its name.
    pub(super) fn prefixes(&self, path: &str) -> &[String] {
        let name = name_of(path);
        self.0.iter().find(|(g, _)| g.iter().any(|g| g.is_match(name) || g.is_match(path))).map_or(&[], |(_, p)| p)
    }

    /// `text` without its comment-only lines, as `path`'s language writes them.
    pub(super) fn strip(&self, path: &str, text: &str) -> String {
        let prefixes = self.prefixes(path);
        text.lines()
            .filter(|l| {
                let t = l.trim_start();
                !prefixes.iter().any(|p| t.starts_with(p.as_str()))
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// What counts as a change of a file (`compare`), compiled.
#[derive(Debug)]
pub(super) struct Lines {
    skip: Vec<Regex>,
    comments: Comments,
    blocks: Vec<Block>,
    only: Option<Regex>,
    indent: bool,
}

impl Lines {
    pub(super) fn new(tree: &Tree<'_>, c: &CompareW) -> Result<Lines, String> {
        Ok(Lines {
            skip: c.skip.iter().map(|s| regex(s)).collect::<Result<_, _>>()?,
            comments: if c.comments { Comments::of(tree) } else { Comments::default() },
            blocks: c.blocks.iter().map(Block::new).collect::<Result<_, _>>()?,
            only: c.only.as_deref().map(regex).transpose()?,
            indent: c.indent,
        })
    }

    /// The lines of `path` that count, in order.
    pub(super) fn read(&self, path: &str, text: Option<&str>) -> Vec<String> {
        let prefixes = self.comments.prefixes(path);
        let comment = |l: &str| {
            let t = l.trim_start();
            prefixes.iter().any(|p| t.starts_with(p.as_str()))
        };
        let mut out = Vec::new();
        let mut open: Option<(&End, i64)> = None;
        for l in text.unwrap_or("").lines() {
            if let Some((end, depth)) = &mut open {
                match end {
                    End::Through(re) => {
                        if matches(re, l) {
                            open = None;
                        }
                        continue;
                    }
                    End::Balance(o, c) => {
                        *depth += count(l, *o) - count(l, *c);
                        if *depth <= 0 {
                            open = None;
                        }
                        continue;
                    }
                    End::Until(re) => {
                        if !matches(re, l) {
                            continue;
                        }
                        open = None;
                    }
                }
            }
            // A skipped line starts no block.
            if l.trim().is_empty() || self.skip.iter().any(|r| matches(r, l)) || comment(l) {
                continue;
            }
            if let Some(Block { end, .. }) = self.blocks.iter().find(|b| matches(&b.from, l)) {
                open = match end {
                    End::Through(re) if matches(re, l) => None,
                    End::Balance(o, c) if count(l, *o) - count(l, *c) <= 0 => None,
                    End::Balance(o, c) => Some((end, count(l, *o) - count(l, *c))),
                    End::Through(_) | End::Until(_) => Some((end, 0)),
                };
                continue;
            }
            out.push(if self.indent { l.trim() } else { l }.to_owned());
        }
        // `only`: what it matches in the lines kept, match by match, spaces as one.
        match &self.only {
            Some(re) => {
                let text = out.join("\n");
                re.find_iter(&text)
                    .filter_map(Result::ok)
                    .map(|m| m.as_str().split_whitespace().collect::<Vec<_>>().join(" "))
                    .collect()
            }
            None => out,
        }
    }
}

/// A file set compiled: its globs, `matching`, its content test and `compare`.
#[derive(Debug)]
pub(super) struct Sel {
    /// `None`: the set names no files (the rule's files in scope).
    pub(super) globs: Option<Globs>,
    matching: Option<Vec<Glob>>,
    pub(super) content: Option<Content>,
    pub(super) compare: Option<Lines>,
}

impl Sel {
    /// `dir`: a group's directory, for `{dir}` in its globs.
    pub(super) fn new(tree: &Tree<'_>, s: &SetW, dir: Option<&str>) -> Result<Sel, String> {
        let files: Option<Vec<String>> = s.files.as_ref().map(|fs| match dir {
            Some(d) => fs.iter().map(|f| join("", &fill(f, &[("dir", d)]))).collect(),
            None => fs.clone(),
        });
        Ok(Sel {
            globs: files.map(|f| Globs::new(tree, &f)).transpose()?,
            matching: s
                .matching
                .as_ref()
                .map(|m| m.iter().map(|g| Glob::new(g, Dialect::FILES).map_err(|e| e.to_string())).collect())
                .transpose()?,
            content: s.content.as_ref().map(Content::new).transpose()?,
            compare: s.compare.as_ref().map(|c| Lines::new(tree, c)).transpose()?,
        })
    }

    /// Whether its globs hold anything here.
    pub(super) fn holds_any(&self) -> bool {
        self.globs.as_ref().is_some_and(Globs::holds_any)
    }

    /// Whether `path` is in the set's globs (`in_scope` when it names none) and `matching`.
    pub(super) fn has(&self, tree: &Tree<'_>, path: &str) -> bool {
        let in_globs = match &self.globs {
            Some(g) => g.has(tree, path),
            None => tree.in_scope(path),
        };
        in_globs
            && self.matching.as_ref().is_none_or(|m| m.iter().any(|g| g.is_match(path) || g.is_match(name_of(path))))
    }

    /// The content test on a text: whether it holds, and its first group.
    pub(super) fn test(&self, text: Option<&str>) -> Option<Option<String>> {
        match &self.content {
            Some(c) => c.test(text),
            None => Some(None),
        }
    }

    /// Whether a changed file's change counts: its texts differ as `compare` reads them.
    pub(super) fn differs(&self, tree: &Tree<'_>, path: &str) -> bool {
        match &self.compare {
            Some(l) => l.read(path, tree.base(path).as_deref()) != l.read(path, tree.now(path).as_deref()),
            None => true,
        }
    }
}

/// A list for the agent: three items, then how many more.
pub(super) fn few(items: &[String]) -> String {
    let mut s = items.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
    if items.len() > 3 {
        s.push_str(&format!(" and {} more", items.len() - 3));
    }
    s
}

/// A text with each `{<data>[<fact>].<key>}` filled (04.64): the entry of `data/<data>.yaml` named by the unit's
/// fact `<fact>`, its `<key>`; else the fact's value.
pub(super) fn fact_data(tree: &Tree<'_>, text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let parsed = after.find('}').and_then(|end| {
            let inner = &after[..end];
            let (data, tail) = inner.split_once('[')?;
            let (fact, key) = tail.split_once("].")?;
            let ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c));
            (ok(data) && ok(fact) && ok(key)).then_some((data, fact, key, end))
        });
        match parsed {
            Some((data, fact, key, end)) => {
                let value = tree.fact(fact).unwrap_or_default();
                let entry =
                    tree.data(data).and_then(|d| d.get(&value)?.get(key)?.as_str().map(str::to_owned)).unwrap_or(value);
                out.push_str(&entry);
                rest = &after[end + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The value at a dotted key of a file, as text: the file's format by its extension.
pub(super) fn key_value(text: Option<&str>, path: &str, key: &str) -> Option<String> {
    let text = text?;
    let doc: Value = match name_of(path).rsplit_once('.').map(|(_, e)| e) {
        Some("json") => forge_core::jsonc::parse(text).ok()?,
        Some("yaml" | "yml") => forge_core::yaml::parse_strict(text).ok()?.value,
        Some("toml") => forge_core::toml_doc::parse(text).ok()?,
        _ => return None,
    };
    let mut v = &doc;
    for k in key.split('.') {
        v = v.get(k)?;
    }
    match v {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
}

/// Data entries by key.
pub(super) type Entries = BTreeMap<String, Value>;
