//! A `files` enforcement (spec 04.56–04.66): its one form and the file sets it reads, as the rule file writes them,
//! every regular expression and `matching` glob compiled as it is read.

use std::borrow::Cow;

use forge_core::glob::{Dialect, Glob};
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Deserializer};

use crate::model::items::{BaseRef, Phase};
use crate::model::values::{FilePatterns, Pattern, Template, True};

/// A `files` enforcement: `says`, `phase`, `base` and exactly one form.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(try_from = "FilesText")]
#[schemars(rename = "Files", with = "FilesText")]
pub struct FilesCheck {
    /// The phase it runs in (default `lint`).
    pub phase: Phase,
    /// What it compares against.
    pub base: BaseRef,
    /// The finding's message.
    pub says: Template,
    /// Its form.
    pub form: FilesForm,
}

/// A `files` enforcement's form.
#[derive(Debug, Clone)]
pub enum FilesForm {
    /// Changing one file needs another to change.
    Pair(Box<Pair>),
    /// Files that must not change.
    Immutable(Selection),
    /// Files that must not exist.
    Forbidden(Forbidden),
    /// A new name needs related files.
    Related(Related),
}

impl FilesCheck {
    /// Every file-pattern list it writes, with its JSON pointer in the enforcement: the loader refuses a role
    /// none of them may name that is not loaded.
    pub fn patterns(&self) -> Vec<(String, &FilePatterns)> {
        fn set<'a>(out: &mut Vec<(String, &'a FilePatterns)>, at: String, s: &'a FileSet) {
            out.extend(s.set.files.as_ref().map(|f| (format!("{at}/files"), f)));
            for (i, any) in s.any.iter().flatten().enumerate() {
                set(out, format!("{at}/any/{i}"), any);
            }
        }
        let mut out = Vec::new();
        match &self.form {
            FilesForm::Pair(p) => {
                p.changed.iter().for_each(|s| set(&mut out, "/pair/changed".into(), s));
                for (field, sets) in [("needs", &p.needs), ("if", &p.if_)] {
                    for (i, s) in sets.iter().flatten().enumerate() {
                        set(&mut out, format!("/pair/{field}/{i}"), s);
                    }
                }
            }
            FilesForm::Immutable(s) => out.extend(s.files.as_ref().map(|f| ("/immutable/files".to_owned(), f))),
            FilesForm::Forbidden(f) => {
                out.extend(f.files.as_ref().map(|x| ("/forbidden/files".to_owned(), x)));
                out.extend(f.depends_on.as_ref().map(|x| ("/forbidden/depends_on".to_owned(), x)));
            }
            FilesForm::Related(r) => {
                out.extend(r.files.as_ref().map(|x| ("/related/files".to_owned(), x)));
                out.extend(r.named.as_ref().map(|x| ("/related/named".to_owned(), x)));
                out.extend(r.related.files.as_ref().map(|x| ("/related/related/files".to_owned(), x)));
            }
        }
        out
    }
}

impl FilesForm {
    /// Whether the form compares the change with its base (a pair, immutable files): with no base it does not
    /// apply.
    pub fn compares_with_base(&self) -> bool {
        matches!(self, FilesForm::Pair(_) | FilesForm::Immutable(_))
    }

    /// Whether the form judges a file against the change's other files (a pair, related files): only the whole
    /// turn's change can answer it, never one edit's (09.59).
    pub fn across_files(&self) -> bool {
        matches!(self, FilesForm::Pair(_) | FilesForm::Related(_))
    }
}

/// A `files` enforcement as written: the four forms as fields, exactly one given.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("oneOf" = [{"required": ["pair"]}, {"required": ["immutable"]}, {"required": ["forbidden"]}, {"required": ["related"]}]))]
struct FilesText {
    phase: Option<Phase>,
    base: Option<BaseRef>,
    #[schemars(length(min = 1))]
    says: Template,
    pair: Option<Pair>,
    immutable: Option<Selection>,
    forbidden: Option<Forbidden>,
    related: Option<Related>,
}

impl TryFrom<FilesText> for FilesCheck {
    type Error = &'static str;

    fn try_from(w: FilesText) -> Result<FilesCheck, &'static str> {
        let form = match (w.pair, w.immutable, w.forbidden, w.related) {
            (Some(p), None, None, None) => FilesForm::Pair(Box::new(p)),
            (None, Some(m), None, None) => FilesForm::Immutable(m),
            (None, None, Some(f), None) => FilesForm::Forbidden(f),
            (None, None, None, Some(r)) => FilesForm::Related(r),
            _ => return Err("a files enforcement gives exactly one of pair, immutable, forbidden, related"),
        };
        Ok(FilesCheck { phase: w.phase.unwrap_or(Phase::Lint), base: w.base.unwrap_or_default(), says: w.says, form })
    }
}

/// Name globs (`matching`): a path matches when one of them matches it or its file name.
#[derive(Debug, Clone)]
pub struct Matching(Vec<Glob>);

impl Matching {
    /// Whether `path` or its file name matches one of the globs.
    pub fn is_match(&self, path: &str) -> bool {
        let name = path.rsplit_once('/').map_or(path, |(_, n)| n);
        self.0.iter().any(|g| g.is_match(path) || g.is_match(name))
    }
}

impl<'de> Deserialize<'de> for Matching {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Matching, D::Error> {
        Vec::<String>::deserialize(d)?
            .iter()
            .map(|g| Glob::new(g, Dialect::FILES).map_err(serde::de::Error::custom))
            .collect::<Result<_, _>>()
            .map(Matching)
    }
}

impl JsonSchema for Matching {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        Vec::<String>::schema_name()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        Vec::<String>::json_schema(generator)
    }
}

/// One rule of a `files_via` data's `related` entry: a file whose name matches `named` is replaced by the files its
/// `related` templates name (04.129).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RelatedRule {
    /// Globs of the file's unit-relative path or name.
    #[schemars(length(min = 1))]
    pub named: Matching,
    /// Path templates (`{file}`, `{dir}`, `{name}`, `{stem}`), a template with a wildcard a glob.
    #[schemars(length(min = 1))]
    pub related: Vec<String>,
}

/// A content test: a pattern over the first `lines` lines (all without).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "ContentTest")]
pub struct Content {
    /// The pattern; its first group is what the test gives.
    pub pattern: Pattern,
    /// How many lines it reads.
    pub lines: Option<u32>,
}

impl Content {
    /// Whether the test holds on `text`, and its first group.
    pub fn test(&self, text: Option<&str>) -> Option<Option<String>> {
        let text = text?;
        let head;
        let t = match self.lines {
            Some(n) => {
                head = text.lines().take(usize::try_from(n).unwrap_or(usize::MAX)).collect::<Vec<_>>().join("\n");
                head.as_str()
            }
            None => text,
        };
        let caps = self.pattern.regex().captures(t).ok()??;
        Some(caps.get(1).map(|m| m.as_str().to_owned()))
    }
}

/// What counts as a change of a file (`compare`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Compare {
    /// Lines left out.
    pub skip: Option<Vec<Pattern>>,
    /// Comment lines left out (the `comments` data).
    pub comments: Option<True>,
    /// Blocks of lines left out.
    pub blocks: Option<Vec<Block>>,
    /// Indentation ignored.
    pub indent: Option<True>,
    /// Only what this matches counts.
    pub only: Option<Pattern>,
}

/// How a block of lines ends.
#[derive(Debug, Clone)]
pub enum BlockEnd {
    /// At the first line matching it, that line included.
    Through(Pattern),
    /// Before the next line matching it.
    Until(Pattern),
    /// When the opening character's count is balanced by the closing one's.
    Balance(char, char),
}

/// A block of lines: from a line matching `from` to its end.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(try_from = "BlockText")]
#[schemars(with = "BlockText")]
pub struct Block {
    /// Its first line.
    pub from: Pattern,
    /// Its end.
    pub end: BlockEnd,
}

/// A block as written: `from`, then `through`, `until` or `balance` (the first given).
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct BlockText {
    from: Pattern,
    through: Option<Pattern>,
    until: Option<Pattern>,
    balance: Option<String>,
}

impl TryFrom<BlockText> for Block {
    type Error = String;

    fn try_from(b: BlockText) -> Result<Block, String> {
        let end = match (b.through, b.until) {
            (Some(t), _) => BlockEnd::Through(t),
            (None, Some(u)) => BlockEnd::Until(u),
            (None, None) => {
                let mut cs = b.balance.as_deref().unwrap_or_default().chars();
                match (cs.next(), cs.next()) {
                    (Some(o), Some(c)) => BlockEnd::Balance(o, c),
                    _ => return Err(format!("the block from {:?} has no end", b.from.as_str())),
                }
            }
        };
        Ok(Block { from: b.from, end })
    }
}

/// The occurrences of `c` in a line.
fn count(l: &str, c: char) -> i64 {
    i64::try_from(l.matches(c).count()).unwrap_or(i64::MAX)
}

impl BlockEnd {
    /// How deep a block opened at `line` is after it; `None`: the block ends at that line.
    pub fn opened(&self, line: &str) -> Option<i64> {
        match self {
            BlockEnd::Through(re) if re.is_match(line) => None,
            BlockEnd::Balance(o, c) if count(line, *o) - count(line, *c) <= 0 => None,
            BlockEnd::Balance(o, c) => Some(count(line, *o) - count(line, *c)),
            BlockEnd::Through(_) | BlockEnd::Until(_) => Some(0),
        }
    }

    /// Whether `line`, inside an open block at `depth`, ends it (`depth` updated); a line ending an `until` block
    /// is not part of it.
    pub fn closes(&self, line: &str, depth: &mut i64) -> bool {
        match self {
            BlockEnd::Through(re) | BlockEnd::Until(re) => re.is_match(line),
            BlockEnd::Balance(o, c) => {
                *depth += count(line, *o) - count(line, *c);
                *depth <= 0
            }
        }
    }
}

impl Block {
    /// Its occurrences in `lines`: their first and last line indexes.
    pub fn ranges(&self, lines: &[&str]) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < lines.len() {
            if !self.from.is_match(lines[i]) {
                i += 1;
                continue;
            }
            let last = match &self.end {
                BlockEnd::Through(re) => (i..lines.len()).find(|&j| re.is_match(lines[j])).unwrap_or(lines.len() - 1),
                BlockEnd::Until(re) => {
                    (i + 1..lines.len()).find(|&j| re.is_match(lines[j])).map_or(lines.len() - 1, |j| j - 1)
                }
                BlockEnd::Balance(o, c) => {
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

/// A file set (04.57): globs and `@role`s narrowed by `matching` and `content`, a change counted as `compare`
/// reads it. The `immutable` form is one.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    /// Globs and `@role`s, unit-relative (`/glob` anchored at the root, `!` excludes, `{dir}` a group's
    /// directory); absent: the rule's files.
    pub files: Option<FilePatterns>,
    /// Name globs the files also match.
    pub matching: Option<Matching>,
    /// A content test the files pass.
    pub content: Option<Content>,
    /// What counts as a change.
    pub compare: Option<Compare>,
}

/// A file set of a pair: a selection, or `any` of several sets.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FileSet {
    /// The selection.
    #[serde(flatten)]
    pub set: Selection,
    /// Only files the change created.
    pub added: Option<True>,
    /// Deleted files count too.
    pub deleted: Option<True>,
    /// A key path of the set's first file whose value must change.
    #[schemars(with = "Option<String>")]
    pub key: Option<forge_core::keypath::KeyPath>,
    /// Any of these sets.
    pub any: Option<Vec<FileSet>>,
}

/// How a pair reports.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(transform = crate::wire::words)]
pub enum Report {
    /// One finding per file or group.
    #[default]
    Each,
    /// One finding for the change.
    Once,
}

/// `pair` (04.58–04.60).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Pair {
    /// The files whose change asks for the others.
    pub changed: Option<FileSet>,
    /// Groups the change by the nearest directory holding a file.
    pub group: Option<Group>,
    /// What must change too.
    pub needs: Option<Vec<FileSet>>,
    /// Each file's companion.
    pub companion: Option<Companion>,
    /// Preconditions that must hold in the project.
    #[serde(rename = "if")]
    pub if_: Option<Vec<FileSet>>,
    /// How it reports.
    pub report: Option<Report>,
}

/// A pair's groups.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Group {
    /// The file whose nearest directory is the group.
    pub nearest: String,
    /// A pattern of that file's text that leaves the group out.
    pub unless: Option<Pattern>,
}

/// A pair's companion of each file.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Companion {
    /// Path templates, the first existing one chosen.
    pub first: Vec<String>,
    /// A line the companion holds.
    pub line: Pattern,
    /// The message when the companion lacks it.
    pub unmatched: String,
}

/// `forbidden` (04.62).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Forbidden {
    /// Globs and `@role`s; absent: the rule's files.
    pub files: Option<FilePatterns>,
    /// A content test.
    pub content: Option<Content>,
    /// A git attribute (`name` or `name=value`) the files have; `!` before it: they do not have it.
    pub attribute: Option<String>,
    /// Only files the change created.
    pub added: Option<True>,
    /// Only files over this size.
    pub size_over: Option<u64>,
    /// Copies of another file.
    pub copy_of: Option<CopyOf>,
    /// Where a finding is placed; absent: at the file.
    pub at: Option<Placement>,
    /// Files whose change asks the set's files below their directory.
    pub depends_on: Option<FilePatterns>,
}

/// A copy's name and its original's.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CopyOf {
    /// The copy's name.
    pub pattern: Pattern,
    /// The original's name, with the pattern's groups.
    pub original: String,
}

/// Where a `forbidden` finding is placed (04.62).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Placement {
    /// The shallowest directory every file of which is in the set.
    Directory,
    /// The shallowest directory holding one of these files.
    Marker(Vec<String>),
    /// The sibling of this name, where git does not ignore it.
    Sibling(String),
}

/// `related` (04.63).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Related {
    /// Globs and `@role`s; absent: the rule's files.
    pub files: Option<FilePatterns>,
    /// Name globs.
    pub named: Option<FilePatterns>,
    /// How names are read.
    pub names: Names,
    /// The related files.
    pub related: RelatedFiles,
    /// The markers of a package directory (`{module}`).
    pub package: Option<Vec<String>>,
    /// The file's mention its related files hold, instead of its names.
    pub mention: Option<String>,
    /// The mention is asked only where the first related file names another file of the set.
    pub established: Option<True>,
    /// Comment lines of the related files left out.
    pub comments: Option<True>,
}

/// How a file's names are read.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Names {
    /// The sources, the first that applies read.
    #[schemars(length(min = 1))]
    pub first: Vec<NameSource>,
    /// Only names the base did not have.
    pub new: Option<True>,
    /// Patterns of names the base had.
    pub known: Option<Vec<Pattern>>,
}

/// A source of names: captures of `pattern`, within blocks, or each block's first group holding `has`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NameSource {
    /// The names it captures.
    pub pattern: Option<Pattern>,
    /// The blocks it reads.
    pub within: Option<Block>,
    /// A pattern a block holds.
    pub has: Option<Pattern>,
}

/// The related files of a file: path templates, or the set's files sharing a template's value.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RelatedFiles {
    /// Path templates.
    pub templates: Option<Vec<String>>,
    /// Globs of the files `same` compares.
    pub files: Option<FilePatterns>,
    /// A template whose value the related files share.
    pub same: Option<String>,
}

impl NameSource {
    /// The names of `lines`, with their line; `None`: the source does not apply.
    pub fn names(&self, lines: &[&str]) -> Option<Vec<(String, u32)>> {
        let blocks = match &self.within {
            None if lines.is_empty() => Vec::new(),
            None => vec![(0, lines.len() - 1)],
            Some(b) => b.ranges(lines),
        };
        if self.within.is_some() && blocks.is_empty() {
            return None;
        }
        let line_no = |i: usize| u32::try_from(i + 1).unwrap_or(u32::MAX);
        let mut out = Vec::new();
        for (a, b) in blocks {
            match &self.pattern {
                Some(p) => {
                    out.extend((a..=b).flat_map(|i| p.firsts(lines[i]).map(move |n| (n.to_owned(), line_no(i)))))
                }
                None => out.extend(self.block_name(&lines[a..=b]).map(|n| (n, line_no(a)))),
            }
        }
        Some(out)
    }

    /// The name a `within` block declares on its first line, when it holds `has`.
    fn block_name(&self, block: &[&str]) -> Option<String> {
        let held = self.has.as_ref().is_none_or(|h| block.iter().any(|l| h.is_match(l)));
        let captures = self.within.as_ref()?.from.regex().captures(block[0]).ok().flatten()?;
        captures.get(1).filter(|_| held).map(|m| m.as_str().to_owned())
    }
}

impl Names {
    /// The names a file declares now, by the first source that applies, each once; with `new`, those its base copy
    /// (`None`: it had none) did not have, by any source or `known`.
    pub fn names(&self, now: &str, base: Option<&str>) -> Vec<(String, u32)> {
        let lines: Vec<&str> = now.lines().collect();
        let found = self.first.iter().find_map(|s| s.names(&lines)).unwrap_or_default();
        let mut seen = std::collections::BTreeSet::new();
        let mut names: Vec<(String, u32)> = found.into_iter().filter(|(n, _)| seen.insert(n.clone())).collect();
        if self.new.is_some() {
            let then = base.map(|b| self.had(b)).unwrap_or_default();
            names.retain(|(n, _)| !then.contains(n));
        }
        names
    }

    /// The names a base copy had, by any source or `known`.
    fn had(&self, base: &str) -> std::collections::BTreeSet<String> {
        let lines: Vec<&str> = base.lines().collect();
        let by_source = self.first.iter().filter_map(|s| s.names(&lines)).flatten().map(|(n, _)| n);
        let known = self.known.iter().flatten().flat_map(|k| lines.iter().flat_map(|l| k.firsts(l)));
        by_source.chain(known.map(str::to_owned)).collect()
    }
}
