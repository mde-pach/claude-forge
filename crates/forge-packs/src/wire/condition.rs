//! The `when:` Condition (spec 03, Formats "Condition"), one wire type for every site.

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use super::{OneOrMany, True};
use crate::model::condition::AtomKind;
pub(crate) use crate::model::condition::ValueKind;
pub(crate) use crate::model::values::{Place, UnitIs};

/// A condition: a mapping of atoms and combinators, holding when each of its keys holds.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("minProperties" = 1))]
pub(crate) struct Condition {
    /// Holds when every condition holds.
    pub(crate) all: Option<Vec<Condition>>,
    /// Holds when one condition holds.
    pub(crate) any: Option<Vec<Condition>>,
    /// Holds when the condition does not.
    pub(crate) not: Option<Box<Condition>>,
    /// A file of the unit matches one glob; a glob ending in `/` matches a directory holding a file.
    pub(crate) files: Option<FilesAtom>,
    /// A file of the unit matches one glob and is in no role marked `non_source`.
    pub(crate) sources: Option<Vec<String>>,
    /// A line of a matching file matches the pattern.
    pub(crate) content: Option<ContentAtom>,
    /// A file parses and holds a key.
    pub(crate) key: Option<KeyAtom>,
    /// One of the names is a dependency of the unit, in the range.
    pub(crate) dep: Option<DepAtom>,
    /// That dependency source declares a dependency in the unit.
    pub(crate) declares: Option<String>,
    /// The unit publishes a library to that ecosystem.
    pub(crate) library: Option<String>,
    /// The repository shows evidence of publishing to that ecosystem.
    pub(crate) published: Option<String>,
    /// Each fact has one of its values in the unit.
    pub(crate) facts: Option<IndexMap<String, OneOrMany<String>>>,
    /// One of the packs is active in the unit.
    pub(crate) packs: Option<Vec<String>>,
    /// One of the roles matches a file of the unit.
    pub(crate) roles: Option<Vec<String>>,
    /// One of the rules is active in the unit and decided `project` or undecided (norm and setup sites only).
    pub(crate) rules: Option<Vec<String>>,
    /// The project configures one of the tools for the unit: in its directory or one above it (06.56; norm and
    /// setup sites only).
    pub(crate) configured: Option<Vec<String>>,
    /// The environment variable is set, not empty, and matches (run time).
    pub(crate) env: Option<EnvAtom>,
    /// The file exists on this machine and a line matches (run time).
    pub(crate) local_file: Option<LocalFileAtom>,
    /// The unit's environment of that ecosystem is found on this machine (run time).
    pub(crate) environment: Option<String>,
    /// The unit is one of these kinds: the root, its own project root, a member of another's workspace.
    pub(crate) unit: Option<OneOrMany<UnitIs>>,
}

impl Condition {
    /// This condition and every one inside it, depth first, each with whether it sits under a `not`.
    pub(crate) fn walk(&self) -> Vec<(&Condition, bool)> {
        fn go<'a>(c: &'a Condition, under_not: bool, out: &mut Vec<(&'a Condition, bool)>) {
            out.push((c, under_not));
            for child in c.all.iter().flatten().chain(c.any.iter().flatten()) {
                go(child, under_not, out);
            }
            if let Some(n) = &c.not {
                go(n, true, out);
            }
        }
        let mut out = Vec::new();
        go(self, false, &mut out);
        out
    }

    /// The kinds of the atoms it writes itself, not those of the conditions inside it.
    pub(crate) fn kinds(&self) -> impl Iterator<Item = AtomKind> {
        let written = [
            (self.files.is_some(), AtomKind::Files),
            (self.sources.is_some(), AtomKind::Sources),
            (self.content.is_some(), AtomKind::Content),
            (self.key.is_some(), AtomKind::Key),
            (self.dep.is_some(), AtomKind::Dep),
            (self.declares.is_some(), AtomKind::Declares),
            (self.library.is_some(), AtomKind::Library),
            (self.published.is_some(), AtomKind::Published),
            (self.facts.is_some(), AtomKind::Facts),
            (self.packs.is_some(), AtomKind::Packs),
            (self.roles.is_some(), AtomKind::Roles),
            (self.rules.is_some(), AtomKind::Rules),
            (self.configured.is_some(), AtomKind::Configured),
            (self.env.is_some(), AtomKind::Env),
            (self.local_file.is_some(), AtomKind::LocalFile),
            (self.environment.is_some(), AtomKind::Environment),
            (self.unit.is_some(), AtomKind::Unit),
        ];
        written.into_iter().filter(|(given, _)| *given).map(|(_, kind)| kind)
    }

    /// The packs it names; `positive`: only outside any `not` (the packs an item's pack composes, 02.21).
    pub(crate) fn packs_named(&self, positive: bool) -> Vec<&String> {
        self.walk()
            .into_iter()
            .filter(|(_, under_not)| !(positive && *under_not))
            .flat_map(|(c, _)| c.packs.iter().flatten())
            .collect()
    }
}

/// Globs, or globs with the places they are matched in.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum FilesAtom {
    Globs(Vec<String>),
    In(FilesIn),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FilesIn {
    pub(crate) globs: Vec<String>,
    /// Where the globs are matched: the unit, the repository root (`project`), or both.
    #[serde(rename = "in")]
    pub(crate) places: OneOrMany<Place>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ContentAtom {
    pub(crate) files: Vec<String>,
    /// The regex; or `data`.
    pub(crate) pattern: Option<String>,
    /// `<data>.<key>`: the data entry holding the regex.
    pub(crate) data: Option<String>,
    #[serde(rename = "in")]
    pub(crate) places: Option<Vec<Place>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct KeyAtom {
    /// The file; only a library entry's `key` may leave it out (it reads the entry's `file`).
    pub(crate) file: Option<String>,
    /// The dotted key; `""`: the file parses.
    pub(crate) at: String,
    /// How the file parses; absent: as its extension says.
    pub(crate) format: Option<crate::model::values::DataFormat>,
    pub(crate) is: Option<ValueKind>,
    pub(crate) equals: Option<Value>,
    pub(crate) nonempty: Option<True>,
    pub(crate) matches: Option<String>,
    #[serde(rename = "in")]
    pub(crate) places: Option<Vec<Place>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct DepAtom {
    /// One of `ecosystem` and `source`.
    pub(crate) ecosystem: Option<String>,
    /// A named dependency source: what it declares.
    pub(crate) source: Option<String>,
    pub(crate) name: OneOrMany<String>,
    pub(crate) version: Option<String>,
    #[serde(rename = "in")]
    pub(crate) places: Option<Vec<Place>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct EnvAtom {
    pub(crate) var: String,
    pub(crate) matches: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct LocalFileAtom {
    pub(crate) file: String,
    pub(crate) pattern: Option<String>,
    #[serde(rename = "in")]
    pub(crate) places: Option<Vec<Place>>,
}
