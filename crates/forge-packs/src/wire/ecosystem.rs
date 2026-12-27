//! `ecosystem.yaml` (spec 03 Formats).

use forge_core::glob::Glob;
use forge_core::template::Template;
use indexmap::IndexMap;

use crate::ids::ToolId;
use crate::model::ecosystem::{Create, DeclareHole, OtherHole, TestDeclaration};
use crate::model::environment::{Environment, LaunchHole, Way};
use crate::model::reading::PackageRead;
use crate::model::role_config::Step;
use crate::model::values::True;
use schemars::JsonSchema;
use serde::Deserialize;

use super::OneOrMany;
use super::condition::{Condition, Place};

/// What a pack knows of a package world and of a project: ecosystems, package managers, facts and their signals,
/// dependency sources, workspaces and languages. Every pack's is read, whether the pack is active or not.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct EcosystemFile {
    /// Package worlds, by id (`pypi`, `npm`).
    pub(crate) ecosystems: Option<IndexMap<String, Ecosystem>>,
    /// Package managers, by the value of their ecosystem's manager fact.
    pub(crate) managers: Option<IndexMap<String, Manager>>,
    /// Facts, each with its value when no signal holds.
    pub(crate) facts: Option<IndexMap<String, String>>,
    /// What gives a fact its value, by fact: the first that holds, by rank.
    pub(crate) signals: Option<IndexMap<String, Vec<Signal>>>,
    /// The manifests declaring packages.
    pub(crate) dependencies: Option<Vec<DepSource>>,
    /// How the units of a repository are found.
    pub(crate) workspaces: Option<Workspaces>,
    /// Languages, by name.
    pub(crate) languages: Option<IndexMap<String, Language>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Ecosystem {
    /// The ecosystem code of the pack's `code:` (03.53), one name for every kind it has: `names`, `versions`,
    /// `modules`, `probe`, `prepare`.
    pub(crate) code: Option<String>,
    /// What makes a range as this ecosystem writes it one of npm's, step by step; what is none then is unreadable, and
    /// satisfies every range.
    #[schemars(length(min = 1))]
    pub(crate) ranges: Option<Vec<Step>>,
    /// The fact naming a unit's package manager.
    pub(crate) manager: Option<String>,
    /// The project's installed environment.
    pub(crate) environment: Option<Environment>,
    /// How a rule test's project declares its packages (04.83).
    pub(crate) test_manifest: Option<TestManifest>,
    /// The command installing the packages of a rule test's project into `environment.folder` (04.83); its first word is
    /// a tool, run as Forge pins it.
    #[schemars(length(min = 1))]
    pub(crate) test_install: Option<Vec<String>>,
    /// The package a project initializer is.
    pub(crate) create: Option<Create>,
    /// The modules a package is imported by, where they differ from its name.
    pub(crate) import_names: Option<IndexMap<String, Vec<String>>>,
}

/// How a rule test's project declares the packages of `tests.deps`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TestManifest {
    /// The manifest, at the project's root.
    pub(crate) file: String,
    /// Its text where the case writes none.
    pub(crate) start: String,
    /// What declares one package, `{name}` at `{version}`: a line at the file's end, or keys to set.
    pub(crate) add: TestDeclaration,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Manager {
    /// The ecosystem whose packages it installs.
    pub(crate) ecosystem: String,
    /// Why another way of installing is refused; `{other}` is the command that is not this manager.
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) says: Template<OtherHole>,
    /// The command that adds packages.
    pub(crate) add: Option<String>,
    /// The option of `add` that takes a requirements file.
    pub(crate) requirements: Option<String>,
    /// The command that installs the project.
    pub(crate) sync: Option<String>,
    /// How it runs a package's command, said to the agent (`npx`).
    pub(crate) exec: Option<String>,
    /// Where no command adds packages: how they are declared by hand (`{packages}`, `{names}`).
    pub(crate) declare: Option<Template<DeclareHole>>,
    /// The manifest its locks derive from, a file name.
    pub(crate) manifest: Option<String>,
    /// Its lock files, the one read first at the top.
    #[schemars(length(min = 1))]
    pub(crate) locks: Option<Vec<Lock>>,
    /// Where it puts a project's environment and how it runs the tools there; without one, the ecosystem's own lookup.
    pub(crate) environment: Option<ManagerEnvironment>,
}

/// What a `read` is in the schema: one, or a list that is not empty (03.77).
#[derive(JsonSchema)]
#[schemars(untagged)]
#[expect(dead_code, reason = "the schema's shape")]
enum Reads {
    #[schemars(description = "")]
    One(PackageRead<String>),
    #[schemars(description = "")]
    Many(#[schemars(length(min = 1))] Vec<PackageRead<String>>),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Lock {
    /// Its file name.
    pub(crate) file: String,
    /// The command that creates and updates it, said to the agent: on the one the manager writes where a project has none.
    pub(crate) made_by: Option<String>,
    /// What it holds, each package with its version; without it, none is read from it.
    #[schemars(with = "Option<Reads>")]
    pub(crate) read: Option<OneOrMany<PackageRead<String>>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ManagerEnvironment {
    /// Where the rest applies, judged in the unit and the units above it; the ecosystem's own lookup elsewhere.
    pub(crate) when: Option<Condition>,
    /// The ways to find it, in order; `default` is the ecosystem's own lookup, and so is no `find`.
    #[serde(default)]
    pub(crate) find: Vec<Way>,
    /// How a tool of the project runs where its environment has no executable of it (`{program}`).
    #[schemars(length(min = 1))]
    pub(crate) launch: Option<Vec<Template<LaunchHole>>>,
    /// The tool `launch` runs a tool of the project on: never one that `runs_on` others only.
    #[schemars(with = "Option<String>")]
    pub(crate) runs_on: Option<ToolId>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Signal {
    /// Its place among the fact's signals, the lowest first.
    pub(crate) rank: u32,
    /// The value it gives.
    pub(crate) value: Option<String>,
    /// The dependency source whose first package that is one of the fact's values it gives.
    pub(crate) source: Option<String>,
    /// Whose manifests `source` is read in; the unit's by default.
    #[serde(rename = "in")]
    pub(crate) places: Option<OneOrMany<Place>>,
    /// Where it holds.
    pub(crate) when: Option<Condition>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct DepSource {
    /// Its place among the ecosystem's sources: the lowest declaring a package gives its version.
    pub(crate) rank: u32,
    /// Its name, for conditions that read it alone (`dep: poetry:*`).
    pub(crate) name: Option<String>,
    /// The ecosystem of its packages.
    pub(crate) ecosystem: String,
    /// The files, each parsed in the format of its name (03.59).
    #[schemars(with = "OneOrMany<String>")]
    pub(crate) files: OneOrMany<Glob>,
    /// The packages they declare.
    #[schemars(with = "Reads")]
    pub(crate) read: OneOrMany<PackageRead<String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Workspaces {
    /// The manifests that make a directory a package.
    pub(crate) packages: Option<Vec<String>>,
    /// Directories never searched for packages.
    pub(crate) skip: Option<Vec<String>>,
    /// Where a project root lists its packages.
    pub(crate) members: Option<Vec<Members>>,
}

/// One workspace declaration: a file of a project root, the key listing its packages (globs).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Members {
    /// The file, relative to the project root, parsed in the format of its name (03.59).
    pub(crate) file: String,
    /// The key path of the list.
    #[schemars(with = "String")]
    pub(crate) key: forge_core::keypath::KeyPath,
    /// Its globs remove packages instead of adding them.
    pub(crate) exclude: Option<True>,
    /// The globs when the file is there and the key is not.
    pub(crate) default: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Language {
    /// Its files, by name.
    #[schemars(length(min = 1))]
    pub(crate) files: Vec<String>,
    /// What starts a line that is only a comment.
    #[schemars(length(min = 1))]
    pub(crate) comments: Option<Vec<String>>,
    /// The grammar parsing it.
    pub(crate) grammar: Option<String>,
    /// The extensions the grammar parses; the first is the one a rule's example takes when its test names no file.
    pub(crate) parses: Option<Vec<String>>,
    /// The ecosystem its imports are of.
    pub(crate) ecosystem: Option<String>,
    /// The tool serving its types.
    pub(crate) types: Option<String>,
}
