//! The `when:` Condition (spec 03, Formats "Condition"), one wire type for every site.

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use super::{OneOrMany, True};
pub(crate) use crate::model::condition::ValueKind;
use crate::model::package::{Package, PackageOf};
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
    /// A file of the unit matches the list: globs and `@role`s, `!` taking out; a glob ending in `/` matches a
    /// directory holding a file.
    pub(crate) files: Option<OneOrMany<String>>,
    /// Beside `files`: a line of a matching file matches.
    pub(crate) content: Option<Lines>,
    /// Beside `files`: the file is on this machine, git-ignored or not (run time).
    pub(crate) git_ignored: Option<True>,
    /// A file parses and holds this key (dotted; `""`: the file parses).
    pub(crate) key: Option<String>,
    /// Beside `key`: the file, read as its name says.
    pub(crate) file: Option<String>,
    /// Beside `key`: the kind of its value.
    pub(crate) is: Option<ValueKind>,
    /// Beside `key`: its value.
    pub(crate) equals: Option<Value>,
    /// Beside `key`: its text, an item of its list or a key of its table matches.
    pub(crate) matches: Option<String>,
    /// One of the packages is a dependency of the unit, in its range: `npm:next >=15`. A dependency source's name
    /// stands for the ecosystem where only what that source declares counts, and `*` for any package.
    pub(crate) dep: Option<OneOrMany<Package>>,
    /// One of the packages is installed in the unit's environment on this machine, in its range, whatever is declared
    /// (run time).
    pub(crate) installed: Option<OneOrMany<PackageOf>>,
    /// Beside `files`, `key`, `dep`, `installed` or `facts`: where they are looked for, in order (absent: the unit).
    #[serde(rename = "in")]
    pub(crate) places: Option<OneOrMany<Place>>,
    /// Each fact has one of its values in the unit.
    pub(crate) facts: Option<IndexMap<String, OneOrMany<String>>>,
    /// One of the packs is active in the unit.
    pub(crate) packs: Option<OneOrMany<String>>,
    /// One of the rules is active in the unit and decided `project` or undecided (norm and setup sites only).
    pub(crate) rules: Option<OneOrMany<String>>,
    /// The project configures one of the tools for the unit: in its directory or one above it (06.56; norm and
    /// setup sites only).
    pub(crate) configured: Option<OneOrMany<String>>,
    /// Each environment variable is set, not empty, and matches (run time).
    pub(crate) env: Option<IndexMap<String, String>>,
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

    /// Whether it reads the machine itself, not the conditions inside it.
    pub(crate) fn reads_machine(&self) -> bool {
        self.env.is_some() || self.environment.is_some() || self.installed.is_some() || self.git_ignored.is_some()
    }

    /// The packs it names; `positive`: only outside any `not` (the packs an item's pack composes, 02.21).
    pub(crate) fn packs_named(&self, positive: bool) -> Vec<&String> {
        self.walk()
            .into_iter()
            .filter(|(_, under_not)| !(positive && *under_not))
            .flat_map(|(c, _)| c.packs.iter().flat_map(OneOrMany::as_slice))
            .collect()
    }
}

/// The lines a condition looks for: a regex, or the one a data entry holds.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum Lines {
    Regex(String),
    Data(DataRef),
}

/// A value kept in a data file, `<data>.<key>`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct DataRef {
    pub(crate) data: String,
}
