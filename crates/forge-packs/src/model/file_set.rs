//! Which files (04.57): the globs and `@role`s that name them, narrowed by what they hold and by what the change made
//! of them; and the files beside a file.

use forge_core::glob::{Dialect, Filling, Glob, GlobTemplate, Polarity, has_wildcard};
use forge_core::holes;
use forge_core::pattern::Replacement;
use forge_core::relpath::name_of;
use forge_core::template::Template;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::ids::{LanguageId, RoleName};
use crate::model::file_test::{FileTest, Nearest};
use crate::model::steps::Part;
use crate::model::values::{Anchor, FilePattern, FilePatterns, Pattern, Written};

/// What the change made of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema, strum::IntoStaticStr)]
#[serde(rename_all = "lowercase")]
#[strum(serialize_all = "lowercase")]
#[schemars(transform = crate::fields::words)]
pub enum Change {
    /// The base did not have it.
    Created,
    /// The base had it, and its text is another.
    Modified,
    /// It is not there any more.
    Deleted,
}

/// A file set (04.57): a file of it passes each test given.
#[derive(Debug, Clone)]
pub struct FileSet<F = FilePatterns> {
    /// Its files; absent: the rule's files.
    pub files: Option<F>,
    /// What a file holds.
    pub holds: FileTest,
    /// What it does not hold: none of these.
    pub not: Vec<FileTest>,
    /// What the change made of it, one of these; empty: the set does not say.
    pub change: Vec<Change>,
    /// What is no change of it, each taken out of its texts before they are compared.
    pub ignore: Vec<Ignored>,
    /// A git attribute it has or lacks.
    pub attribute: Option<Attribute>,
    /// It is over this size, in bytes, and was not before the change.
    pub size_over: Option<u64>,
    /// Git marks it executable.
    pub executable: bool,
    /// The nearest file of a name, which it has.
    pub nearest: Option<Nearest>,
}

impl<F> FileSet<F> {
    /// Whether it asks nothing of a file but where it is.
    pub fn is_of_places(&self) -> bool {
        let FileSet { files: _, holds, not, change, ignore: _, attribute, size_over, executable, nearest } = self;
        let any_text = holds.is_empty() && not.is_empty();
        let any_change = change.is_empty() && size_over.is_none();
        let any_to_git = attribute.is_none() && !executable;
        any_text && any_change && any_to_git && nearest.is_none()
    }

    /// The set with its files read by `files`.
    pub(crate) fn with<G>(self, files: impl FnOnce(F) -> G) -> FileSet<G> {
        let FileSet { files: own, holds, not, change, ignore, attribute, size_over, executable, nearest } = self;
        FileSet { files: own.map(files), holds, not, change, ignore, attribute, size_over, executable, nearest }
    }
}

/// The files an entry of `enforce` is about (04.57): of the files of the rule's scope.
#[derive(Debug, Clone)]
pub struct EntryFiles {
    /// The set.
    pub set: FileSet,
    /// The language they are of.
    pub language: Option<LanguageId>,
}

impl EntryFiles {
    /// Whether it is every file of the rule's scope.
    pub fn is_every_file(&self) -> bool {
        self.set.files.is_none() && self.set.is_of_places() && self.language.is_none()
    }
}

impl FileSet<GroupFiles> {
    /// The set for the group at `dir`.
    pub fn at(&self, dir: &str) -> FileSet {
        self.clone().with(|files| files.at(dir))
    }
}

/// What is no change of a file.
#[derive(Debug, Clone)]
pub enum Ignored {
    /// The lines that are only a comment, as the file's language writes them (03.58).
    Comments,
    /// What this matches.
    Matches(Pattern),
    /// Parts of the text.
    Part(Part),
}

/// A test of a git attribute (04.57): `name` (it is set) or `name=value`; `!` before it negates it.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(try_from = "String")]
#[schemars(with = "String", inline)]
pub struct Attribute {
    /// Its name.
    pub name: String,
    value: Option<String>,
    negated: bool,
}

impl TryFrom<String> for Attribute {
    type Error = String;

    fn try_from(text: String) -> Result<Attribute, String> {
        let (negated, rest) = text.strip_prefix('!').map_or((false, text.as_str()), |rest| (true, rest));
        let (name, value) = rest.split_once('=').map_or((rest, None), |(n, v)| (n, Some(v.to_owned())));
        if name.is_empty() || name.contains(char::is_whitespace) {
            return Err(format!("{text:?} is no attribute: name, name=value, or either after ! (04.57)"));
        }
        Ok(Attribute { name: name.to_owned(), value, negated })
    }
}

impl Attribute {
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
    /// A path or a mention made of a file's own (04.59).
    pub OwnPath {
        /// The file.
        File,
        /// Its directory.
        Dir,
        /// Its name without its extension.
        Stem,
    }
}

/// The files a change needs: patterns whose globs may name the directory of the group it is asked for (`{dir}`).
#[derive(Debug, Clone)]
pub struct GroupFiles(Vec<GroupPattern>);

/// An entry of [`GroupFiles`].
#[derive(Debug, Clone)]
pub(crate) enum GroupPattern {
    /// The same in every group.
    Everywhere(FilePattern),
    /// A glob that names the group's directory.
    InGroup { polarity: Polarity, anchor: Anchor, glob: GlobTemplate<OfGroup> },
}

impl GroupPattern {
    /// Compiles one entry, whose glob may hold `{dir}`.
    #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
    pub(crate) fn parse(text: &str) -> Result<GroupPattern, String> {
        if let Written::Glob { polarity, anchor, glob } = Written::of(text) {
            let template = GlobTemplate::parse(glob, Dialect::Files).map_err(|e| e.to_string())?;
            if template.holes().next().is_some() {
                return Ok(GroupPattern::InGroup { polarity, anchor, glob: template });
            }
        }
        FilePattern::parse(text).map(GroupPattern::Everywhere)
    }

    /// The role it names.
    pub(crate) fn role(&self) -> Option<&RoleName> {
        match self {
            GroupPattern::Everywhere(FilePattern::Role { role, .. }) => Some(role),
            GroupPattern::Everywhere(FilePattern::Glob { .. }) | GroupPattern::InGroup { .. } => None,
        }
    }

    /// Whether it names the group's directory.
    pub(crate) fn is_of_a_group(&self) -> bool {
        matches!(self, GroupPattern::InGroup { .. })
    }
}

impl From<Vec<GroupPattern>> for GroupFiles {
    fn from(entries: Vec<GroupPattern>) -> GroupFiles {
        GroupFiles(entries)
    }
}

impl GroupFiles {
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

/// How a file beside another is found.
#[derive(Debug, Clone, Deserialize)]
#[serde(try_from = "String")]
pub enum BesidePath {
    /// The one at a path; with a `/` at its end, a directory.
    At(Template<OwnPath>),
    /// Those a glob matches.
    Glob(GlobTemplate<OwnPath>),
    /// The one in its directory whose name is the file's with some of it replaced; none where the name does not match.
    Renamed(Replacement),
}

impl TryFrom<String> for BesidePath {
    type Error = String;

    #[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
    fn try_from(text: String) -> Result<BesidePath, String> {
        if text.starts_with(['@', '!', '/']) {
            return Err(format!("{text}: a file beside another is written as a path from the unit, or from {{dir}}"));
        }
        let path: Template<OwnPath> = Template::parse(&text).map_err(|e| e.to_string())?;
        if has_wildcard(&path.fill(|_| "".into())) {
            GlobTemplate::parse(&text, Dialect::Files).map(BesidePath::Glob).map_err(|e| e.to_string())
        } else {
            Ok(BesidePath::At(path))
        }
    }
}

/// One rule of a `files_via` data's `related` entry: a file whose name matches `named` is replaced by the files its
/// `related` templates name (04.129).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RelatedRule {
    /// Globs of the file's unit-relative path or name.
    #[schemars(length(min = 1), with = "Vec<String>")]
    named: Vec<NameGlob>,
    /// Path templates (`{file}`, `{dir}`, `{stem}`), a template with a wildcard a glob.
    #[schemars(length(min = 1), with = "Vec<String>")]
    pub related: Vec<BesidePath>,
}

impl RelatedRule {
    /// Whether it is about `path`.
    pub fn is_about(&self, path: &str) -> bool {
        self.named.iter().any(|NameGlob(glob)| glob.is_match(path) || glob.is_match(name_of(path)))
    }
}

/// An entry of `named`.
#[derive(Debug, Clone, Deserialize)]
#[serde(try_from = "String")]
struct NameGlob(Glob);

impl TryFrom<String> for NameGlob {
    type Error = String;

    fn try_from(text: String) -> Result<NameGlob, String> {
        match Polarity::read(&text) {
            (Polarity::Include, glob) => Glob::new(glob, Dialect::Files).map(NameGlob).map_err(|e| e.to_string()),
            (Polarity::Exclude, _) => Err(format!("{text}: these globs exclude nothing (04.129)")),
        }
    }
}
