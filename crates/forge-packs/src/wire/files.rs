//! The wire types of a `files` enforcement (spec 04.56–04.66): `says`, `phase`, `base` and its form as written; compiled
//! by `load/items/files.rs`.

use forge_core::pattern::Replacement;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::fields::refused_at;
use crate::model::file_set::{Content, Matching};
use crate::model::files::{Placement, Report};
use crate::model::items::{BaseRef, Phase};
use crate::model::steps::Part;
use crate::model::value_at::KeyTest;
use crate::model::values::{LiteralPath, Pattern, True};

/// A `files` enforcement as written: the four forms as fields, exactly one given.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("oneOf" = [{"required": ["pair"]}, {"required": ["immutable"]}, {"required": ["forbidden"]}, {"required": ["related"]}]))]
pub(crate) struct Files {
    pub(crate) phase: Option<Phase>,
    pub(crate) base: Option<BaseRef>,
    #[schemars(length(min = 1))]
    pub(crate) says: String,
    pub(crate) pair: Option<Pair>,
    pub(crate) immutable: Option<Selection>,
    pub(crate) forbidden: Option<Forbidden>,
    pub(crate) related: Option<Related>,
}

/// A file set (04.57): globs and `@role`s narrowed by `matching` and `content`, a change counted as `compare`
/// reads it. The `immutable` form is one.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Selection {
    /// Globs and `@role`s, unit-relative (`/glob` anchored at the root, `!` excludes, `{dir}` a group's
    /// directory); absent: the rule's files.
    pub(crate) files: Option<Vec<String>>,
    /// Name globs the files also match.
    pub(crate) matching: Option<Matching>,
    /// A content test the files pass.
    pub(crate) content: Option<Content>,
    /// What counts as a change.
    pub(crate) compare: Option<Compare>,
}

/// A file set of a pair: a selection, or `any` of several sets.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub(crate) struct FileSet {
    /// The selection.
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    pub(crate) set: Selection,
    /// Only files the change created.
    pub(crate) added: Option<True>,
    /// Deleted files count too.
    pub(crate) deleted: Option<True>,
    /// A key path of the set's first file whose value must change.
    #[schemars(with = "Option<String>")]
    pub(crate) key: Option<forge_core::keypath::KeyPath>,
    /// Any of these sets.
    pub(crate) any: Option<Vec<FileSet>>,
}

/// What a pair's changes are grouped by.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Group {
    /// The file whose nearest directory is the group.
    pub(crate) nearest: LiteralPath,
    /// A key of that file that leaves the group out.
    pub(crate) unless: Option<KeyTest>,
}

/// `pair` (04.58–04.60).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pair {
    /// The files whose change asks for the others.
    pub(crate) changed: Option<FileSet>,
    /// Groups the change by the nearest directory holding a file.
    pub(crate) group: Option<Group>,
    /// What must change too.
    pub(crate) needs: Option<Vec<FileSet>>,
    /// Each file's companion.
    pub(crate) companion: Option<Companion>,
    /// Preconditions that must hold in the project.
    #[serde(rename = "if")]
    pub(crate) if_: Option<Vec<FileSet>>,
    /// How it reports.
    pub(crate) report: Option<Report>,
}

/// A pair's companion of each file.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Companion {
    /// Path templates, the first existing one chosen.
    pub(crate) first: Vec<String>,
    /// A line the companion holds.
    pub(crate) line: Pattern,
    /// The message when the companion lacks it.
    pub(crate) unmatched: String,
}

/// `forbidden` (04.62).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Forbidden {
    /// Globs and `@role`s; absent: the rule's files.
    pub(crate) files: Option<Vec<String>>,
    /// A content test.
    pub(crate) content: Option<Content>,
    /// A git attribute (`name` or `name=value`) the files have; `!` before it: they do not have it.
    pub(crate) attribute: Option<String>,
    /// Only files the change created.
    pub(crate) added: Option<True>,
    /// Only files over this size.
    pub(crate) size_over: Option<u64>,
    /// Copies of another file.
    pub(crate) copy_of: Option<CopyOf>,
    /// Where a finding is placed; absent: at the file.
    pub(crate) at: Option<Placement>,
    /// A name beside each file, which git does not ignore: the finding is there.
    pub(crate) unignored_sibling: Option<LiteralPath>,
}

/// `related` (04.63).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Related {
    /// Globs and `@role`s; absent: the rule's files.
    pub(crate) files: Option<Vec<String>>,
    /// How names are read.
    pub(crate) names: Names,
    /// The related files.
    pub(crate) related: RelatedFiles,
    /// The markers of a package directory (`{module}`).
    pub package: Option<Vec<LiteralPath>>,
    /// The file's mention its related files hold, instead of its names.
    pub(crate) mention: Option<String>,
}

/// The related files of a file: path templates, or the set's files sharing a template's value.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RelatedFiles {
    /// Path templates.
    pub(crate) templates: Option<Vec<String>>,
    /// Globs of the files `same` compares.
    pub(crate) files: Option<Vec<String>>,
    /// A template whose value the related files share.
    pub(crate) same: Option<String>,
}

/// How a file's names are read.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Names {
    /// The sources, the first that applies read.
    #[schemars(length(min = 1))]
    pub(crate) first: Vec<NameSource>,
}

/// A source of names: captures of `pattern`, within blocks, or each block's first group holding `has`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct NameSource {
    /// The names it captures.
    pub(crate) pattern: Option<Pattern>,
    /// The blocks it reads.
    pub(crate) within: Option<Part>,
    /// A pattern a block holds.
    pub(crate) has: Option<Pattern>,
}

/// What counts as a change of a file (`compare`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Compare {
    /// Lines left out.
    pub(crate) skip: Option<Vec<Pattern>>,
    /// Comment lines left out (as the file's language writes them, 03.58).
    pub(crate) comments: Option<True>,
    /// Blocks of lines left out.
    pub(crate) blocks: Option<Vec<Part>>,
    /// Indentation ignored.
    pub(crate) indent: Option<True>,
    /// Only what this matches counts.
    pub(crate) only: Option<Pattern>,
}

/// A copy's name, and its original's.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(try_from = "CopyText")]
#[schemars(with = "CopyText")]
pub(crate) struct CopyOf(pub(crate) Replacement);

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
