//! What the forms share (04.57, 04.64): file sets (globs, `@role`, `!`, narrowed by `matching` and `content`), what
//! counts as a change of a file (`compare`), blocks of lines, path templates and the texts' placeholders.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::glob::{Dialect, Glob};
use forge_packs::model::files::{BlockEnd, Compare, Content, Matching, Selection};
use serde::Deserialize;
use serde_json::Value;

use super::Tree;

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

/// What counts as a change of a file (`compare`), with the comment prefixes it reads.
#[derive(Debug)]
pub(super) struct Lines<'a> {
    compare: &'a Compare,
    comments: Comments,
}

impl<'a> Lines<'a> {
    pub(super) fn new(tree: &Tree<'_>, compare: &'a Compare) -> Lines<'a> {
        let comments = if compare.comments.is_some() { Comments::of(tree) } else { Comments::default() };
        Lines { compare, comments }
    }

    /// The lines of `path` that count, in order.
    pub(super) fn read(&self, path: &str, text: Option<&str>) -> Vec<String> {
        let prefixes = self.comments.prefixes(path);
        let comment = |l: &str| {
            let t = l.trim_start();
            prefixes.iter().any(|p| t.starts_with(p.as_str()))
        };
        let c = self.compare;
        let mut out = Vec::new();
        let mut open: Option<(&BlockEnd, i64)> = None;
        for l in text.unwrap_or("").lines() {
            if let Some((end, depth)) = &mut open {
                let closed = end.closes(l, depth);
                let until = matches!(end, BlockEnd::Until(_));
                if closed {
                    open = None;
                }
                // The line that ends an `until` block is read; any other line of a block is not.
                if !(closed && until) {
                    continue;
                }
            }
            // A skipped line starts no block.
            if l.trim().is_empty() || c.skip.iter().flatten().any(|r| r.is_match(l)) || comment(l) {
                continue;
            }
            if let Some(b) = c.blocks.iter().flatten().find(|b| b.from.is_match(l)) {
                open = b.end.opened(l).map(|depth| (&b.end, depth));
                continue;
            }
            out.push(if c.indent.is_some() { l.trim() } else { l }.to_owned());
        }
        // `only`: what it matches in the lines kept, match by match, spaces as one.
        match &c.only {
            Some(re) => {
                let text = out.join("\n");
                re.regex()
                    .find_iter(&text)
                    .filter_map(Result::ok)
                    .map(|m| m.as_str().split_whitespace().collect::<Vec<_>>().join(" "))
                    .collect()
            }
            None => out,
        }
    }
}

/// A file set ready to judge: its globs (read for the unit), `matching`, its content test and `compare`.
#[derive(Debug)]
pub(super) struct Sel<'a> {
    /// `None`: the set names no files (the rule's files in scope).
    pub(super) globs: Option<Globs>,
    matching: Option<&'a Matching>,
    content: Option<&'a Content>,
    pub(super) compare: Option<Lines<'a>>,
}

impl<'a> Sel<'a> {
    /// `dir`: a group's directory, for `{dir}` in its globs.
    pub(super) fn new(tree: &Tree<'_>, s: &'a Selection, dir: Option<&str>) -> Result<Sel<'a>, String> {
        Ok(Sel {
            matching: s.matching.as_ref(),
            compare: s.compare.as_ref().map(|c| Lines::new(tree, c)),
            ..Sel::of(tree, s.files.as_deref(), s.content.as_ref(), dir)?
        })
    }

    /// A set of `files` (absent: the rule's files) and a content test.
    pub(super) fn of(
        tree: &Tree<'_>,
        files: Option<&[String]>,
        content: Option<&'a Content>,
        dir: Option<&str>,
    ) -> Result<Sel<'a>, String> {
        let files: Option<Vec<String>> = files.map(|fs| match dir {
            Some(d) => fs.iter().map(|f| join("", &fill(f, &[("dir", d)]))).collect(),
            None => fs.to_vec(),
        });
        Ok(Sel { globs: files.map(|f| Globs::new(tree, &f)).transpose()?, matching: None, content, compare: None })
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
        in_globs && self.matching.is_none_or(|m| m.is_match(path))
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
        Some("yaml" | "yml") => forge_core::yaml::parse_strict(text).ok()?,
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
