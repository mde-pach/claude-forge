//! What the forms share (04.57, 04.64): file sets (globs, `@role`, `!`, narrowed by `matching` and `content`), what
//! counts as a change of a file (`compare`), blocks of lines, path templates and the texts' placeholders.

use std::collections::BTreeMap;

use forge_core::glob::Polarity;
use forge_core::keypath::KeyPath;
use forge_packs::model::data::EngineData;
use forge_packs::model::files::{BlockEnd, Compare, Content, Matching, Selection};
use forge_packs::model::values::{Anchor, DataFormat, FilePattern, FilePatterns};
use serde_json::Value;

use super::Tree;

pub(super) use forge_core::relpath::{dir_of, join};

/// The file name of a path.
pub(super) fn name_of(p: &str) -> &str {
    p.rsplit_once('/').map_or(p, |(_, n)| n)
}

/// A path template filled with `vars`, as a unit-relative path: an empty value is no segment (`{dir}/x` at the
/// unit's top is `x`); `None` when it names no path in the repository.
pub(super) fn path_of(template: &str, vars: &[(&str, &str)]) -> Option<String> {
    template.split('/').try_fold(String::new(), |at, seg| join(&at, &forge_core::template::fill(seg, vars)))
}

/// A file-pattern list judged in the unit (04.7, 04.57): a glob over unit-relative paths, a `/` glob over
/// repository paths, a role by its files here.
#[derive(Debug, Default)]
pub(super) struct Globs(FilePatterns);

impl Globs {
    /// `patterns`, `{dir}` filled with a group's directory (`dir`).
    pub(super) fn new(patterns: &FilePatterns, dir: Option<&str>) -> Result<Globs, String> {
        let Some(d) = dir else {
            return Ok(Globs(patterns.clone()));
        };
        let filled = patterns
            .entries()
            .iter()
            .map(|e| match e {
                FilePattern::Glob { polarity, anchor, glob } => {
                    let bang = if *polarity == Polarity::Exclude { "!" } else { "" };
                    let slash = if *anchor == Anchor::Repository { "/" } else { "" };
                    let path = path_of(glob.as_str(), &[("dir", d)])
                        .ok_or_else(|| format!("{} names no repository path in {d}", e.written()))?;
                    Ok(format!("{bang}{slash}{path}"))
                }
                FilePattern::Role { .. } => Ok(e.written()),
            })
            .collect::<Result<Vec<String>, String>>()?;
        FilePatterns::parse(&filled).map(Globs)
    }

    /// Whether an including entry can hold something here: a role whose patterns name nothing here holds nothing
    /// (04.58); one that names files that do not exist yet can.
    pub(super) fn holds_any(&self, tree: &Tree<'_>) -> bool {
        self.0.entries().iter().any(|e| match e {
            FilePattern::Glob { polarity, .. } => *polarity == Polarity::Include,
            FilePattern::Role { polarity, role } => *polarity == Polarity::Include && tree.role_named(role.as_str()),
        })
    }

    /// Whether `path` (unit-relative) matches the list.
    pub(super) fn has(&self, tree: &Tree<'_>, path: &str) -> bool {
        self.0.is_match(|e| match e {
            FilePattern::Glob { anchor: Anchor::Unit, glob, .. } => glob.is_match(path),
            FilePattern::Glob { anchor: Anchor::Repository, glob, .. } => glob.is_match(&tree.repo(path)),
            FilePattern::Role { role, .. } => tree.in_role(role.as_str(), path),
        })
    }
}

/// The `comments` engine data (03.58), when a comparison reads it.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct Comments<'a>(Option<&'a EngineData>);

impl<'a> Comments<'a> {
    pub(super) fn of(tree: &Tree<'a>) -> Comments<'a> {
        Comments(Some(tree.exec.catalog.engine()))
    }

    /// The prefixes of a comment line in `path`.
    pub(super) fn prefixes(&self, path: &str) -> &'a [String] {
        self.0.map_or(&[], |e| e.comment_prefixes(path))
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
    comments: Comments<'a>,
}

impl<'a> Lines<'a> {
    pub(super) fn new(tree: &Tree<'a>, compare: &'a Compare) -> Lines<'a> {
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
        // A skipped line starts no block.
        let skipped = |l: &str| l.trim().is_empty() || c.skip.iter().flatten().any(|r| r.is_match(l)) || comment(l);
        let mut out = Vec::new();
        let mut open: Option<(&BlockEnd, i64)> = None;
        for l in text.unwrap_or("").lines() {
            if in_block(&mut open, l) || skipped(l) {
                continue;
            }
            match c.blocks.iter().flatten().find(|b| b.from.is_match(l)) {
                Some(b) => open = b.end.opened(l).map(|depth| (&b.end, depth)),
                None => out.push(if c.indent.is_some() { l.trim() } else { l }.to_owned()),
            }
        }
        // `only`: what it matches in the lines kept, match by match, spaces as one.
        let Some(re) = &c.only else {
            return out;
        };
        let text = out.join("\n");
        let matched = re.regex().find_iter(&text).filter_map(Result::ok);
        matched.map(|m| m.as_str().split_whitespace().collect::<Vec<_>>().join(" ")).collect()
    }
}

/// Whether `l` is a line of the open block, which it may close: the line that ends an `until` block is read, any
/// other line of a block is not.
fn in_block(open: &mut Option<(&BlockEnd, i64)>, l: &str) -> bool {
    let Some((end, depth)) = open else {
        return false;
    };
    let until = matches!(end, BlockEnd::Until(_));
    let closed = end.closes(l, depth);
    if closed {
        *open = None;
    }
    !(closed && until)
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
    pub(super) fn new(tree: &Tree<'a>, s: &'a Selection, dir: Option<&str>) -> Result<Sel<'a>, String> {
        Ok(Sel {
            matching: s.matching.as_ref(),
            compare: s.compare.as_ref().map(|c| Lines::new(tree, c)),
            ..Sel::of(s.files.as_ref(), s.content.as_ref(), dir)?
        })
    }

    /// A set of `files` (absent: the rule's files) and a content test.
    pub(super) fn of(
        files: Option<&FilePatterns>,
        content: Option<&'a Content>,
        dir: Option<&str>,
    ) -> Result<Sel<'a>, String> {
        Ok(Sel { globs: files.map(|f| Globs::new(f, dir)).transpose()?, matching: None, content, compare: None })
    }

    /// Whether its globs hold anything here.
    pub(super) fn holds_any(&self, tree: &Tree<'_>) -> bool {
        self.globs.as_ref().is_some_and(|g| g.holds_any(tree))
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
    forge_core::template::render(text, |inner| {
        let (data, tail) = inner.split_once('[')?;
        let (fact, key) = tail.split_once("].")?;
        let ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c));
        if !(ok(data) && ok(fact) && ok(key)) {
            return None;
        }
        let value = tree.fact(fact).unwrap_or_default();
        Some(tree.data(data).and_then(|d| d.get(&value)?.get(key)?.as_str().map(str::to_owned)).unwrap_or(value))
    })
}

/// The value at a key path of a file, as text: the file's format by its extension (`.json` read with comments).
pub(super) fn key_value(text: Option<&str>, path: &str, key: &KeyPath) -> Option<String> {
    let format = match DataFormat::from_extension(name_of(path))? {
        DataFormat::Json => DataFormat::Jsonc,
        f => f,
    };
    let doc = format.parse(text?).ok()?;
    match key.value(&doc)? {
        Value::Null => None,
        v => Some(forge_core::keypath::text(&v)),
    }
}

/// Data entries by key.
pub(super) type Entries = BTreeMap<String, Value>;
