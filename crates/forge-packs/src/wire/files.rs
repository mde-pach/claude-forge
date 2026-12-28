//! What an enforcement asks of files, as written (spec 04.56–04.66), compiled by `load/items/files.rs`; and the file set
//! (04.57) every enforcement names its files with.

use forge_core::pattern::Replacement;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use super::file_test::{Content, Held, Nearest};
use super::{OneOrMany, True, marker};
use crate::fields::part;
use crate::model::file_set::{Attribute, Change};
use crate::model::items::{BaseRef, Phase};
use crate::model::steps::{Part, Step, replacement};

/// Which of the files of the rule's scope an entry is about, all that is written here holding for each; left out, all of
/// them. `content`, `key` and the tests read the file as it is now; as it was before the change, when `change` asks for a
/// file that was there (`modified`, `deleted`) and not for a created one.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub(crate) struct FileSet {
    /// Which files. A glob is relative to the unit, or to the repository when it starts with `/`; `@role` is the files of
    /// a role, `@role/**/*.sql` those of them that match; `!` takes out.
    pub(crate) files: Option<OneOrMany<String>>,
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    #[schemars(with = "crate::fields::Flat<Held>")]
    pub(crate) held: Held,
    /// What the file must not hold; of a list, none of them.
    pub(crate) not: Option<OneOrMany<Held>>,
    /// What happened to the file. Left out: nothing is asked in `forbidden`; created or modified elsewhere.
    pub(crate) change: Option<OneOrMany<Change>>,
    /// What is no change: taken out of both texts before they are compared.
    #[schemars(length(min = 1))]
    pub(crate) ignore: Option<Vec<Ignored>>,
    /// A git attribute the file has: `name`, `name=value`; `!` before it: does not have.
    pub(crate) attribute: Option<Attribute>,
    /// The file is bigger than this, in bytes.
    pub(crate) size_over: Option<u64>,
    /// Git marks the file executable.
    #[serde(default, deserialize_with = "marker")]
    #[schemars(with = "Option<True>")]
    pub(crate) executable: bool,
    /// The nearest file of this name, in the file's directory or above it, and what is asked of it.
    pub(crate) nearest: Option<Nearest>,
}

/// What is no change of a file: its comments (`comments`), as its language writes them; what a regular expression matches
/// (`re:…`); or a part of its text.
#[derive(Debug, Clone, JsonSchema)]
#[schemars(untagged)]
pub(crate) enum Ignored {
    Text(#[schemars(regex(pattern = r"^(comments$|re:.)"))] String),
    Part(Part),
}

// each form is told by how it is written, and read with its own error
impl<'de> Deserialize<'de> for Ignored {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Ignored, D::Error> {
        match Value::deserialize(d)? {
            Value::String(text) => Ok(Ignored::Text(text)),
            written => part(&written, "").map(Ignored::Part).map_err(serde::de::Error::custom),
        }
    }
}

/// What every entry can have beside its check.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub(crate) struct Entry {
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    #[schemars(with = "crate::fields::Flat<FileSet>")]
    pub(crate) set: FileSet,
    /// The language the files are of.
    pub(crate) language: Option<String>,
    /// The message of a finding the check itself has no words for; left out, the rule's description. For files
    /// (`forbidden`, `needs`, `beside`): with `{files}` or `{groups}` in it, it is said once; with the `{dir}` of
    /// `nearest`, once for each; else once for each file.
    #[schemars(length(min = 1))]
    pub(crate) says: Option<String>,
}

/// Files that may not be so (`forbidden`), files whose change asks for another change (`needs`), or files that need
/// another beside them (`beside`): one of the three.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields, extend(
    "oneOf" = [{"required": ["forbidden"]}, {"required": ["needs"]}, {"required": ["beside"]}]
))]
pub(crate) struct Files {
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    #[schemars(with = "crate::fields::Flat<Entry>")]
    pub(crate) entry: Entry,
    /// The files may not be there. The finding stands at the first place that `content` or `key` matched, else at the
    /// file; for files named by a glob that ends in `/**` and nothing more, it is said once, at the directory. With
    /// `nearest` or `beside`, asked again when that other file changes.
    pub(crate) forbidden: Option<Forbidden>,
    /// What must have changed too: each of these. With `nearest`, the files under one are a group, and each group asks.
    #[schemars(length(min = 1))]
    pub(crate) needs: Option<Vec<Need>>,
    /// The file each needs beside it, `{beside}` in the message, and what is asked of it; alone, that it is there. Asked
    /// when the file was made or changed, and when the file beside it was made, changed or removed.
    pub(crate) beside: Option<Beside>,
    pub(crate) phase: Option<Phase>,
    pub(crate) base: Option<BaseRef>,
}

/// `true`, or only where another file is there.
#[derive(Debug, Clone, JsonSchema)]
#[schemars(untagged)]
pub(crate) enum Forbidden {
    Always(True),
    Beside(ForbiddenBeside),
}

/// Only where this other file is there: `{beside}`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ForbiddenBeside {
    pub(crate) beside: FirstOf,
}

/// The first of these that is there.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FirstOf {
    #[schemars(length(min = 1))]
    pub(crate) first: Vec<BesidePath>,
}

impl<'de> Deserialize<'de> for Forbidden {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Forbidden, D::Error> {
        let written = Value::deserialize(d)?;
        let read = if written.is_object() {
            part(&written, "").map(Forbidden::Beside)
        } else {
            part(&written, "").map(Forbidden::Always)
        };
        read.map_err(serde::de::Error::custom)
    }
}

/// A path where `{file}` is the file, `{dir}` its folder, `{stem}` its name without extension; or its name made from the
/// file's.
#[derive(Debug, Clone, JsonSchema)]
#[schemars(untagged)]
pub(crate) enum BesidePath {
    Path(String),
    Made(Renamed),
}

/// A name made from another.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Renamed {
    /// What matches the first is replaced by the second, where `${1}` is a group.
    #[serde(deserialize_with = "replacement")]
    #[schemars(with = "(String, String)")]
    pub(crate) replace: Replacement,
}

impl<'de> Deserialize<'de> for BesidePath {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<BesidePath, D::Error> {
        match Value::deserialize(d)? {
            Value::String(path) => Ok(BesidePath::Path(path)),
            written => part(&written, "").map(BesidePath::Made).map_err(serde::de::Error::custom),
        }
    }
}

/// Files that must have changed, or one of several sets of them.
#[derive(Debug, Clone, JsonSchema)]
#[schemars(untagged)]
pub(crate) enum Need {
    Any(AnyOf),
    Files(Box<FileSet>),
}

/// One of these.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AnyOf {
    #[schemars(length(min = 2))]
    pub(crate) any: Vec<FileSet>,
}

impl<'de> Deserialize<'de> for Need {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Need, D::Error> {
        let written = Value::deserialize(d)?;
        let read = if written.get("any").is_some() {
            part(&written, "").map(Need::Any)
        } else {
            part(&written, "").map(Need::Files)
        };
        read.map_err(serde::de::Error::custom)
    }
}

/// The file beside another, and what is asked of it.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend(
    "oneOf" = [{"required": ["first"]}, {"required": ["every"]}],
    "dependentRequired" = {"mention": ["names"]}
))]
pub(crate) struct Beside {
    /// The first of these that is there.
    #[schemars(length(min = 1))]
    pub(crate) first: Option<Vec<BesidePath>>,
    /// Every one that is there; none is fine.
    #[schemars(length(min = 1))]
    pub(crate) every: Option<Vec<BesidePath>>,
    /// What it holds.
    pub(crate) content: Option<Content>,
    /// The names in the file, taken by these steps. Where the other file already holds one of them, it must hold those the
    /// change adds: `{missing}` are the ones it does not.
    pub(crate) names: Option<Names>,
    /// Beside `names`: what must stand in one of these files instead of the names: `{stem}`. Asked only where the first of
    /// them says it of the files next to this one.
    pub(crate) mention: Option<String>,
    /// Git ignores it, or does not; whether it is there or not. A change of a `.gitignore` above it asks again.
    pub(crate) git_ignored: Option<bool>,
}

/// The steps that take a file's names, or the first of several whose part is in the file, even if it names nothing there.
#[derive(Debug, Clone, JsonSchema)]
#[schemars(untagged)]
pub(crate) enum Names {
    One(#[schemars(length(min = 1))] Vec<Step>),
    First(FirstNames),
}

/// The first of these whose part is in the file.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FirstNames {
    #[schemars(length(min = 2), inner(length(min = 1)))]
    pub(crate) first: Vec<Vec<Step>>,
}

impl<'de> Deserialize<'de> for Names {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Names, D::Error> {
        let written = Value::deserialize(d)?;
        let read =
            if written.is_array() { part(&written, "").map(Names::One) } else { part(&written, "").map(Names::First) };
        read.map_err(serde::de::Error::custom)
    }
}
