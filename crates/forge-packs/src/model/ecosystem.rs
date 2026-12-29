//! The merged `ecosystem.yaml`s of every loaded pack (spec 03): ecosystems, facts and their ranked signals,
//! dependency sources, managers with their locks and environments, workspaces and languages.

use forge_core::relpath::name_of;
use std::collections::BTreeMap;

use forge_core::glob::Glob;
use forge_core::template::Template;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::ids::{EcosystemId, FactName, LanguageId, PackId, SourceName, ToolId};
use crate::model::code::{CodeRef, kind};
use crate::model::condition::{Condition, EvalTime, Run};
use crate::model::environment::{Environment, LaunchHole, PackageManifest, Way};
use crate::model::package_read::PackageRead;
use crate::model::reading::{blocks, read_lines, unix};
use crate::model::steps::{Part, Step};
use crate::model::support::OperationOf;
use crate::model::values::{DataFormat, Globs, Pattern};
use forge_core::holes;
use forge_core::keypath::KeyPath;

/// An ecosystem (spec 03).
#[derive(Debug, Clone)]
pub struct Ecosystem {
    /// Its id.
    pub id: EcosystemId,
    /// The pack whose file declares it.
    pub pack: PackId,
    /// How it writes names and versions.
    pub notation: Notation,
    /// Its code saying what an environment holds; its own lookup takes only one holding the unit's project (03.67).
    pub modules: Option<CodeRef<kind::Modules>>,
    /// Import names per package where they differ from the package's name.
    pub import_names: BTreeMap<String, Vec<String>>,
    /// The fact naming its package manager.
    pub manager: Option<FactName>,
    /// The package a project initializer is.
    pub create: Option<Create>,
    /// The manifest an installed package carries, in the folder that has its name.
    pub package_manifest: Option<PackageManifest>,
    /// The files of an environment that say what is installed in it.
    pub listed: Option<Listing>,
    /// The project's installed environment.
    pub environment: Option<Environment>,
    /// The operation installing a rule test project's packages into its environment's `folder` (04.83).
    pub test_install: Option<OperationOf>,
    /// Its code readying an environment linked whole into a copy (08.44); without it, a copy's environment is rebuilt
    /// from links to its packages.
    pub prepare: Option<CodeRef<kind::Prepare>>,
    /// Its code turning the path a way found into the environment's root and values (03.69).
    pub probe: Option<CodeRef<kind::Probe>>,
    /// How a rule test's project declares its packages (`tests.deps`, 04.83).
    pub test_manifest: Option<TestManifest>,
}

/// The files of an environment that say what is installed in it.
#[derive(Debug, Clone)]
pub struct Listing {
    /// The files, from the environment's folder.
    pub files: Vec<Glob>,
    /// How they parse: the format of their names (03.59); as a text without a key to read.
    pub format: DataFormat,
    /// What reads the packages in them.
    pub read: Vec<PackageRead<CodeRef<kind::Form>>>,
}

impl Ecosystem {
    /// Whether what is installed is read as a whole, by its code or in the files that list it; else each package is looked
    /// for by its name.
    pub fn lists_installed(&self) -> bool {
        self.modules.is_some() || self.listed.is_some()
    }
}

/// How an ecosystem writes package names, versions and ranges.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Notation {
    /// The code normalising its package names; without it, they compare as written.
    pub names: Option<CodeRef<kind::Names>>,
    /// The code reading its versions and ranges; without it, they are npm's once `ranges` rewrote them.
    pub versions: Option<CodeRef<kind::Versions>>,
    /// The steps that make a declared range one of npm's.
    pub ranges: Vec<Step>,
}

/// How a rule test's project declares its packages (`tests.deps`, 04.83).
#[derive(Debug, Clone)]
pub struct TestManifest {
    /// The manifest, at the project's root.
    pub file: String,
    /// How it parses, by its name (03.59); a text where a line is added.
    pub format: DataFormat,
    /// Its text where the case writes none.
    pub start: String,
    /// What declares one package: a line at the file's end, or keys.
    pub add: TestDeclaration,
}

/// What declares a package in a rule test's manifest, with its `{name}` and its `{version}`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged, expecting = "a line, or keys with what each takes: a text, or a list of one item to add to it")]
pub enum TestDeclaration {
    /// A line, at the end of the text.
    Line(Template<PackageHole>),
    /// Keys to set.
    Keys(AddedKeys),
}

/// Keys, whose names may hold `{name}`, and what each takes.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(try_from = "BTreeMap<String, Added>")]
pub struct AddedKeys(#[schemars(with = "BTreeMap<String, Added>")] pub Vec<(Template<PackageHole>, Added)>);

/// What a key takes.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Added {
    /// The value it is set to.
    Value(Template<PackageHole>),
    /// An item added to its list.
    Item([Template<PackageHole>; 1]),
    /// Keys in it.
    Keys(AddedKeys),
}

impl TryFrom<BTreeMap<String, Added>> for AddedKeys {
    type Error = serde_json::Error;

    fn try_from(keys: BTreeMap<String, Added>) -> Result<AddedKeys, serde_json::Error> {
        let key = |(name, added)| Ok((serde_json::from_value(serde_json::Value::String(name))?, added));
        keys.into_iter().map(key).collect::<Result<_, _>>().map(AddedKeys)
    }
}

holes! {
    /// What declares a package in a rule test's manifest names.
    pub PackageHole {
        /// Its name.
        Name,
        /// Its version, exact.
        Version,
    }
    /// What the initializer package of a bare name names.
    pub NameHole {
        /// The name.
        Name,
    }
    /// What the initializer package of `@scope` names.
    pub ScopeHole {
        /// The scope, without its `@`.
        Scope,
    }
    /// What the initializer package of `@scope/name` names.
    pub ScopedHole {
        /// The scope, without its `@`.
        Scope,
        /// The name.
        Name,
    }
    /// What the reason of a manager's refusal names.
    pub OtherHole {
        /// The command that is not the manager.
        Other,
    }
    /// What the way to declare packages by hand names.
    pub DeclareHole {
        /// The packages as the command names them, each in backquotes.
        Packages,
        /// The packages, as words of a command.
        Names,
    }
}

/// The package that initializes a project (`npm create vite` runs `create-vite`), by the form of the name given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Create {
    /// For a bare name.
    #[serde(rename = "{name}")]
    pub(crate) name: Template<NameHole>,
    /// For `@scope`.
    #[serde(rename = "@{scope}")]
    pub(crate) scope: Template<ScopeHole>,
    /// For `@scope/name`.
    #[serde(rename = "@{scope}/{name}")]
    pub(crate) scoped: Template<ScopedHole>,
}

impl Create {
    /// The package `create x` runs.
    pub fn package(&self, x: &str) -> String {
        match x.strip_prefix('@').map(|scope| scope.split_once('/').ok_or(scope)) {
            None => self.name.fill(|NameHole::Name| x.into()),
            Some(Err(scope)) => self.scope.fill(|ScopeHole::Scope| scope.into()),
            Some(Ok((scope, name))) => self.scoped.fill(|hole| match hole {
                ScopedHole::Scope => scope.into(),
                ScopedHole::Name => name.into(),
            }),
        }
    }
}

/// How packages are put into a project, for one value of its ecosystem's manager fact (spec 03 `managers`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manager {
    /// The ecosystem.
    pub ecosystem: EcosystemId,
    /// Why another way is refused (`{other}`, the command that is not the manager).
    pub says: Template<OtherHole>,
    /// The command that adds packages, as its command file says it.
    pub add: Option<String>,
    /// The option of `add` that takes a requirements file (`-r`).
    pub requirements: Option<String>,
    /// The command that installs the project, as its command file says it.
    pub sync: Option<String>,
    /// How it runs a package's command.
    pub exec: Option<String>,
    /// Where no command adds packages: how they are declared by hand.
    pub declare: Option<Template<DeclareHole>>,
}

/// A command of a manager a text can say (`{managers[<fact>].<key>}`, 04.64).
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumString)]
#[strum(serialize_all = "lowercase")]
pub enum ManagerCommand {
    /// `add`.
    Add,
    /// `sync`.
    Sync,
    /// `exec`.
    Exec,
}

impl Manager {
    /// Its command `which`, where it has one.
    pub fn command(&self, which: ManagerCommand) -> Option<&str> {
        match which {
            ManagerCommand::Add => self.add.as_deref(),
            ManagerCommand::Sync => self.sync.as_deref(),
            ManagerCommand::Exec => self.exec.as_deref(),
        }
    }
}

/// A fact (spec 03): a name with a value per unit, from ranked signals.
#[derive(Debug, Clone)]
pub struct Fact {
    /// Its name.
    pub name: FactName,
    /// Its value when no signal holds.
    pub otherwise: String,
    /// `Plan` for a repo fact, `Run` for a machine fact (a signal reads the machine, or names a machine fact).
    pub time: EvalTime,
    /// Its signals, by rank.
    pub signals: Vec<Signal>,
}

impl Fact {
    /// Every value it can take: its `otherwise` and each signal's (03.8).
    pub fn values(&self) -> Vec<&str> {
        let mut out = vec![self.otherwise.as_str()];
        for s in &self.signals {
            if !out.contains(&s.value.as_str()) {
                out.push(&s.value);
            }
        }
        out
    }
}

/// A ranked signal of a fact.
#[derive(Debug, Clone)]
pub struct Signal {
    /// The value it gives.
    pub value: String,
    /// Where it holds (run site: may read the machine; may name facts).
    pub when: Condition<Run>,
}

/// A dependency source (spec 03).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DepSource {
    /// Its name, which `dep` atoms use.
    pub name: Option<SourceName>,
    /// The ecosystem.
    pub ecosystem: EcosystemId,
    /// How it writes names and versions: its ecosystem's.
    pub notation: Notation,
    /// The manifest files: a literal path is read where it is, a glob matched against the unit's files.
    pub files: Vec<Glob>,
    /// How they parse: the format of their names (03.59); as a text without a key to read.
    pub format: DataFormat,
    /// What it reads.
    pub read: Vec<PackageRead<CodeRef<kind::Form>>>,
}

/// A lock file (spec 03).
#[derive(Debug, Clone)]
pub struct Lock {
    /// The ecosystem of the packages it holds.
    pub ecosystem: EcosystemId,
    /// The package manager that writes it: a value of its ecosystem's manager fact.
    pub manager: String,
    /// Its names at the project root, the first the one a missing lock is said by.
    pub files: Vec<Glob>,
    /// The command that creates and updates it, on the one its manager writes where there is none.
    pub made_by: Option<String>,
    /// The names of the manifest it is made from.
    pub manifest: Vec<Glob>,
    /// How it parses: the format of its name (03.59); as a text without a key to read.
    pub format: DataFormat,
    /// What reads its versions; nothing: none is read from it.
    pub read: Vec<PackageRead<CodeRef<kind::Form>>>,
}

/// How one package manager's environment is found and its tools run (spec 03 `managers.<m>.environment`, 03.66).
#[derive(Debug, Clone)]
pub struct EnvEntry {
    /// The ecosystem.
    pub ecosystem: EcosystemId,
    /// The value of the ecosystem's manager fact it is for.
    pub manager: String,
    /// Where it applies: judged in the unit and the units above it.
    pub when: Condition<Run>,
    /// Its ways, in order; none: the ecosystem's own lookup.
    pub find: Vec<Way>,
    /// How the unit's project tools run, instead of from the environment's `bin` (06.18).
    pub launch: Option<Vec<Template<LaunchHole>>>,
    /// The tool `launch` runs the project's tools on (06.21).
    pub runs_on: Option<ToolId>,
}

/// One workspace declaration (spec 03 `workspaces.members`): the files of a project root, and what lists its members.
#[derive(Debug, Clone)]
pub struct Members {
    /// The files, relative to the project root.
    pub files: Vec<Glob>,
    /// How they parse: the format of their names (03.59); as a text where lines are read.
    pub format: DataFormat,
    /// Where the members are.
    pub list: MemberList,
    /// Whether its globs remove packages instead of adding them.
    pub exclude: bool,
    /// The members when the file is there and names none.
    pub default: Option<Vec<String>>,
    /// The manifests of the packages it lists: the `units` beside it, else those of the nearest pack above.
    pub of: Vec<String>,
}

/// Where a file lists the members of a project root.
#[derive(Debug, Clone)]
pub enum MemberList {
    /// At a key.
    Key(KeyPath),
    /// On the lines of a text, or of its parts: the group `path` is a member's directory, or a glob.
    Lines {
        /// The parts read; all of it without.
        within: Option<Part>,
        /// The forms of a member.
        lines: Vec<Pattern>,
    },
}

impl MemberList {
    /// The members `doc` names, as it writes them; `None`: it has no list.
    pub fn of(&self, doc: &serde_json::Value) -> Option<Vec<String>> {
        match self {
            MemberList::Key(key) => match key.value(doc)? {
                serde_json::Value::Array(members) => {
                    Some(members.iter().filter_map(|m| m.as_str().map(str::to_owned)).collect())
                }
                _ => None,
            },
            MemberList::Lines { within, lines } => {
                let text = &*unix(doc.as_str()?);
                let parts = blocks(text, within.as_ref()).into_iter();
                let read = parts.flat_map(|part| read_lines(lines, text, part, |_| None)).flat_map(|(_, found)| found);
                let members: Vec<String> = read.filter_map(|mut fields| fields.remove("path")).collect();
                (!members.is_empty()).then_some(members)
            }
        }
    }
}

/// A language (spec 03).
#[derive(Debug, Clone)]
pub struct Language {
    /// The files of the language.
    pub files: Globs,
    /// The name the language server protocol gives a file, by its extension; without one, the name of the language.
    pub ids: BTreeMap<String, String>,
    /// What starts a line that is only a comment (03.58).
    pub comments: Vec<String>,
    /// The grammar parsing it, known to this Forge.
    pub(crate) grammar: Option<String>,
    /// The extensions the grammar parses.
    pub(crate) parses: Vec<String>,
    /// Its ecosystem.
    pub ecosystem: Option<EcosystemId>,
    /// The tool serving its types.
    pub types: Option<ToolId>,
}

/// Every ecosystem declaration of every loaded pack, merged.
#[derive(Debug, Clone, Default)]
pub struct EcosystemIndex {
    /// Ecosystems, by id.
    pub ecosystems: BTreeMap<EcosystemId, Ecosystem>,
    /// Facts, by name.
    pub facts: BTreeMap<FactName, Fact>,
    /// Dependency sources, by rank.
    pub dependencies: Vec<DepSource>,
    /// Every manager's locks: first those of the manager detected first (03.55), a manager's as its file orders them.
    pub locks: Vec<Lock>,
    /// How packages are put into a project, by the value of its ecosystem's manager fact.
    pub managers: BTreeMap<String, Manager>,
    /// Every manager's environment.
    pub environments: Vec<EnvEntry>,
    /// Manifest names marking a workspace package.
    pub workspace_packages: Vec<String>,
    /// Directory names never units.
    pub workspace_skip: Vec<String>,
    /// Workspace declarations.
    pub workspace_members: Vec<Members>,
    /// Languages, by name.
    pub languages: BTreeMap<LanguageId, Language>,
}

impl Language {
    /// The extension of a file of the language that nothing names: the first its grammar parses.
    pub fn usual_extension(&self) -> Option<&str> {
        self.parses.first().map(String::as_str)
    }
}

impl EcosystemIndex {
    /// The languages of the file at `path` (03.39: every language whose `files` globs take its name), the most
    /// specific first: the one whose `parses` lists its extension (03.40), then the narrower `files` lists (`.tsx`
    /// is `tsx` before `typescript`), then by name. A caller needing one language takes the first that serves it.
    fn languages_of(&self, path: &str) -> Vec<&Language> {
        most_specific(self.languages.values(), |l| (&l.files, &l.parses), path)
    }

    /// What starts a line of the file at `path` that is only a comment, as the first of its languages that says it has
    /// it (03.58); none when none does.
    pub fn comment_prefixes(&self, path: &str) -> &[String] {
        let mut said = self.languages_of(path).into_iter().map(|l| l.comments.as_slice());
        said.find(|c| !c.is_empty()).unwrap_or_default()
    }
}

/// Those of `languages`, in name order, whose `files` take the name of `path`, the most specific first
/// ([`EcosystemIndex::languages_of`]); `of` gives a language's `files` and `parses`.
pub(crate) fn most_specific<'l, L>(
    languages: impl Iterator<Item = &'l L>,
    of: impl Fn(&'l L) -> (&'l Globs, &'l [String]),
    path: &str,
) -> Vec<&'l L> {
    let name = name_of(path);
    let ext = name.rsplit_once('.').map(|(_, e)| e);
    let mut found: Vec<&L> = languages.filter(|l| of(l).0.is_match(name)).collect();
    found.sort_by_key(|l| {
        let (files, parses) = of(l);
        (!ext.is_some_and(|e| parses.iter().any(|p| p == e)), files.entries().len())
    });
    found
}
