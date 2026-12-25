//! A `files` enforcement (spec 04.56–04.66): its one form and the file sets it reads, every pattern, glob and text
//! compiled at load.

use forge_core::relpath::name_of;
use std::borrow::Cow;

use forge_core::glob::{Dialect, Filling, GlobTemplate, Polarity, has_wildcard};
use forge_core::keypath::KeyPath;
use forge_core::template::{Hole, Template};
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Deserializer};

use crate::fields::refused_at;
use crate::ids::FactName;
use crate::issues::RefusedEntry;
use crate::model::condition::KeyTest;
use crate::model::ecosystem::ManagerCommand;
use crate::model::holes::holes;
use crate::model::items::{BaseRef, Phase};
use crate::model::values::{
    Anchor, DataFormat, FilePattern, FilePatterns, GlobEntry, Globs, LiteralPath, Pattern, True, Written,
};
use forge_core::pattern::Replacement;

/// A `files` enforcement.
#[derive(Debug, Clone)]
pub struct FilesCheck {
    /// The phase it runs in.
    pub(crate) phase: Phase,
    /// What it compares against.
    pub base: BaseRef,
    /// Its form.
    pub form: FilesForm,
}

/// A `files` enforcement's form.
#[derive(Debug, Clone)]
pub enum FilesForm {
    /// Changing one file needs another to change.
    Pair(Pair),
    /// Each file has a companion.
    Companion(Companion),
    /// Files that must not change.
    Immutable(Immutable),
    /// Files that must not exist.
    Forbidden(Forbidden),
    /// A new name needs related files.
    Related(Related),
}

impl FilesForm {
    /// Whether the form compares the change with its base (a pair, immutable files): with no base it does not
    /// apply.
    pub(crate) fn compares_with_base(&self) -> bool {
        matches!(self, FilesForm::Pair(_) | FilesForm::Companion(_) | FilesForm::Immutable(_))
    }

    /// Whether the form judges a file against the change's other files (a pair, related files): only the whole
    /// turn's change can answer it, never one edit's (09.59).
    pub fn across_files(&self) -> bool {
        matches!(self, FilesForm::Pair(_) | FilesForm::Companion(_) | FilesForm::Related(_))
    }
}

/// A placeholder of a `files` message: one its form gives (`H`), or `{managers[<fact>].<key>}` (04.64).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said<H> {
    /// What the form gives.
    Form(H),
    /// A command of the package manager a fact names.
    Manager(ManagerSays),
}

/// `{managers[<fact>].<key>}`: the command `key` of the manager the unit's `fact` names, else the fact's value (04.64).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagerSays {
    /// The fact, an ecosystem's `manager`.
    pub fact: FactName,
    /// The command.
    pub command: ManagerCommand,
}

impl<H: Hole> Hole for Said<H> {
    fn parse(name: &str) -> Result<Said<H>, String> {
        let Some(rest) = name.strip_prefix("managers[") else {
            return H::parse(name).map(Said::Form);
        };
        let (fact, key) = rest.split_once("].").ok_or("a manager's command is {managers[<fact>].<key>} (04.64)")?;
        Ok(Said::Manager(ManagerSays {
            fact: FactName::parse(fact).map_err(|e| e.to_string())?,
            command: key.parse().map_err(|_| format!("{key} is no command of a manager: add, sync or exec (04.64)"))?,
        }))
    }
}

/// A message of a `files` form.
pub type Says<H> = Template<Said<H>>;

holes! {
    /// The message of a pair about one file (04.60).
    PairFile {
        /// The file.
        File,
        /// The first group of the first `if` set's content.
        If,
    }
    /// The message of a pair about one group (04.60).
    PairGroup {
        /// The group's directory.
        Dir,
        /// The value a need's key has now.
        Value,
        /// The first group of the first `if` set's content.
        If,
    }
    /// The message of a pair about the whole change (04.60).
    PairOnce {
        /// The first files, and how many more.
        Files,
        /// Every group's directory.
        Groups,
        /// The first group of the first `if` set's content.
        If,
    }
    /// The message about a file with no companion (04.59).
    NoCompanion {
        /// The file.
        File,
    }
    /// The message about a companion without its line (04.59).
    Unmatched {
        /// The file.
        File,
        /// Its companion.
        Companion,
    }
    /// The path of a companion (04.59).
    CompanionPath {
        /// The file.
        File,
        /// Its directory.
        Dir,
    }
    /// The message about an immutable file (04.61).
    Changed {
        /// The file.
        File,
        /// `modified` or `deleted`.
        What,
    }
    /// The message about a forbidden file (04.62).
    Forbade {
        /// The file.
        File,
        /// The file it copies (`copy_of`).
        Original,
    }
    /// The message about the names a related file lacks (04.63).
    Lacking {
        /// The file.
        File,
        /// Its directory.
        Dir,
        /// Its name without its extension.
        Stem,
        /// The related file.
        Related,
        /// The names it lacks.
        Missing,
    }
    /// The message about a name of a file no related file mentions (04.63).
    Unmentioned {
        /// The file.
        File,
        /// Its directory.
        Dir,
        /// Its name without its extension.
        Stem,
        /// The first related file.
        Related,
        /// The name.
        Name,
    }
    /// A path or a mention made of a file's own (04.63).
    OwnPath {
        /// The file.
        File,
        /// Its directory.
        Dir,
        /// Its name.
        Name,
        /// Its name without its extension.
        Stem,
        /// Its path below its package.
        Module,
    }
    /// A path a `files_via` rule makes of a file's (04.129).
    ViaPath {
        /// The file.
        File,
        /// Its directory.
        Dir,
        /// Its name.
        Name,
        /// Its name without its extension.
        Stem,
    }
    /// The group a need is asked for (04.58).
    OfGroup {
        /// The group's directory.
        Dir,
    }
}

/// Name globs (`matching`): a path matches when one of them matches it or its file name. They exclude nothing: a
/// `!` is refused (04.57).
#[derive(Debug, Clone)]
pub struct Matching(Globs);

impl Matching {
    /// Whether `path` or its file name matches one of the globs.
    pub fn is_match(&self, path: &str) -> bool {
        let name = name_of(path);
        self.0.is_match(path) || self.0.is_match(name)
    }
}

impl<'de> Deserialize<'de> for Matching {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Matching, D::Error> {
        let globs: Vec<NameGlob> = Vec::deserialize(d)?;
        Ok(Matching(Globs::from_entries(globs.into_iter().map(|NameGlob(glob)| glob).collect())))
    }
}

/// An entry of `matching`.
#[derive(Deserialize)]
#[serde(try_from = "String")]
struct NameGlob(GlobEntry);

impl TryFrom<String> for NameGlob {
    type Error = String;

    fn try_from(text: String) -> Result<NameGlob, String> {
        let entry = GlobEntry::parse(&text, Dialect::FILES).map_err(|e| e.to_string())?;
        match entry.polarity {
            Polarity::Include => Ok(NameGlob(entry)),
            Polarity::Exclude => Err(format!("{text}: these globs exclude nothing (04.57)")),
        }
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
    #[schemars(length(min = 1), with = "Vec<String>")]
    pub related: Vec<Via>,
}

/// The files a `files_via` rule makes of one (04.129).
#[derive(Debug, Clone, Deserialize)]
#[serde(try_from = "String")]
pub enum Via {
    /// The file at a path.
    Path(Template<ViaPath>),
    /// The unit's files a glob matches.
    Glob(GlobTemplate<ViaPath>),
}

impl TryFrom<String> for Via {
    type Error = String;

    #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
    fn try_from(text: String) -> Result<Via, String> {
        let path = Template::parse(&text).map_err(|e| e.to_string())?;
        if has_wildcard(&path.fill(|_| "".into())) {
            GlobTemplate::parse(&text, Dialect::FILES).map(Via::Glob).map_err(|e| e.to_string())
        } else {
            Ok(Via::Path(path))
        }
    }
}

/// A content test: a pattern over the first `lines` lines (all without).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "ContentTest")]
pub struct Content {
    /// The pattern; its first group is what the test gives.
    pub(crate) pattern: Pattern,
    /// How many lines it reads.
    pub(crate) lines: Option<u32>,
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
        let caps = self.pattern.captures(t)?;
        Some(caps.get(1).map(|m| m.as_str().to_owned()))
    }
}

/// What counts as a change of a file (`compare`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Compare {
    /// Lines left out.
    pub skip: Option<Vec<Pattern>>,
    /// Comment lines left out (as the file's language writes them, 03.58).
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

/// A block as written: `from`, then `through`, `until` or `balance`, one of them.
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
        let end = match (b.through, b.until, b.balance) {
            (Some(t), None, None) => BlockEnd::Through(t),
            (None, Some(u), None) => BlockEnd::Until(u),
            (None, None, Some(pair)) => match pair.chars().collect::<Vec<_>>().as_slice() {
                &[open, close] => BlockEnd::Balance(open, close),
                _ => return Err(format!("balance is an opening and a closing character, not {pair:?}")),
            },
            _ => return Err("a block ends by through, until or balance, one of them".to_owned()),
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
    pub(crate) fn ranges(&self, lines: &[&str]) -> Vec<(usize, usize)> {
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

/// A file set (04.57): globs and `@role`s (`F`) narrowed by `matching` and `content`, a change counted as `compare`
/// reads it.
#[derive(Debug, Clone)]
pub struct Selection<F = FilePatterns> {
    /// Its files; absent: the rule's files.
    pub files: Option<F>,
    /// Name globs the files also match.
    pub matching: Option<Matching>,
    /// A content test the files pass.
    pub content: Option<Content>,
    /// What counts as a change.
    pub compare: Option<Compare>,
}

/// The files of a need: patterns whose globs may name the directory of the group it is asked for (`{dir}`).
#[derive(Debug, Clone)]
pub struct GroupFiles(Vec<GroupPattern>);

#[derive(Debug, Clone)]
enum GroupPattern {
    Everywhere(FilePattern),
    InGroup { polarity: Polarity, anchor: Anchor, glob: GlobTemplate<OfGroup> },
}

impl GroupFiles {
    /// Reads a file-pattern list whose globs may hold `{dir}`.
    #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
    pub(crate) fn parse(list: &[String]) -> Result<GroupFiles, RefusedEntry> {
        RefusedEntry::each(list, |text| {
            if let Written::Glob { polarity, anchor, glob } = Written::of(text) {
                let template = GlobTemplate::parse(glob, Dialect::FILES).map_err(|e| e.to_string())?;
                if template.holes().next().is_some() {
                    return Ok(GroupPattern::InGroup { polarity, anchor, glob: template });
                }
            }
            FilePattern::parse(text).map(GroupPattern::Everywhere)
        })
        .map(GroupFiles)
    }

    /// The list of a place with no group, which `{dir}` cannot stand in.
    pub(crate) fn everywhere(&self) -> Result<FilePatterns, RefusedEntry> {
        let entry = |e: &GroupPattern| match e {
            GroupPattern::Everywhere(p) => Ok(p.clone()),
            GroupPattern::InGroup { glob, .. } => Err(format!(
                "{glob}: {{dir}} is the directory of a group, which only the needs of a pair with group have (04.58)"
            )),
        };
        RefusedEntry::each(&self.0, entry).map(FilePatterns::from)
    }

    /// The list for the group at `dir`.
    pub fn at(&self, dir: &str) -> FilePatterns {
        let entry = |e: &GroupPattern| match e {
            GroupPattern::Everywhere(p) => p.clone(),
            GroupPattern::InGroup { polarity, anchor, glob } => FilePattern::Glob {
                polarity: *polarity,
                anchor: *anchor,
                glob: glob.fill(|OfGroup::Dir| Filling::Text(dir.into())),
            },
        };
        FilePatterns::from(self.0.iter().map(entry).collect::<Vec<_>>())
    }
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

/// `pair` with `needs` (04.58, 04.60).
#[derive(Debug, Clone)]
pub struct Pair {
    /// The files whose change asks for the others.
    pub changed: Selection,
    /// Deleted files ask too.
    pub deleted: bool,
    /// Groups the change by the nearest directory holding a file.
    pub group: Option<Group>,
    /// What must change too.
    pub needs: Vec<Need>,
    /// Preconditions that must hold in the project.
    pub if_: Vec<Selection>,
    /// What it reports, and as how many findings.
    pub says: PairSays,
}

/// What must change with a pair's files.
#[derive(Debug, Clone)]
pub enum Need {
    /// Any of these.
    Any(Vec<Need>),
    /// The value at a key path of a file.
    Key {
        /// The file.
        file: Template<OfGroup>,
        /// Its format.
        format: DataFormat,
        /// The key path.
        key: KeyPath,
    },
    /// A file of a set.
    File {
        /// The set.
        set: Selection<GroupFiles>,
        /// Only files the change created.
        added: bool,
    },
}

/// A pair's message, by how it reports (04.60).
#[derive(Debug, Clone)]
pub enum PairSays {
    /// One finding per file.
    File(Says<PairFile>),
    /// One finding per group.
    Group(Says<PairGroup>),
    /// One finding for the change.
    Once(Says<PairOnce>),
}

/// A pair's groups.
#[derive(Debug, Clone)]
pub struct Group {
    /// The file whose nearest directory is the group.
    pub nearest: LiteralPath,
    /// A key of that file that leaves the group out, with the format it is read in.
    pub unless: Option<(DataFormat, KeyTest)>,
}

/// `pair` with `companion` (04.59).
#[derive(Debug, Clone)]
pub struct Companion {
    /// The files that have one.
    pub changed: Selection,
    /// Its paths, the first existing one chosen.
    pub first: Vec<Template<CompanionPath>>,
    /// Where the companion of any file may be.
    pub places: FilePatterns,
    /// A line the companion holds.
    pub line: Pattern,
    /// The message when there is none.
    pub says: Says<NoCompanion>,
    /// The message when the companion lacks the line.
    pub unmatched: Says<Unmatched>,
}

/// `immutable` (04.61).
#[derive(Debug, Clone)]
pub struct Immutable {
    /// The files.
    pub set: Selection,
    /// The message.
    pub says: Says<Changed>,
}

/// `forbidden` (04.62).
#[derive(Debug, Clone)]
pub struct Forbidden {
    /// Its files; absent: the rule's files.
    pub files: Option<FilePatterns>,
    /// A content test.
    pub content: Option<Content>,
    /// A git attribute the files have or lack.
    pub attribute: Option<Attribute>,
    /// Only files the change created.
    pub added: bool,
    /// Only files over this size.
    pub size_over: Option<u64>,
    /// Copies of another file.
    pub copy_of: Option<CopyOf>,
    /// Where a finding is placed; absent: at the file.
    pub at: Option<Placement>,
    /// Files whose change asks the set's files below their directory.
    pub depends_on: Option<FilePatterns>,
    /// The message.
    pub says: Says<Forbade>,
}

/// A test of a git attribute (04.62): `name` (it is set) or `name=value`; `!` before it negates it.
#[derive(Debug, Clone)]
pub struct Attribute {
    /// Its name.
    pub name: String,
    value: Option<String>,
    negated: bool,
}

impl Attribute {
    /// Reads `name`, `name=value` or either after `!`.
    pub(crate) fn parse(text: &str) -> Result<Attribute, String> {
        let (negated, rest) = text.strip_prefix('!').map_or((false, text), |rest| (true, rest));
        let (name, value) = rest.split_once('=').map_or((rest, None), |(n, v)| (n, Some(v.to_owned())));
        if name.is_empty() || name.contains(char::is_whitespace) {
            return Err(format!("{text:?} is no attribute: name, name=value, or either after ! (04.62)"));
        }
        Ok(Attribute { name: name.to_owned(), value, negated })
    }

    /// Whether a file whose attribute git gives as `held` passes the test.
    pub fn holds(&self, held: Option<&str>) -> bool {
        let is = match (&self.value, held) {
            (_, None) => false,
            (Some(want), Some(v)) => v == want,
            (None, Some(v)) => v != "false",
        };
        is != self.negated
    }
}

/// A copy's name, and its original's.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(try_from = "CopyText")]
#[schemars(with = "CopyText")]
pub struct CopyOf(Replacement);

impl CopyOf {
    /// The name of the file `name` copies; `None`: it is no copy's.
    pub fn original(&self, name: &str) -> Option<String> {
        self.0.first(name)
    }
}

/// A copy as written.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "CopyOf")]
struct CopyText {
    /// The copy's name.
    pattern: Pattern,
    /// The original's name, with the pattern's groups.
    original: String,
}

impl TryFrom<CopyText> for CopyOf {
    type Error = String;

    fn try_from(w: CopyText) -> Result<CopyOf, String> {
        Replacement::new(w.pattern, w.original).map(CopyOf).map_err(|e| refused_at("/original", e))
    }
}

/// Where a `forbidden` finding is placed (04.62).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Placement {
    /// The shallowest directory every file of which is in the set.
    Directory,
    /// The shallowest directory holding one of these files.
    Marker(Vec<LiteralPath>),
    /// The sibling of this name, where git does not ignore it.
    Sibling(LiteralPath),
}

/// `related` (04.63).
#[derive(Debug, Clone)]
pub struct Related {
    /// Its files; absent: the rule's files.
    pub files: Option<FilePatterns>,
    /// Name globs.
    pub named: Option<FilePatterns>,
    /// How names are read.
    pub names: Names,
    /// The related files.
    pub related: RelatedFiles,
    /// The markers of a package directory (`{module}`).
    pub package: Vec<LiteralPath>,
    /// What the related files hold.
    pub asks: RelatedAsks,
    /// Comment lines of the related files left out.
    pub comments: bool,
}

/// The related files of a file.
#[derive(Debug, Clone)]
pub enum RelatedFiles {
    /// Those at these paths.
    At(Vec<Template<OwnPath>>),
    /// The files of a set for which a text reads as it does for the file.
    Same {
        /// The set.
        files: FilePatterns,
        /// The text.
        text: Template<OwnPath>,
    },
}

/// What the related files of a file hold (04.63).
#[derive(Debug, Clone)]
pub enum RelatedAsks {
    /// Every name the file declares.
    Names(Says<Lacking>),
    /// A mention of the file.
    Mention {
        /// The mention.
        text: Template<OwnPath>,
        /// Only where the first related file names another file of the set.
        established: bool,
        /// The message.
        says: Says<Unmentioned>,
    },
}

/// How a file's names are read.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Names {
    /// The sources, the first that applies read.
    #[schemars(length(min = 1))]
    pub(crate) first: Vec<NameSource>,
    /// Only names the base did not have.
    pub(crate) new: Option<True>,
    /// Patterns of names the base had.
    pub(crate) known: Option<Vec<Pattern>>,
}

/// A source of names: captures of `pattern`, within blocks, or each block's first group holding `has`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct NameSource {
    /// The names it captures.
    pub(crate) pattern: Option<Pattern>,
    /// The blocks it reads.
    pub(crate) within: Option<Block>,
    /// A pattern a block holds.
    pub(crate) has: Option<Pattern>,
}

impl NameSource {
    /// The names of `lines`, with their line; `None`: the source does not apply.
    pub(crate) fn names(&self, lines: &[&str]) -> Option<Vec<(String, u32)>> {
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
        let captures = self.within.as_ref()?.from.captures(block[0])?;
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
