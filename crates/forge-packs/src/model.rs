//! The packs and rules: the file formats (`pack.yaml`, `rules/*.yaml`, `forge.yaml`) and what
//! loading adds. These types are the reference: the JSON Schemas (`schemas/*.schema.json`) are
//! generated from them ([`crate::schema`]), with the fields loading adds left out, so a file
//! holding one is refused. What a schema cannot say (one field's value depending on another's)
//! is checked when loading (`validate`).

use std::collections::BTreeMap;

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// A relative path in an example: no leading `/`, no `..`, not a directory.
pub(crate) const EXAMPLE_PATH: &str = r"^(?!/)(?!(.*/)?\.\.(/|$)).*[^/]$";

/// The words packs and rules use (`src/core/vocabulary.ts`).
macro_rules! vocabulary {
    ($(#[$m:meta])* $name:ident { $($(#[$vm:meta])* $variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
        pub enum $name {
            $($(#[$vm])* #[serde(rename = $text)] $variant),+
        }
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];
            pub fn as_str(self) -> &'static str {
                match self { $($name::$variant => $text),+ }
            }
        }
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

vocabulary!(Level { User = "user", Project = "project" });
/// A rule's scope language (§6.1): a language the packs declare (`<pack>/languages/<name>.yaml`,
/// [`crate::language`]), or `any`. Loading checks the name.
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct Language(#[schemars(pattern(r"^[a-z][a-z0-9-]*$"))] pub String);

impl Language {
    pub fn new(name: impl Into<String>) -> Language {
        Language(name.into())
    }
    /// `any`: no language.
    pub fn any() -> Language {
        Language(crate::language::ANY.to_string())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl PartialEq<&str> for Language {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}

impl std::fmt::Display for Language {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
vocabulary!(Decision { Deny = "deny", Ask = "ask" });
vocabulary!(
    /// Where a permission target is decided: Claude Code's settings (an entry in
    /// `permissions.<decision>`, which holds even when Forge does not run, and gives the agent no
    /// reason), or Forge's PreToolUse hook (the agent reads the rule's reason).
    #[derive(Default)]
    PermissionVia { #[default] Settings = "settings", Hook = "hook" }
);
/// A package ecosystem (§5.3): an id an `ecosystem.yaml` declares (`ecosystems:`, `pypi`,
/// `npm`). Loading checks the id.
#[derive(
    Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct Ecosystem(#[schemars(pattern(r"^[a-z][a-z0-9-]*$"))] pub String);

impl Ecosystem {
    pub fn new(id: impl Into<String>) -> Ecosystem {
        Ecosystem(id.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl PartialEq<&str> for Ecosystem {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}

impl PartialEq<str> for Ecosystem {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl std::fmt::Display for Ecosystem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
vocabulary!(
    /// check.sh's stages, in the order it runs them (§10.1).
    Stage { Format = "format", Lint = "lint", Codegen = "codegen", Typecheck = "typecheck", Migration = "migration", Test = "test" }
);
vocabulary!(
    /// What a check target compares the tree with (§6.2): the run's base (`change`, the
    /// default), or where the branch left the default branch (`branch`).
    CheckBase { Change = "change", Branch = "branch" }
);
vocabulary!(
    /// How an ast-grep or grep match turns into a failure (§6.2).
    Mode { Forbid = "forbid", NoIncrease = "no-increase", NoDecrease = "no-decrease", Advise = "advise" }
);
vocabulary!(
    /// The guard's built-in checks, each reading the whole parsed command line.
    GuardCheck {
        /// A package launcher that would fetch what it runs from a registry.
        EphemeralExec = "ephemeral-exec",
        /// A command that adds a named package (read-only and lock-file installs pass).
        PackageAdd = "package-add",
        /// Packages put into the project's environment around the package manager the
        /// target's `fact` names (another manager, pip, conda, a hand-made environment), or
        /// an undeclared package where files declare them (§9.7: the commands' grammars).
        PackageManager = "package-manager",
        /// A `git checkout` / `git restore` that discards paths holding uncommitted changes
        /// from before the turn (the person's work), or run when the turn is not known.
        PreTurnChanges = "pre-turn-changes",
    }
);

impl GuardCheck {
    /// The decision a guard target with this check takes, from what the check finds: a package
    /// added or fetched to run may be the task's (the person, or a reviewer, decides: `ask`);
    /// another way into the project's packages than its package manager, Python or JavaScript,
    /// always has the right command to use instead (`deny`, whose reason names it, so the agent
    /// corrects itself without a prompt; a person who wants to switch managers runs it);
    /// discarding the person's own uncommitted work cannot be undone (`deny`: the rule's `ask`
    /// target takes what the check lets through).
    pub fn decision(self) -> Decision {
        match self {
            GuardCheck::EphemeralExec | GuardCheck::PackageAdd => Decision::Ask,
            GuardCheck::PackageManager | GuardCheck::PreTurnChanges => Decision::Deny,
        }
    }
}
vocabulary!(
    /// Where a rule comes from: a pack, or the project's `.forge/rules`.
    #[derive(Default)]
    Origin { #[default] Pack = "pack", Local = "local" }
);
vocabulary!(
    /// Where a pack comes from: built into Forge, or the project's `.forge/packs`.
    #[derive(Default)]
    PackSource { #[default] Builtin = "builtin", Local = "local" }
);

impl PackSource {
    fn is_builtin(&self) -> bool {
        *self == PackSource::Builtin
    }
}

/// A value or a non-empty list of them, kept in the shape it was written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum OneOrMany<T> {
    One(T),
    Many(#[schemars(length(min = 1))] Vec<T>),
}

impl<T> OneOrMany<T> {
    pub fn as_slice(&self) -> &[T] {
        match self {
            OneOrMany::One(t) => std::slice::from_ref(t),
            OneOrMany::Many(v) => v,
        }
    }
}

/// A dependency: by ecosystem and name, in a version range (npm semver, or PEP 440 for PyPI).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DepSpec {
    pub ecosystem: Ecosystem,
    /// The package's name in that ecosystem (`sqlalchemy`, `@prisma/client`).
    #[schemars(length(min = 1))]
    pub name: String,
    /// The version range, in the ecosystem's syntax (`">=2.0"`, `"^15"`); any version when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub version: Option<String>,
}

/// How a project-level pack is detected (§5.1): any one of these facts.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PackDetect {
    /// A file matches one of the globs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(inner(length(min = 1)))]
    pub files_any: Option<Vec<String>>,
    /// One of the dependencies is declared, in its version range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deps_any: Option<Vec<DepSpec>>,
    /// The project publishes a library to one of the ecosystems.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("uniqueItems" = true))]
    pub library_any: Option<Vec<Ecosystem>>,
    /// Active in every repository (only `true`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("const" = true))]
    pub always: Option<bool>,
    /// A source file matches one of the globs, outside vendored, generated and environment
    /// directories.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1), inner(length(min = 1)))]
    pub sources_any: Option<Vec<String>>,
    /// A line of a file matching the globs matches the pattern.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub content_any: Option<Vec<ContentMatch>>,
    /// A .yaml / .yml file's first document is a mapping with all these top-level keys.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1), extend("uniqueItems" = true), inner(length(min = 1)))]
    pub yaml_keys: Option<Vec<String>>,
    /// A named fact has one of the values (`python.pm: [poetry]`); any entry may hold.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("minProperties" = 1))]
    pub facts_any: Option<BTreeMap<String, OneOrMany<String>>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContentMatch {
    /// The globs naming the files whose lines are searched (`["**/requirements*.txt"]`).
    #[schemars(length(min = 1), inner(length(min = 1)))]
    pub files: Vec<String>,
    /// A regular expression, searched in each line.
    #[schemars(length(min = 1))]
    pub pattern: String,
}

/// A tool diagnostic a pack switches off where it is active.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ToolOff {
    /// A tool whose adapter says how its diagnostics are switched off (`switch_off`, §16.2).
    #[schemars(length(min = 1))]
    pub tool: String,
    /// The diagnostic, as the adapter's `switch_off.expects` says it is named.
    #[schemars(length(min = 1))]
    pub expects: String,
    /// Why the framework makes this diagnostic harmful, shown by `forge status`.
    #[schemars(length(min = 1))]
    pub reason: String,
}

/// A piece of the text the agent reads while the pack is active: a norm, true wherever its
/// `when` holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContextItem {
    /// Items with the same id are rendered once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(pattern(r"^[a-z][a-z0-9-]*$"))]
    pub id: Option<String>,
    /// What the agent reads: a norm of the project, true wherever `when` holds.
    #[schemars(length(min = 1))]
    pub text: String,
    /// Where the item holds; everywhere the pack is active when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<ContextWhen>,
}

/// When a context item holds. Every condition given must hold, in one place the pack applies
/// to (the root or a workspace package); `packs` is about the whole repository.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("minProperties" = 1))]
pub struct ContextWhen {
    /// Every dependency is declared, in its version range.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deps: Vec<DepSpec>,
    /// A file matches one of the globs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(length(min = 1)))]
    pub files: Vec<String>,
    /// Every named fact has the value (or one of the values): `python.pm: uv`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub facts: BTreeMap<String, OneOrMany<String>>,
    /// One of these packs is active.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(pattern(r"^[a-z][a-z0-9-]*(/[a-z][a-z0-9-]*)*$")))]
    pub packs: Vec<String>,
}

vocabulary!(
    /// How a selected capability reaches the agent (§20.5): its text in the prompt's context
    /// (`inject`), or one line naming the command that prints it (`on-demand`). The file
    /// decides, never the engine; later kinds are added here.
    Deliver { Inject = "inject", OnDemand = "on-demand" }
);

/// What a capability needs on this machine to be offered here (§20.2, gate 2).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CapabilityNeeds {
    /// Tools Forge pins (§17.2), each provisioned on this machine.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(extend("uniqueItems" = true), inner(length(min = 1)))]
    pub tools: Vec<String>,
}

/// Prompts the capability engine is expected to select it for, and not to: its tests, run
/// against the real engine only when opted in (§20.8).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CapabilityExamples {
    /// First prompts that must select the capability (`"Fix this issue in this nextjs project"`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(length(min = 1)))]
    pub selected: Vec<String>,
    /// First prompts that must not select it, near misses included.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(length(min = 1)))]
    pub not_selected: Vec<String>,
}

/// The selection threshold when a capability sets none (§20.3).
pub const DEFAULT_THRESHOLD: f64 = 0.7;

/// A capability (§20): something the agent is able to use or should use, given to it only when
/// the task at hand needs it. It enforces nothing and grants nothing. Its file as written plus
/// what loading adds (file, hash, origin, pack).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "capability", extend("$id" = "forge:capability"))]
pub struct Capability {
    /// `<pack id>/<file name>` (`typescript/nextjs/web-browser`).
    #[schemars(pattern(r"^[a-z][a-z0-9-]*(/[a-z][a-z0-9-]*)+$"))]
    pub id: String,
    /// One line, for the agent: what it is and what it is for.
    #[schemars(pattern(r"^[^\n\t]+$"))]
    pub description: String,
    /// Statements about the task, read by the capability engine, never by the agent: any one
    /// that holds selects the capability.
    #[schemars(length(min = 1), inner(length(min = 1)))]
    pub relevant: Vec<String>,
    /// The engine's value at or above which a statement holds; 0.7 when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0.0, max = 1.0))]
    pub threshold: Option<f64>,
    /// How the agent gets the text: `inject` (in the prompt's context) or `on-demand` (one line, loaded with `claude-forge use`).
    pub deliver: Deliver,
    /// What the agent gets.
    #[schemars(length(min = 1))]
    pub text: String,
    /// Exactly a context item's `when` (§5.4): repository facts only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<ContextWhen>,
    /// What it needs to be available (`tools`: Forge's pinned tools it uses).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs: Option<CapabilityNeeds>,
    /// Its tests: prompts the capability engine must select it for, and must not (§20.8).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub examples: Option<CapabilityExamples>,
    /// Capabilities for the same job, more specific: when one of them is selected at the same
    /// moment, or was given this session, this one is not given (§20.5).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(extend("uniqueItems" = true), inner(pattern(r"^[a-z][a-z0-9-]*(/[a-z][a-z0-9-]*)+$")))]
    pub yields_to: Vec<String>,
    // ---- added by the loader
    /// The capability file: below the built-in packs root, or relative to the repository.
    #[serde(default)]
    #[schemars(skip)]
    pub file: String,
    /// sha256 (hex) of the file's bytes.
    #[serde(default)]
    #[schemars(skip)]
    pub hash: String,
    #[serde(default)]
    #[schemars(skip)]
    pub origin: Origin,
    /// Pack id: the id without its last segment.
    #[serde(default)]
    #[schemars(skip)]
    pub pack: String,
}

impl Capability {
    /// The id's last segment: the name the agent uses.
    pub fn name(&self) -> &str {
        self.id.rsplit_once('/').map_or(&self.id, |(_, n)| n)
    }

    pub fn threshold(&self) -> f64 {
        self.threshold.unwrap_or(DEFAULT_THRESHOLD)
    }

    /// The pinned tools it needs.
    pub fn tools(&self) -> &[String] {
        self.needs.as_ref().map_or(&[], |n| &n.tools)
    }
}

/// A pack: `pack.yaml` plus what loading adds (its place in the tree, its rules).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "pack", extend("$id" = "forge:pack"))]
pub struct Pack {
    /// Path in the pack tree ("typescript/nextjs/react").
    #[schemars(pattern(r"^[a-z][a-z0-9-]*(/[a-z][a-z0-9-]*)*$"))]
    pub id: String,
    /// One line saying what the pack is for, shown by `forge status` and the docs.
    #[schemars(length(min = 1))]
    pub description: String,
    /// `project` (detected in a repository) or `user` (every repository of the person); equal to the parent's.
    pub level: Level,
    /// A user-level pack has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detect: Option<PackDetect>,
    /// Tool diagnostics the pack switches off where it is active, because the framework makes their fix harmful.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub tool_off: Option<Vec<ToolOff>>,
    /// Packs in other branches it needs, activated with it (`[typescript/react]`); the parent is implied.
    #[serde(default)]
    #[schemars(extend("uniqueItems" = true), inner(pattern(r"^[a-z][a-z0-9-]*(/[a-z][a-z0-9-]*)*$")))]
    pub requires: Vec<String>,
    /// What the agent reads while the pack is active.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub context: Vec<ContextItem>,
    /// The pack's extensions (§6.4): builtins whose code ships with Forge and belongs to this
    /// pack. Built-in packs only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extensions: Vec<Extension>,
    /// The forge.yaml sections it declares (§5.1), by name: each one's shape.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub settings: IndexMap<String, crate::settings::Setting>,
    /// The offers' code it ships (§3.5): actions an offer step names, and what knows the
    /// services the project's code depends on. Built-in packs only.
    #[serde(default, skip_serializing_if = "crate::offer::OfferCodeDecl::is_empty")]
    pub offer_code: crate::offer::OfferCodeDecl,
    // ---- added by the loader (never in pack.yaml: the schema leaves them out)
    /// The pack's directory: below the built-in packs root, or relative to the repository.
    #[serde(default)]
    #[schemars(skip)]
    pub dir: String,
    #[schemars(skip)]
    pub parent: Option<String>,
    #[serde(default)]
    #[schemars(skip)]
    pub children: Vec<String>,
    /// The init/ directory (same base as `dir`), when there is one.
    #[serde(rename = "initDir")]
    #[schemars(skip)]
    pub init_dir: Option<String>,
    #[serde(default)]
    #[schemars(skip)]
    pub rules: Vec<Rule>,
    /// Its `capabilities/*.yaml` (§20.1).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(skip)]
    pub capabilities: Vec<Capability>,
    /// Its `offers/*.yaml` (§3.5).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(skip)]
    pub offers: Vec<crate::offer::Offer>,
    /// Built-in packs leave it out of the dump.
    #[serde(default, skip_serializing_if = "PackSource::is_builtin")]
    #[schemars(skip)]
    pub source: PackSource,
}

/// An extension a pack declares (§6.4): a builtin (`forge_<name>`) whose code is the pack's, what
/// it reads, and the rules that call it. A rule calls it only when its pack is the extension's,
/// or a pack active wherever the rule's is (an ancestor, a pack it requires).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Extension {
    /// The builtin's name: a check command calls `forge_<name>`.
    #[schemars(pattern(r"^[a-z][a-z0-9_]*$"))]
    pub name: String,
    /// What it decides, one line.
    #[schemars(pattern(r"^[^\n\t]+$"))]
    pub description: String,
    /// The builtin data it reads (`builtins/<name>.yaml` of this pack).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(extend("uniqueItems" = true), inner(pattern(r"^[a-z][a-z0-9_-]*$")))]
    pub data: Vec<String>,
    /// The file roles it reads (§15.4).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(extend("uniqueItems" = true), inner(pattern(r"^[a-z][a-z0-9-]*$")))]
    pub roles: Vec<String>,
    /// The tools it runs, through their adapters (§16).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(extend("uniqueItems" = true), inner(length(min = 1)))]
    pub tools: Vec<String>,
    /// The rules whose checks call it.
    #[schemars(length(min = 1), extend("uniqueItems" = true), inner(pattern(r"^[a-z][a-z0-9-]*(/[a-z][a-z0-9-]*)+$")))]
    pub rules: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Scope {
    /// The language whose files the rule reads (`python`, `typescript`, `yaml`, or `any`).
    pub language: Language,
    /// Globs or roles narrowing the files (`["app/**"]`, `["!@python-tests"]`); the language's files when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1), inner(length(min = 1)))]
    pub files: Option<Vec<String>>,
    /// Where the rule applies at all, by path: globs a file's path must match for any of the
    /// rule's targets to judge it (`["/**"]`). A glob starting with `/` is anchored at the
    /// repository's root and matches only the repository's own files, never one the agent wrote
    /// outside it; another glob matches an outside file by its absolute path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1), inner(length(min = 1)))]
    pub paths: Option<Vec<String>>,
    /// Whether the rule also judges the agent's scratch files (what it writes in the session's
    /// temporary directories, §8.6): only a rule that catches code computing something other
    /// than it says, an error hidden, or a secret written out. Off by default.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub scratch: bool,
}

/// A rule: its file as written plus what loading adds (file, hash, origin, pack).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "rule", extend("$id" = "forge:rule"))]
pub struct Rule {
    /// `<pack id>/<file name>` (`python/sqlalchemy/no-legacy-query`).
    #[schemars(pattern(r"^[a-z][a-z0-9-]*(/[a-z][a-z0-9-]*)+$"))]
    pub id: String,
    /// What the agent reads when the rule fires: the norm and its reason, one line.
    #[schemars(pattern(r"^[^\n\t]+$"))]
    pub description: String,
    /// The files the rule is about: a language and, optionally, globs or roles.
    pub scope: Scope,
    /// How the rule is enforced: one or more targets (`tool`, `ast-grep`, `grep`, `guard`, `check`, …), §6.2.
    #[schemars(length(min = 1))]
    pub enforce: Vec<Target>,
    /// The rule's tests: inputs that must trigger it (`match`) and must not (`no_match`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub examples: Option<Examples>,
    /// The question a reviewer answers for an ask nobody is there for (a guard `ask`, or the
    /// test-edit check).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(pattern(r"^[^\n\t]+$"))]
    pub review: Option<String>,
    /// A gate: the rule is active only where these dependencies are declared and these facts hold.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<When>,
    /// The rule is kept for old configs but replaced by another, which `forge status` names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deprecated: Option<Deprecated>,
    /// A condition on the session's recent tool calls (§6.2): the rule's guard and `via: hook`
    /// permission targets decide only on a call that makes it hold.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history: Option<History>,
    /// What the edit hook does after an edit while the rule is active (§8.7): keep a derived
    /// file (a lock) in sync with what the edit changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_edit: Option<AfterEdit>,
    /// What `forge apply` and `forge status` say while the rule is active, on the system each
    /// note names (§7.2: what its sandbox targets cannot do there).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(min = 1))]
    pub notes: Vec<RuleNote>,
    // ---- added by the loader
    /// The rule file: below the built-in packs root, or relative to the repository.
    #[serde(default)]
    #[schemars(skip)]
    pub file: String,
    /// sha256 (hex) of the rule file's bytes.
    #[serde(default)]
    #[schemars(skip)]
    pub hash: String,
    #[serde(default)]
    #[schemars(skip)]
    pub origin: Origin,
    /// Pack id: the rule id without its last segment.
    #[serde(default)]
    #[schemars(skip)]
    pub pack: String,
}

impl Rule {
    /// A behaviour rule: the hook decides its targets from the session's calls (`history`, or a
    /// target given `once`), apart from the guard and the other permission targets (§8.6).
    pub fn is_behaviour(&self) -> bool {
        self.history.is_some()
            || self.enforce.iter().any(|t| match t {
                Target::Guard(g) => g.once.is_some(),
                Target::Permission(p) => p.once.is_some(),
                _ => false,
            })
    }
}

/// Whether every named fact (§5.4) has one of its values (`value`: a fact's value, None when
/// unknown): the one test of a `facts:` map, whatever holds it.
pub fn facts_hold<'a, 'v>(
    want: impl IntoIterator<Item = (&'a String, &'a OneOrMany<String>)>,
    value: impl Fn(&str) -> Option<&'v str>,
) -> bool {
    want.into_iter()
        .all(|(name, w)| value(name).is_some_and(|v| w.as_slice().iter().any(|x| x == v)))
}

/// Where the rule applies (§6.1): every dependency declared in its range (judged when the
/// repository is planned), and every fact at one of its values (judged when the rule runs, on
/// this machine).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("anyOf" = [{"required": ["deps"]}, {"required": ["facts"]}]))]
pub struct When {
    /// Every dependency is declared, in its range (`{ecosystem: npm, name: express, version: ">=5"}`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(min = 1))]
    pub deps: Vec<DepSpec>,
    /// Every named fact (§5.4) has the value, or one of the values: `sql.dialect: postgresql`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[schemars(extend("minProperties" = 1))]
    pub facts: BTreeMap<String, OneOrMany<String>>,
    /// With `facts`: a check target the facts leave out when it was due is reported with the
    /// note `skipped: <note>`; without it the rule is left out silently.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(pattern(r"^[^\n\t]+$"))]
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Deprecated {
    /// The id of the rule that replaces it.
    #[schemars(pattern(r"^[a-z][a-z0-9-]*(/[a-z][a-z0-9-]*)+$"))]
    pub replaced_by: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Examples {
    /// Inputs that must trigger the rule.
    #[serde(default, rename = "match", skip_serializing_if = "Option::is_none")]
    pub match_: Option<Vec<Example>>,
    /// Inputs that must not trigger it, near misses included.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_match: Option<Vec<Example>>,
    /// The dependencies the examples' project declares (each with a version).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub deps: Option<Vec<DepSpec>>,
}

impl Examples {
    /// Every example with its list and its place in it (from 1): `match` first.
    pub fn listed(&self) -> Vec<(forge_core::examples::ExampleKind, usize, &Example)> {
        use forge_core::examples::ExampleKind;
        [
            (ExampleKind::Match, &self.match_),
            (ExampleKind::NoMatch, &self.no_match),
        ]
        .into_iter()
        .flat_map(|(kind, list)| {
            list.iter()
                .flatten()
                .enumerate()
                .map(move |(i, e)| (kind, i + 1, e))
        })
        .collect()
    }
}

/// Files of an example, by path.
pub type Files = IndexMap<String, String>;

/// A rule example: code in the rule's scope, a fixture (files on top of `head`), or a
/// guard command run among `files`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Example {
    Code(String),
    Command(CommandExample),
    Fixture(FixtureExample),
}

/// Files committed at HEAD, then the files of the change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FixtureExample {
    /// The change: files by path and their text, written on top of `head`.
    #[schemars(extend("minProperties" = 1, "propertyNames" = {"pattern": EXAMPLE_PATH}))]
    pub files: Files,
    /// Files committed first, the base the change is compared with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("minProperties" = 1, "propertyNames" = {"pattern": EXAMPLE_PATH}))]
    pub head: Option<Files>,
}

/// A guard example: a command run in a directory holding `files`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommandExample {
    /// The Bash command the guard judges (`git push --force`).
    #[schemars(length(min = 1))]
    pub command: String,
    /// Files present in the directory it runs from, by path (a lock file that sets a fact).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("minProperties" = 1, "propertyNames" = {"pattern": EXAMPLE_PATH}))]
    pub files: Option<Files>,
}

/// An `enforce` entry (§6.2), by kind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "target", rename_all = "kebab-case")]
#[schemars(transform = describe_target_kind)]
pub enum Target {
    Tool(ToolTarget),
    AstGrep(AstGrepTarget),
    Permission(PermissionTarget),
    Guard(GuardTarget),
    Sandbox(SandboxTarget),
    Check(CheckTarget),
    Grep(GrepTarget),
    Keys(crate::keys::KeysTarget),
    Pair(crate::files::PairTarget),
    Immutable(crate::files::ImmutableTarget),
    Forbidden(crate::files::ForbiddenTarget),
    Related(crate::files::RelatedTarget),
}

/// The schema's `target` key of each kind says what it is.
fn describe_target_kind(schema: &mut schemars::Schema) {
    let Some(kinds) = schema.get_mut("oneOf").and_then(Value::as_array_mut) else {
        return;
    };
    for kind in kinds {
        if let Some(tag) = kind
            .pointer_mut("/properties/target")
            .and_then(Value::as_object_mut)
        {
            tag.insert(
                "description".into(),
                Value::String(
                    "The target's kind, which decides its other fields and what enforces it."
                        .into(),
                ),
            );
        }
    }
}

impl Target {
    pub fn kind(&self) -> &'static str {
        match self {
            Target::Tool(_) => "tool",
            Target::AstGrep(_) => "ast-grep",
            Target::Permission(_) => "permission",
            Target::Guard(_) => "guard",
            Target::Sandbox(_) => "sandbox",
            Target::Check(_) => "check",
            Target::Grep(_) => "grep",
            Target::Keys(_) => "keys",
            Target::Pair(_) => "pair",
            Target::Immutable(_) => "immutable",
            Target::Forbidden(_) => "forbidden",
            Target::Related(_) => "related",
        }
    }

    /// Whether the checker runs it as a check it makes (§10.5): a `keys` or a file target.
    pub fn synthesized(&self) -> bool {
        matches!(self, Target::Keys(_)) || crate::files::is_file_target(self)
    }
}

/// The checks a rule's `keys` and file targets run as, each at the index of the first target
/// it stands for (§6.2, §10.5).
pub fn synthesized_checks(rule: &Rule) -> Vec<(usize, CheckTarget)> {
    crate::keys::check_of(rule)
        .into_iter()
        .chain(crate::files::check_of(rule))
        .collect()
}

/// The check a synthesized target at `i` stands for: its rule's, when `i` is its first target.
pub fn synthesized_at(checks: &[(usize, CheckTarget)], i: usize) -> Option<&CheckTarget> {
    checks.iter().find(|(k, _)| *k == i).map(|(_, c)| c)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ToolTarget {
    /// The adapter of the tool audited (§11): one with an `audit` (§16).
    #[schemars(length(min = 1))]
    pub tool: String,
    /// The diagnostic the tool must report, as its current release names it (a ruff code `S307`, a Biome rule `lint/style/useImportType`, a tsc option).
    #[schemars(length(min = 1))]
    pub expects: String,
    /// The config to add when the audit finds the diagnostic off (a ruff `[tool.ruff.lint]` table, an ESLint `"rules": {…}` entry).
    #[schemars(length(min = 1))]
    pub snippet: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AstGrepTarget {
    /// `forbid`, `no-increase`, `no-decrease` or `advise`: what a match means (§6.2 Modes).
    pub mode: Mode,
    /// ast-grep's own rule object, passed through.
    #[schemars(extend("minProperties" = 1))]
    pub rule: Map<String, Value>,
    /// ast-grep's `constraints` on metavariables, passed through as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub constraints: Option<Map<String, Value>>,
    /// ast-grep's `utils` (named rules the `rule` can reference), passed through as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub utils: Option<Map<String, Value>>,
    /// Code questions on metavariables, answered by the types engine (§15.1); `forbid` and
    /// `advise` only.
    #[serde(rename = "where", default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("minProperties" = 1, "propertyNames" = {"pattern": "^[A-Z][A-Z0-9_]*$"}))]
    pub where_: Option<IndexMap<String, WhereCondition>>,
    /// Packages the `where` answers need installed; requires `where`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub needs: Option<Vec<Need>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Need {
    pub ecosystem: Ecosystem,
    /// The package the types engine needs installed to answer (`django-stubs`).
    #[schemars(length(min = 1))]
    pub name: String,
}

/// A where condition (§15.1, §15.6, §15.7): written as `{type: …}`, `{declared: …}`,
/// `{deprecated: true}` or `{not: …}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum WhereCondition {
    Type(OneOrMany<TypeSpec>),
    Declared(OneOrMany<TypeSpec>),
    Deprecated(
        #[schemars(
            extend("const" = true),
            description = "`true`: the name is a use of a declaration marked `@deprecated` (TypeScript only)."
        )]
        bool,
    ),
    Not(Box<WhereCondition>),
}

/// A type, by its package or module (at least one), and its name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("anyOf" = [{"required": ["package"]}, {"required": ["module"]}]))]
pub struct TypeSpec {
    /// The installed package that declares the type (`sqlalchemy`, `@prisma/client`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<OneOrMany<String>>,
    /// The declaring module, matched by whole segments (`sqlalchemy.orm`, `zod/v4`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<OneOrMany<String>>,
    /// The type's declared name, or a list of them (`Session`); any type of the package when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<OneOrMany<String>>,
    /// "match" or "no-match".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("enum" = ["match", "no-match"]))]
    pub unknown: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PermissionTarget {
    /// `deny` or `ask`.
    pub decision: Decision,
    /// A Claude Code permission rule: `Tool` or `Tool(specifier)`.
    #[schemars(pattern(r"^[A-Za-z]+(\(.+\))?$"))]
    pub rule: String,
    /// `settings` (the default): an entry in Claude Code's settings. `hook`: Forge's PreToolUse
    /// hook decides it, for a file tool only, and the agent reads why.
    #[serde(default, skip_serializing_if = "is_settings")]
    pub via: PermissionVia,
    /// The reason for this target, in place of the rule's description (`via: hook` only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(pattern(r"^[^\n\t]+$"))]
    pub reason: Option<String>,
    /// A deny given once (`via: hook` only, §6.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub once: Option<Once>,
}

fn is_settings(v: &PermissionVia) -> bool {
    *v == PermissionVia::Settings
}

/// A guard target: the Bash commands it decides on, by their structure (`command`), by a
/// built-in check (`check`), or both (the check then decides on what `command` matched).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GuardTarget {
    /// `deny` or `ask`.
    pub decision: Decision,
    /// One simple command shape, or a list of them (any matches).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<OneOrMany<CommandMatch>>,
    /// A built-in check that decides (`ephemeral-exec`, `package-add`, `package-manager`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<GuardCheck>,
    /// The fact naming the project's package manager (`python.pm`), for `package-manager`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fact: Option<String>,
    /// The reason for this target, in place of the rule's description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(pattern(r"^[^\n\t]+$"))]
    pub reason: Option<String>,
    /// A deny given once (§6.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub once: Option<Once>,
}

/// A deny given once: the first call it decides is refused; the same call made again goes
/// through, and so does every call the target would decide for `quiet` seconds (`true`: for
/// the rest of the session). Per session and per agent.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Once {
    /// `true`: once per session.
    Session(#[schemars(extend("const" = true))] bool),
    Quiet(OnceQuiet),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OnceQuiet {
    /// Seconds the target stays quiet after a refusal.
    #[schemars(range(min = 1))]
    pub quiet: u64,
}

impl Once {
    /// Seconds the target stays quiet after a refusal; None: the rest of the session.
    pub fn quiet(self) -> Option<u64> {
        match self {
            Once::Session(_) => None,
            Once::Quiet(q) => Some(q.quiet),
        }
    }
}

/// After an edit (or a Bash command) that changed one of `changed` (repository paths, globs),
/// where every `exists` file is there: `check` runs at the root; when it fails, `run` does, and
/// its success adds `says` to the hook's output. Skipped when the edit gave the manifest
/// `unless_added` a dependency name its copy at the start of the turn lacks (the new-dependency
/// checks come first, at Stop). Commands are argv, run without a shell.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AfterEdit {
    /// Paths or globs: an edit that changed one of them triggers it (`[package.json]`).
    #[schemars(length(min = 1), inner(length(min = 1)))]
    pub changed: Vec<String>,
    /// Files that must all exist at the root (`[pnpm-lock.yaml]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(length(min = 1)))]
    pub exists: Vec<String>,
    /// A manifest: skipped when the edit added a dependency to it (the new-dependency checks come first).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub unless_added: Option<String>,
    /// The command (argv) that says whether the derived file is in sync; `run` runs when it fails.
    #[schemars(length(min = 1), inner(length(min = 1)))]
    pub check: Vec<String>,
    /// The command (argv) that brings it back in sync (`[pnpm, install, --lockfile-only]`).
    #[schemars(length(min = 1), inner(length(min = 1)))]
    pub run: Vec<String>,
    /// What the agent reads when `run` succeeded.
    #[schemars(pattern(r"^[^\n\t]+$"))]
    pub says: String,
}

/// A condition on the session's recent tool calls (§6.2, §8.6): counts of the calls of each
/// kind since the counts last started again. It holds on the call that brings a count to its
/// `limit`, or all of them together to `total`; the counts then start again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct History {
    /// The kinds of calls counted. A call counts once, for the first kind it matches.
    #[schemars(length(min = 1))]
    pub count: Vec<CallKind>,
    /// All the counts together reach this: the condition holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1))]
    pub total: Option<u32>,
    /// Calls that start the counts again.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reset: Vec<CallMatch>,
    /// Seconds: a counted call longer than this after the previous one starts the counts again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1))]
    pub gap: Option<u64>,
}

/// A kind of call, by name, with the calls it is and its limit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CallKind {
    /// The kind's name, for the counts (`search`, `read`).
    #[schemars(pattern(r"^[a-z][a-z0-9-]*$"))]
    pub kind: String,
    /// This many calls of the kind: the condition holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1))]
    pub limit: Option<u32>,
    /// Any one matches.
    #[schemars(length(min = 1))]
    pub calls: Vec<CallMatch>,
}

/// A tool call: by the tool's name, or for Bash by a simple command of the command line (a
/// guard `command` match). With `files`, the call must also name a file they match (a file
/// tool's path, or an argument of the matched command).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CallMatch {
    /// The tool's name; `*` matches any run of characters (`mcp__serena__*`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub tool: Option<String>,
    /// A Bash command line with a simple command of this shape.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<CommandMatch>,
    /// Globs or file roles (`@<role>`), as `scope.files`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1), inner(length(min = 1)))]
    pub files: Option<Vec<String>>,
}

/// A simple command, described by its structure. Every field given must hold; lists hold
/// when any of their entries does, except `flags_all`.
///
/// Names and values are matched whole; `*` in them matches any run of characters
/// (`delete-*`, `python*`). A `sub` or `args_any` entry written `/regex/` is a regex
/// searched in the positional instead. The command is matched at each of its command
/// positions: the command itself, what a wrapper runs (`sudo`, `env`, `nice -n 5`,
/// `timeout 5`…) and what a runner runs (`npx`, `bunx`, `bun x`, `npm exec`, `pnpm exec|dlx`,
/// `uv run`, `uvx`, `poetry run`, `python <script>`, `python -m <module>`…): `name: prisma`
/// matches `bunx prisma migrate reset`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CommandMatch {
    /// The command name (its basename: `./manage.py` is `manage.py`). Without a name, the
    /// command's own name position is used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<OneOrMany<String>>,
    /// The first positionals, in order; each entry is alternatives separated by `|`
    /// (`[stash, drop]`, `['up|refresh']`), or a `/regex/`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sub: Vec<String>,
    /// Some positional after `sub` is one of these.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args_any: Vec<String>,
    /// The last positional matches this regex (searched).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_arg: Option<String>,
    /// Some option is one of these: `--force` (and `--force=x`, not `--force-with-lease`),
    /// `-f` (and the cluster `-uf`), `--require-approval=never` (or as two words).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flags_any: Vec<String>,
    /// Every one of these options is given; an entry may be alternatives separated by `|`
    /// (`['-d|--delete', '-f|--force']`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flags_all: Vec<String>,
    /// None of these options is given.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flags_none: Vec<String>,
    /// Options that take the next word as their value, besides those known for the command
    /// (`git -C <dir>`, `kubectl -n <ns>`…).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub value_flags: Vec<String>,
    /// Some argument after the name matches this regex (searched).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arg_regex: Option<String>,
    /// `arg_regex` also searches the heredoc or here-string fed to the command (a program
    /// it reads: `psql <<EOF`, `python3 - <<EOF`). Otherwise that text is data.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stdin: bool,
    /// The escape hatch: a regex searched in the command's words from its name, joined by
    /// single spaces (a word holding whitespace is shown between single quotes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    /// Some option (a key: alternatives separated by `|`) has a value matching the regex
    /// (searched): `{'-v|--volume': '^/:'}`. Options with a value in two words need to be
    /// known to take one (`value_flags`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub option_values: BTreeMap<String, String>,
    /// The command assigns one of these variables (`SKIP=x git commit`, `export HUSKY=0`);
    /// `NAME=value` requires that value (`*` wildcards allowed). With a `name`, a statement of
    /// the line setting it counts too (`export HUSKY=0 && git commit`, `SKIP=x; git commit`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env_any: Vec<String>,
    /// The command position is reached through one of these wrappers (`sudo pip install`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wrapped_by: Vec<String>,
    /// The command's output is piped into one of these commands (`*`: any).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pipe_to: Vec<String>,
    /// With `pipe_to`: the command piped into runs what it reads as its program: a shell or
    /// interpreter given no script (no positional argument, `-`, or a shell's `-s`) and no
    /// inline program (`-c`, `-e`, `--eval`, `-p`, `--print`, `-m`). `curl x | python3 -m
    /// json.tool` and `curl x | node -e '…'` do not hold; `curl x | bash -s -- --yes` does.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pipe_runs_stdin: bool,
    /// The command writes, through a redirection, a file whose path matches this regex.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redirect_to: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SandboxTarget {
    /// A dotted key under Claude Code's `sandbox` settings (`network.allowUnixSockets`).
    #[schemars(pattern(r"^[A-Za-z][A-Za-z0-9]*(\.[A-Za-z][A-Za-z0-9]*)*$"))]
    pub path: String,
    /// The value set there; `{docker-socket}` and other `{name}`s are resolved on the machine.
    pub value: Value,
    /// Only where Claude Code's sandbox runs on this system: its sandbox differs by platform
    /// (macOS filters Unix sockets and local ports by path and port; Linux isolates the
    /// command's whole network).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os: Option<SandboxOs>,
}

/// A note a rule gives the person where Claude Code's sandbox runs on `os`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RuleNote {
    /// The system the note is for: `macos` or `linux`.
    pub os: SandboxOs,
    /// What the person reads there.
    #[schemars(pattern(r"^[^\n\t]+$"))]
    pub says: String,
}

/// A system Claude Code's sandbox runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SandboxOs {
    Macos,
    Linux,
}

impl SandboxOs {
    /// The system this Forge runs on, when Claude Code's sandbox has one of these.
    pub fn here() -> Option<SandboxOs> {
        if cfg!(target_os = "macos") {
            Some(SandboxOs::Macos)
        } else if cfg!(target_os = "linux") {
            Some(SandboxOs::Linux)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckTarget {
    /// When it runs: `format`, `lint`, `codegen`, `typecheck`, `migration` or `test`.
    pub stage: Stage,
    /// The shell command for the whole project (`forge_do ruff lint .`).
    #[schemars(length(min = 1))]
    pub run: String,
    /// The command for the changed files, at `{files}` (`forge_do ruff lint {files}`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub changed_run: Option<String>,
    /// Safe fixes applied to `{files}` after an edit, before the lint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1), pattern(r"\{files\}"))]
    pub fix_run: Option<String>,
    /// Requires `fix_run` and `changed_run`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("const" = true))]
    pub fix_lints: Option<bool>,
    /// `format` and `lint` stages only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1), pattern(r"\{file\}"))]
    pub format_stdin: Option<String>,
    /// Globs or roles: outside `--all`, the check runs only when a changed file matches one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1), inner(length(min = 1)))]
    pub when_changed: Option<Vec<String>>,
    /// `lint` stage only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1), inner(length(min = 1)))]
    pub config_files: Option<Vec<String>>,
    /// `true`: warnings fail the check and are attributed like errors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("const" = true))]
    pub fail_on_warnings: Option<bool>,
    /// Seconds (1 to 600) after which the check is stopped and fails saying so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = 600))]
    pub timeout: Option<u32>,
    /// `branch`: a rule about the branch as a whole (one version bump per branch, a migration
    /// the branch added and that is not merged yet): its builtins see the files changed since
    /// the merge base of HEAD with the default branch, and their copies there. Not with
    /// `fix_run`, `fix_lints` or `format_stdin`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<CheckBase>,
}

impl CheckTarget {
    /// Whether it compares with the branch's start (`base: branch`).
    pub fn branch_base(&self) -> bool {
        self.base == Some(CheckBase::Branch)
    }
}

impl CheckTarget {
    /// The shell commands, in the order the fields are declared.
    pub fn commands(&self) -> impl Iterator<Item = &str> {
        [
            Some(&self.run),
            self.changed_run.as_ref(),
            self.fix_run.as_ref(),
            self.format_stdin.as_ref(),
        ]
        .into_iter()
        .flatten()
        .map(String::as_str)
    }
}

/// A POSIX extended regular expression matched on the lines of config files; or, with `table`,
/// patterns rendered from the rows of a table of the pack (§6.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GrepTarget {
    /// `forbid`, `no-increase`, `no-decrease` or `advise`: what a match means (§6.2 Modes).
    pub mode: Mode,
    /// The pattern; none with `patterns`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[schemars(pattern(r"^[^\t\n]+$"))]
    pub pattern: String,
    /// `true`: the pattern matches without regard to case.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ignore_case: Option<bool>,
    /// `true`: it reads the documentation and prose files too (the role `prose`), which a grep
    /// target leaves out by default (they quote what the rules forbid): what it forbids is wrong
    /// wherever it is (a merge conflict marker).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub prose: bool,
    /// A tab-separated file beside the pack's `pack.yaml` (beside the rule for a rule in
    /// `.forge/rules/`): its header is the comment line holding a tab (`#id<TAB>provider…`), its
    /// rows the other lines that are not empty or comments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(pattern(r"^[A-Za-z0-9._-]+(/[A-Za-z0-9._-]+)*$"))]
    pub table: Option<String>,
    /// Patterns rendered from the table's rows, each with its own finding.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub patterns: Option<Vec<TablePattern>>,
    /// The patterns as the loader rendered them from `table` (every pattern with `patterns`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(skip)]
    pub rendered: Vec<RenderedPattern>,
    /// Logical records instead of lines: the record syntax of this name in the builtin data
    /// `records` (continuation lines joined, comment lines dropped, each record keyed, stages).
    /// The patterns read a record's body, after its head.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub records: Option<String>,
    /// With `records`: only the records whose key is one of these (any case).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(length(min = 1)))]
    pub key: Vec<String>,
    /// With `records`: only the records after one of its stage that this says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<RecordAfter>,
    /// With `records`, instead of a pattern: the record body's commands that the adapters'
    /// command grammars (§9.7) say install the project's dependencies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installs: Option<RecordInstalls>,
}

/// A record earlier in the stage: one of these keys, its body matching `pattern`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecordAfter {
    /// The earlier record's keys, any case (`[COPY]`).
    #[schemars(length(min = 1), inner(length(min = 1)))]
    pub key: Vec<String>,
    /// A POSIX ERE its body must match.
    #[schemars(pattern(r"^[^\t\n]+$"))]
    pub pattern: String,
}

/// Which installs are findings (§6.2 records).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum InstallsWhich {
    /// Every install of the project's dependencies (`sync`, `requirements`).
    Any,
    /// Those that do not take the lock as it is (`option`, `instead`, `packages`).
    Unlocked,
}

/// The installs a record's commands make, and the finding for each kind: `sync` (the declared
/// dependencies), `requirements` (a requirements file's), `option` (an install that takes the
/// lock as it is only with one of the grammar's `locked` options: `{options}`), `instead` (one
/// whose command has a subcommand that does: `{instead}`), `packages` (it adds packages).
/// `{command}` is the command as written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecordInstalls {
    /// `any` (every install of the project's dependencies) or `unlocked` (those that do not take the lock as it is).
    pub which: InstallsWhich,
    /// The finding for each kind of install (`sync`, `requirements`, `option`, `instead`, `packages`).
    #[schemars(length(min = 1))]
    pub says: IndexMap<String, String>,
}

/// One of a grep target's `patterns` (§6.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TablePattern {
    /// A POSIX ERE; `{<column>}` is the row's cell, as a literal.
    #[schemars(pattern(r"^[^\t\n]+$"))]
    pub pattern: String,
    /// The rows it is rendered for, by their cells (`value`, `!value`, or a list of values);
    /// without it, the pattern is rendered once and names no column.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<IndexMap<String, CellTest>>,
    /// A match whose group is the cell of one of these rows is not a finding (an allowlist).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unless: Option<TableUnless>,
    /// The finding; `{<column>}` is the row's cell, `{<n>}` the pattern's group `n`. By default
    /// the rule's description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(pattern(r"^[^\n\t]+$"))]
    pub says: Option<String>,
    /// With `records`: the finding is at the line where this group starts (by default, where
    /// the match does).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1))]
    pub at: Option<usize>,
}

/// A row test on one cell: equal to the value, not equal to it (`!value`), or one of a list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum CellTest {
    One(String),
    Any(Vec<String>),
}

impl CellTest {
    pub fn holds(&self, cell: &str) -> bool {
        match self {
            CellTest::One(v) => match v.strip_prefix('!') {
                Some(not) => cell != not,
                None => cell == v,
            },
            CellTest::Any(vs) => vs.iter().any(|v| v == cell),
        }
    }
}

/// `unless`: the pattern's group `group` is the `column` cell of one of the `rows`, or matches
/// the regular expression `matches`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TableUnless {
    /// The pattern's group compared (`3`).
    #[schemars(range(min = 1))]
    pub group: usize,
    /// The table's column whose cells allow the match (`id`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<String>,
    /// The rows whose cells count, by their cells (`{provider: anthropic}`); every row when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<IndexMap<String, CellTest>>,
    /// A regular expression the group may match instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub matches: Option<String>,
}

/// A grep pattern rendered from a table row (or a `patterns` entry without rows).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderedPattern {
    /// A POSIX ERE.
    pub pattern: String,
    /// The finding, its columns filled in (`{<n>}`, the groups, are left for the match).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
    /// `unless`: the group, and the cells that make a match no finding.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unless: Option<(usize, Vec<String>)>,
    /// `unless` with `matches`: the group, and the expression that makes a match no finding.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unless_matches: Option<(usize, String)>,
    /// `at`: the group whose line the finding is at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<usize>,
}

/// forge.yaml (`ProjectConfig`).
// Its keys are its own, and the sections packs declare (`settings`, §5.1): those are kept as
// written (`ProjectConfig::setting`); the schema it is checked against first holds them
// (`crate::settings`), so no other key gets here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(title = "project", extend("$id" = "forge:project"))]
pub struct ProjectConfig {
    /// The Forge version the file is written for, major and minor (`"0.5"`).
    #[schemars(pattern(r"^\d+\.\d+$"))]
    pub forge: String,
    /// Packs to activate or deactivate beyond what detection finds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub packs: Option<PackChanges>,
    /// Who each rule is enforced for, by pack or by id (a rule's, a capability's or an offer's):
    /// `project` (everyone), `local` (left to each person: their `.forge/local/forge.yaml`) or
    /// `{off: <reason>}`. The most specific entry decides; an active rule without one is
    /// enforced for the project, and undecided.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("propertyNames" = {"pattern": "^[a-z][a-z0-9-]*(/[a-z][a-z0-9-]*)*$"}))]
    pub enforce: Option<IndexMap<String, Enforcement>>,
    /// File roles changed for this project, by role name (`migrations: {set: ["db/migrations/**"]}`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("propertyNames" = {"pattern": "^[a-z][a-z0-9-]*$"}))]
    pub files: Option<IndexMap<String, RoleChange>>,
    /// Findings accepted on purpose, any rule's (§10.5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accept: Option<Vec<Accept>>,
    /// The packs' sections, by name.
    #[serde(flatten)]
    #[schemars(skip)]
    pub settings: IndexMap<String, serde_json::Value>,
    /// This person's decisions on this repository (`.forge/local/forge.yaml`), never committed.
    #[serde(skip)]
    #[schemars(skip)]
    pub local: Option<LocalConfig>,
}

/// A decision of `forge.yaml`'s `enforce` (§5.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Enforcement {
    /// `project` or `local`.
    Word(DecisionWord),
    /// `{off: <reason>}`.
    Off(OffDecision),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum DecisionWord {
    /// Enforced for everyone on the repository.
    Project,
    /// Left to each person: enforced for those whose `.forge/local/forge.yaml` takes it.
    Local,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OffDecision {
    /// Why the project does not enforce it.
    #[schemars(length(min = 1))]
    pub off: String,
}

/// `.forge/local/forge.yaml`: what this person enforces on this repository beyond the project.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalConfig {
    /// Packs or rules enforced for this person only: each `local`.
    #[serde(default)]
    pub enforce: IndexMap<String, DecisionWord>,
}

/// Who an item is enforced for here, from forge.yaml and this person's local file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decided {
    /// No entry: enforced for the project, until someone decides.
    Undecided,
    Project,
    /// Enforced for this person only: the project leaves it to each person or turns it off.
    JustMe,
    /// Not enforced here, and why.
    Off(String),
}

/// The entry of `map` that decides `id`: its own, else its nearest pack's.
fn deciding<'a, V>(map: &'a IndexMap<String, V>, id: &str) -> Option<&'a V> {
    let mut at = id;
    loop {
        if let Some(v) = map.get(at) {
            return Some(v);
        }
        at = at.rsplit_once('/')?.0;
    }
}

impl ProjectConfig {
    /// Who the rule, capability or offer `id` is enforced for (§5.1): the project's most
    /// specific entry, and for one it leaves to each person or turns off, this person's.
    pub fn decided(&self, id: &str) -> Decided {
        let mine = || {
            self.local
                .as_ref()
                .and_then(|l| deciding(&l.enforce, id))
                .is_some()
        };
        match self.enforce.as_ref().and_then(|e| deciding(e, id)) {
            None => Decided::Undecided,
            Some(Enforcement::Word(DecisionWord::Project)) => Decided::Project,
            Some(_) if mine() => Decided::JustMe,
            Some(Enforcement::Word(DecisionWord::Local)) => {
                Decided::Off("left to each person (enforce: local)".into())
            }
            Some(Enforcement::Off(o)) => Decided::Off(o.off.clone()),
        }
    }

    /// A pack's section (`python`), as written.
    pub fn setting(&self, section: &str) -> Option<&serde_json::Value> {
        self.settings.get(section)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PackChanges {
    /// Packs activated with their ancestors, detected or not (`[python/django]`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(inner(pattern(r"^[a-z][a-z0-9-]*(/[a-z][a-z0-9-]*)*$")))]
    pub add: Option<Vec<String>>,
    /// Packs deactivated with their whole subtree and every pack that requires them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(inner(pattern(r"^[a-z][a-z0-9-]*(/[a-z][a-z0-9-]*)*$")))]
    pub remove: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Disable {
    /// The id of a rule, capability or offer the project does not enforce (`python/ruff`).
    #[schemars(pattern(r"^[a-z][a-z0-9-]*(/[a-z][a-z0-9-]*)+$"))]
    pub id: String,
    /// Why the project turns it off.
    #[schemars(length(min = 1))]
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("minProperties" = 1))]
pub struct RoleChange {
    /// Globs added to the role's effective patterns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1), inner(length(min = 1)))]
    pub add: Option<Vec<String>>,
    /// Globs that replace the role's patterns entirely.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1), inner(length(min = 1)))]
    pub set: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
/// A finding the person accepts (forge.yaml `accept:`, §10.5): it holds for a finding of `rule`
/// in a file `file` matches (every file, for a count over several), whose text is `change`
/// (as the agent reads it, or its message without `path:line`). At least one of `file` and
/// `change`; one left out matches any.
pub struct Accept {
    /// The id of the rule whose finding is accepted.
    #[schemars(pattern(r"^[a-z][a-z0-9-]*(/[a-z][a-z0-9-]*)+$"))]
    pub rule: String,
    /// A glob (§6.1) on the finding's repository-relative path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1), pattern(r"^[^\n]+$"))]
    pub file: Option<String>,
    /// The finding's text as the agent reads it, with or without its `path:line`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(pattern(r"^[^\n]+$"))]
    pub change: Option<String>,
    /// Why the finding is accepted.
    #[schemars(length(min = 1))]
    pub reason: String,
}

impl Accept {
    /// Whether it holds for a finding of `rule` about `paths` (none: a finding with no path),
    /// whose text is `agent_text` and message `message`.
    pub fn holds(&self, rule: &str, paths: &[&str], agent_text: &str, message: &str) -> bool {
        if self.rule != rule {
            return false;
        }
        if let Some(g) = &self.file
            && (paths.is_empty() || !paths.iter().all(|p| crate::glob::glob_match(g, p)))
        {
            return false;
        }
        let path = (paths.len() == 1).then(|| paths[0]);
        self.change.as_deref().is_none_or(|c| {
            // its message alone too: its line moves as the file changes (§10.5)
            let loose = forge_core::builtin::Loose {
                message: true,
                contains: false,
            };
            forge_core::builtin::accepts(c, agent_text, message, path, loose)
        })
    }
}

/// A file role (§15.4): `packs/<pack>/roles/<name>.yaml` or `.forge/roles/<name>.yaml`. Rules
/// name a role's files as `@<name>`; role names are global. Its file as written plus what
/// loading adds (file, origin, pack).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "role", extend("$id" = "forge:role"))]
pub struct Role {
    /// The role's name: its file name.
    #[schemars(pattern(r"^[a-z][a-z0-9-]*$"))]
    pub name: String,
    /// What the role's files are, in a few words.
    #[schemars(pattern(r"^[^\n\t]+$"))]
    pub description: String,
    /// Forge's patterns: what the role is when no config part applies, or without a
    /// repository. Globs, `@<role>` and `!@<role>`; may be empty.
    #[schemars(inner(length(min = 1)))]
    pub default: Vec<String>,
    /// How the patterns are read from the tool's own declarative config, part by part.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub config: Vec<RolePart>,
    /// Roles this role's files also belong to: its effective patterns are added to theirs
    /// (after their own), so several packs can contribute to one role.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(pattern(r"^[a-z][a-z0-9-]*$")))]
    pub part_of: Vec<String>,
    // ---- added by the loader
    /// The role file: below the built-in packs root, or relative to the repository.
    #[serde(default)]
    #[schemars(skip)]
    pub file: String,
    /// `pack` for a pack's role, `local` for `.forge/roles/`.
    #[serde(default)]
    #[schemars(skip)]
    pub origin: Origin,
    /// The pack holding it ("" for `.forge/roles/`).
    #[serde(default)]
    #[schemars(skip)]
    pub pack: String,
    #[serde(default)]
    #[schemars(skip)]
    pub source: PackSource,
}

/// A part of a role's config. It reads its first source found (`from`), or every manifest
/// (`nearest`), or nothing (a static part, source `forge default`), and gives its `patterns`
/// with its values substituted when it applies.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RolePart {
    /// Sources in order; the first found is read and is the patterns' source.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub from: Vec<RoleSource>,
    /// Manifests that rule their directory down to the next manifest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nearest: Option<RoleNearest>,
    /// Named values read from the source: `{name}` in a pattern.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub values: IndexMap<String, RoleValue>,
    /// The part applies only when one of these values was read non-empty (before defaults).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(length(min = 1)))]
    pub when: Vec<String>,
    /// The part does not apply when one of these values' keys is in the source.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(length(min = 1)))]
    pub unless: Vec<String>,
    /// Pattern templates: `{value}`; a list value expands to one pattern per item.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(length(min = 1)))]
    pub patterns: Vec<String>,
    /// Read each of these files in turn (globs over the repository's files, templates of the
    /// part's values): one result per file, whose source is that file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub each: Option<Box<RoleEach>>,
    /// Patterns (source `forge default`) when the part does not apply.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(length(min = 1)))]
    pub otherwise: Vec<String>,
}

/// Per-file reading: each file's text is the source of `values`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RoleEach {
    /// Globs over the repository's files; an entry without wildcards names one file.
    #[schemars(length(min = 1), inner(length(min = 1)))]
    pub files: Vec<String>,
    /// Only the files whose path matches this regular expression.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub matches: Option<String>,
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    /// Named values read from each file: `{name}` in a pattern.
    pub values: IndexMap<String, RoleValue>,
    /// A file gives patterns only when one of these values was read non-empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(length(min = 1)))]
    pub when: Vec<String>,
    /// Pattern templates for each file, `{dir}` its directory and `{value}` its values.
    #[schemars(length(min = 1), inner(length(min = 1)))]
    pub patterns: Vec<String>,
}

/// A file Forge reads, never runs: `{file, ini | toml | json | yaml | text | regex}` or
/// `{exists}`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RoleSource {
    /// The file, relative to the repository.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub file: Option<String>,
    /// Found when this path exists; the value read is the path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub exists: Option<String>,
    /// An INI section: found when the file has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub ini: Option<String>,
    /// A dotted TOML key: found when present. A list: the tables found, merged in order
    /// (later keys win).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toml: Option<OneOrMany<String>>,
    /// A dotted JSON key, as `toml`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub json: Option<OneOrMany<String>>,
    /// A dotted YAML key, as `toml` (`.`: the whole document).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yaml: Option<OneOrMany<String>>,
    /// The file's text.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub text: bool,
    /// The first capture (group 1) of this regular expression in the file's text: found when
    /// it matches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub regex: Option<String>,
    /// An `ini` source found as soon as the file exists, with or without the section.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub even_empty: bool,
    /// A `toml`, `json` or `yaml` source found only when its value is of this kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is: Option<RoleValueKind>,
}

/// Every manifest named `file` (outside `skip` directories) whose JSON `key` equals `equals`
/// selects its directory (`{dir}`); one below it whose key differs is excluded from it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RoleNearest {
    /// The manifest's file name (`package.json`).
    #[schemars(length(min = 1))]
    pub file: String,
    /// Directories never searched for it (`[node_modules]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(inner(length(min = 1)))]
    pub skip: Vec<String>,
    /// The JSON key read in each manifest (`type`).
    #[schemars(length(min = 1))]
    pub json: String,
    /// The value that selects its directory (`module`).
    pub equals: String,
}

/// A value read from a source (a boolean or a number as its text), then checked and changed
/// item by item, in this order: `skip_empty`, `extract`, `matches`, `strip_prefix`,
/// `module_path`, `path`, `dirname_if`, `nonempty`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RoleValue {
    /// Read from this source instead of the part's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<RoleSource>,
    /// Dotted key in the source; `*` is every entry, `a|b` the first of them present.
    /// None: the source itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub key: Option<String>,
    /// Captures (group 1) in the text: every match of the first regular expression, then the
    /// first match of each next one within it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regex: Option<OneOrMany<String>>,
    /// A list: an array's strings, or a string split (whitespace unless `split` says).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub list: bool,
    /// How a string is split into a list, when not on whitespace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split: Option<RoleSplit>,
    /// Items are trimmed; blank ones are dropped.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skip_empty: bool,
    /// Each item is replaced by what this regular expression's group 1 captured at each of
    /// its matches in it (`["./a.ts", "./b.ts"]` → `./a.ts`, `./b.ts`), before `matches`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub extract: Option<String>,
    /// An item must match this regular expression, else it is invalid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub matches: Option<String>,
    /// An item must start with this prefix, which is removed, else it is invalid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub strip_prefix: Option<String>,
    /// A dotted module name becomes a path (`a.b` → `a/b`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub module_path: bool,
    /// A path starting with this word (a config format's name for the directory paths start
    /// from: `%(here)s`) has it removed, with the separator after it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub here: Option<String>,
    /// The item is a path in the repository, relative to it (`repo`) or to the source file's
    /// directory (`file`); one outside it, or absolute, is invalid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<RolePathBase>,
    /// A path matching this regular expression is replaced by its directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub dirname_if: Option<String>,
    /// An empty item is dropped.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub nonempty: bool,
    /// The value when it is absent or an empty list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<OneOrMany<String>>,
    /// An invalid item is dropped (`drop`, the default), or the part does not apply (`fail`).
    #[serde(default, skip_serializing_if = "RoleInvalid::is_drop")]
    pub invalid: RoleInvalid,
    /// The note an invalid item gives: `{source}`, `{value}` (the item as read, JSON) and
    /// `{raw}` (the whole value as read, JSON).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub note: Option<String>,
}

/// How a string value is split into a list: by `sep`, or by the separator `map` gives for the
/// source's `by` key (`default` when absent, `other` when not in `map`). `whitespace` is any
/// run of whitespace. With `in`, only for those source files (else whitespace).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RoleSplit {
    /// The separator (`","`); `whitespace` is any run of whitespace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub sep: Option<String>,
    /// A key of the source whose value picks the separator from `map`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub by: Option<String>,
    /// The separator for each value of the `by` key.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub map: IndexMap<String, String>,
    /// The separator when the `by` key's value is not in `map`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other: Option<String>,
    /// The separator when the `by` key is absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    /// Split this way only for these source files (`[flyway.conf]`); others split on whitespace.
    #[serde(default, rename = "in", skip_serializing_if = "Vec::is_empty")]
    pub in_: Vec<String>,
}

vocabulary!(
    /// The kind of a value read from TOML or JSON.
    RoleValueKind { String = "string", List = "list", Table = "table" }
);
vocabulary!(
    /// What a config path is relative to.
    RolePathBase { Repo = "repo", File = "file" }
);
vocabulary!(
    /// What an invalid item does.
    #[derive(Default)]
    RoleInvalid { #[default] Drop = "drop", Fail = "fail" }
);

impl RoleInvalid {
    fn is_drop(&self) -> bool {
        *self == RoleInvalid::Drop
    }
}
