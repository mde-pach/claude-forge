//! What the forms share (04.57, 04.64): file sets (globs, `@role`, `!`, narrowed by `matching` and `content`), what
//! counts as a change of a file (`compare`), blocks of lines, path templates and the texts' placeholders.

use std::borrow::Cow;

use forge_core::glob::Polarity;
use forge_core::keypath::KeyPath;
use forge_packs::model::ecosystem::EcosystemIndex;
use forge_packs::model::files::{BlockEnd, Compare, Content, GroupFiles, Matching, Selection};
use forge_packs::model::values::{Anchor, DataFormat, FilePattern, FilePatterns};
use serde_json::Value;

use super::Tree;

pub(super) use forge_core::relpath::{dir_of, join};

/// The file name of a path.
pub(super) fn name_of(p: &str) -> &str {
    p.rsplit_once('/').map_or(p, |(_, n)| n)
}

/// The unit-relative path a filled template names: an empty value is no segment (`{dir}/x` at the unit's top is `x`);
/// `None` when it names no path in the repository.
pub(super) fn path_of(filled: &str) -> Option<String> {
    filled.split('/').try_fold(String::new(), |at, seg| join(&at, seg))
}

/// Whether `path` (unit-relative, or a `/` path of another unit) matches a file-pattern list judged in the unit (04.7,
/// 04.57): a glob over unit-relative paths, a `/` glob over repository paths, a role by its files here.
pub(super) fn matches(tree: &Tree<'_>, patterns: &FilePatterns, path: &str) -> bool {
    patterns.is_match(|e| match e {
        FilePattern::Glob { anchor: Anchor::Unit, glob, .. } => !path.starts_with('/') && glob.is_match(path),
        FilePattern::Glob { anchor: Anchor::Repository, glob, .. } => glob.is_match(&tree.repo(path)),
        FilePattern::Role { role, .. } => tree.in_role(role.as_str(), path),
    })
}

/// What the languages say of comment lines (03.58), when a comparison reads it.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct Comments<'a>(Option<&'a EcosystemIndex>);

impl<'a> Comments<'a> {
    pub(super) fn of(tree: &Tree<'a>) -> Comments<'a> {
        Comments(Some(tree.exec.catalog.ecosystems()))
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
        re.find_iter(&text).map(|m| m.as_str().split_whitespace().collect::<Vec<_>>().join(" ")).collect()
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

/// A file set ready to judge: its files, `matching`, its content test and `compare`.
#[derive(Debug)]
pub(super) struct Sel<'a> {
    /// `None`: the set names no files (the rule's files in scope).
    files: Option<Cow<'a, FilePatterns>>,
    matching: Option<&'a Matching>,
    content: Option<&'a Content>,
    pub(super) compare: Option<Lines<'a>>,
}

impl<'a> Sel<'a> {
    pub(super) fn new(tree: &Tree<'a>, s: &'a Selection) -> Sel<'a> {
        Sel::narrowed(tree, s, s.files.as_ref().map(Cow::Borrowed))
    }

    /// The set of a need for the group at `dir`.
    pub(super) fn of_group(tree: &Tree<'a>, s: &'a Selection<GroupFiles>, dir: &str) -> Sel<'a> {
        Sel::narrowed(tree, s, s.files.as_ref().map(|f| Cow::Owned(f.at(dir))))
    }

    fn narrowed<F>(tree: &Tree<'a>, s: &'a Selection<F>, files: Option<Cow<'a, FilePatterns>>) -> Sel<'a> {
        Sel {
            matching: s.matching.as_ref(),
            compare: s.compare.as_ref().map(|c| Lines::new(tree, c)),
            ..Sel::of(files, s.content.as_ref())
        }
    }

    /// A set of `files` (absent: the rule's files) and a content test.
    pub(super) fn of(files: Option<Cow<'a, FilePatterns>>, content: Option<&'a Content>) -> Sel<'a> {
        Sel { files, matching: None, content, compare: None }
    }

    /// Whether an including entry can hold something here: a role whose patterns name nothing here holds nothing
    /// (04.58); one that names files that do not exist yet can.
    pub(super) fn holds_any(&self, tree: &Tree<'_>) -> bool {
        self.files.iter().flat_map(|f| f.entries()).any(|e| match e {
            FilePattern::Glob { polarity, .. } => *polarity == Polarity::Include,
            FilePattern::Role { polarity, role } => *polarity == Polarity::Include && tree.role_named(role.as_str()),
        })
    }

    /// Whether `path` is one of the set's files (`in_scope` when it names none) and `matching`.
    pub(super) fn has(&self, tree: &Tree<'_>, path: &str) -> bool {
        let named = match &self.files {
            Some(files) => matches(tree, files, path),
            None => tree.in_scope(path),
        };
        named && self.matching.is_none_or(|m| m.is_match(path))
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

/// A list for the agent, in the form 04.60 gives it: three items, then how many more, on one line.
pub(super) fn few(items: &[String]) -> String {
    let mut s = items.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
    if items.len() > 3 {
        s.push_str(&format!(" and {} more", items.len() - 3));
    }
    s
}

/// The value at a key path of a file's text, as text.
pub(super) fn key_value(text: Option<&str>, format: DataFormat, key: &KeyPath) -> Option<String> {
    match key.value(&format.parse(text?).ok()?)? {
        Value::Null => None,
        v => Some(forge_core::keypath::text(&v)),
    }
}
