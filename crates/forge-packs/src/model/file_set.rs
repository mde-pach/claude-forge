//! Which files (04.57): the globs and `@role`s that name them, narrowed by what they hold and by what the change made
//! of them; and the files beside a file.

use std::borrow::Cow;

use forge_core::glob::{Dialect, Filling, GlobTemplate, Polarity, has_wildcard};
use forge_core::holes;
use forge_core::pattern::Replacement;
use forge_core::relpath::name_of;
use forge_core::template::{Hole, Template};
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Deserializer};

use crate::issues::RefusedEntry;
use crate::model::steps::Part;
use crate::model::value_at::Nearest;
use crate::model::values::{Anchor, FilePattern, FilePatterns, GlobEntry, Globs, LiteralPath, Pattern, Written};

/// What the change made of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// The base did not have it.
    Created,
    /// The base had it, and it is there.
    Modified,
    /// It is not there any more.
    Deleted,
}

/// A file set (04.57): what is given of it, a file must pass.
#[derive(Debug, Clone)]
pub struct FileSet<F = FilePatterns> {
    /// Its files; absent: the rule's files.
    pub files: Option<F>,
    /// Name globs the files also match.
    pub matching: Option<Matching>,
    /// What the file holds: as it is now, or as it was where only a file that was there is asked for.
    pub content: Option<Content>,
    /// What the change made of the file, one of these; none: nothing is asked.
    pub change: Vec<Change>,
    /// What is no change of the file.
    pub ignore: Option<Ignore>,
    /// The nearest file of a name, which it has.
    pub nearest: Option<Nearest>,
    /// A git attribute it has or lacks.
    pub attribute: Option<Attribute>,
    /// It is over this size, in bytes, and was not before the change.
    pub size_over: Option<u64>,
}

impl<F> FileSet<F> {
    /// The set of `files`, nothing else asked.
    pub(crate) fn of(files: Option<F>) -> FileSet<F> {
        let (matching, content, ignore, nearest, attribute, size_over) = (None, None, None, None, None, None);
        FileSet { files, matching, content, change: Vec::new(), ignore, nearest, attribute, size_over }
    }
}

impl FileSet<GroupFiles> {
    /// The set for the group at `dir`.
    pub fn at(&self, dir: &str) -> FileSet {
        let FileSet { files, matching, content, change, ignore, nearest, attribute, size_over } = self.clone();
        let files = files.map(|files| files.at(dir));
        FileSet { files, matching, content, change, ignore, nearest, attribute, size_over }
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
        let entry = GlobEntry::parse(&text, Dialect::Files).map_err(|e| e.to_string())?;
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
    pub fn test(&self, text: &str) -> Option<Option<String>> {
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

/// What is no change of a file: blank lines, and these.
#[derive(Debug, Clone)]
pub struct Ignore {
    /// The lines left out, by the first entry that takes one.
    pub parts: Vec<Ignored>,
    /// Indentation too.
    pub indent: bool,
    /// Of the lines left, all but what this matches, spaces read as one.
    pub only: Option<Pattern>,
}

/// Lines left out of a comparison.
#[derive(Debug, Clone)]
pub enum Ignored {
    /// Those that are only a comment, as the file's language writes them (03.58).
    Comments,
    /// Parts of the text.
    Part(Part),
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

holes! {
    /// The group a need is asked for (04.58).
    pub OfGroup {
        /// The group's directory.
        Dir,
    }
    /// A path or a mention made of a file's own (04.63).
    pub OwnPath {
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
    /// What the path of a companion is made of (04.59).
    pub(crate) CompanionPath {
        /// The file.
        File,
        /// Its directory.
        Dir,
    }
    /// What a path a `files_via` rule makes of a file's is made of (04.129).
    pub(crate) ViaPath {
        /// The file.
        File,
        /// Its directory.
        Dir,
        /// Its name.
        Name,
        /// Its name without its extension.
        Stem,
    }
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
                let template = GlobTemplate::parse(glob, Dialect::Files).map_err(|e| e.to_string())?;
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
    pub(crate) fn at(&self, dir: &str) -> FilePatterns {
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

/// The files beside a file, by each of these in turn.
#[derive(Debug, Clone)]
pub struct Beside {
    /// How each is found.
    pub paths: Vec<BesidePath>,
    /// The markers of a package directory (`{module}`).
    pub package: Vec<LiteralPath>,
}

impl Beside {
    /// Those of `paths`, which say no `{module}`.
    pub(crate) fn of(paths: Vec<BesidePath>) -> Beside {
        Beside { paths, package: Vec::new() }
    }
}

/// How a file beside another is found.
#[derive(Debug, Clone)]
pub enum BesidePath {
    /// The one at a path.
    At(Template<OwnPath>),
    /// Those a glob matches.
    Glob(GlobTemplate<OwnPath>),
    /// The one in its directory whose name is the file's with some of it replaced; none where the name does not match.
    Renamed(Replacement),
    /// The others of a list for which a text reads as it does for the file.
    Same {
        /// The list.
        files: FilePatterns,
        /// The text.
        text: Template<OwnPath>,
    },
}

/// Reads a text of a place that takes the placeholders `H`, which are among a file's own.
#[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
pub(crate) fn own_path<H: Hole>(text: &str) -> Result<Template<OwnPath>, String> {
    Template::<H>::parse(text).and_then(|_| Template::parse(text)).map_err(|e| e.to_string())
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
    #[serde(deserialize_with = "via")]
    #[schemars(length(min = 1), with = "Vec<String>")]
    pub related: Beside,
}

fn via<'de, D: Deserializer<'de>>(d: D) -> Result<Beside, D::Error> {
    Ok(Beside::of(Vec::<Via>::deserialize(d)?.into_iter().map(|Via(path)| path).collect()))
}

/// An entry of `related`.
#[derive(Deserialize)]
#[serde(try_from = "String")]
struct Via(BesidePath);

impl TryFrom<String> for Via {
    type Error = String;

    #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
    fn try_from(text: String) -> Result<Via, String> {
        let path = own_path::<ViaPath>(&text)?;
        if has_wildcard(&path.fill(|_| "".into())) {
            GlobTemplate::parse(&text, Dialect::Files).map(|g| Via(BesidePath::Glob(g))).map_err(|e| e.to_string())
        } else {
            Ok(Via(BesidePath::At(path)))
        }
    }
}
