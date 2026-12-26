//! The pack ↔ code boundary (spec 02, "Code binding"): code entries bind pack extensions compiled into Forge to
//! packs, and items reference them through [`CodeRef`]s typed by their kind, resolved and checked at load.
//!
//! This crate holds no function: the extensions themselves live in the pack-code crates, registered by kind and
//! name. The composition root describes them to the loader as an [`Inventory`], and maps a [`CodeRef<K>`] to the
//! function of kind `K` and that name.

use std::fmt;
use std::marker::PhantomData;

use forge_core::version::{DepVersion, VersionRange};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ids::{CodeName, DataName, PackId, RoleName, ToolId};
use crate::model::ast::AstRule;
use crate::model::permission::Decision;

/// The code kinds, written once: the [`CodeKind`] enum (its words as written in `code:`) and the [`kind`] marker
/// types, so a reference says what it may be called as.
macro_rules! code_kinds {
    ($($(#[$doc:meta])* $name:ident,)+) => {
        /// The roles pack extensions play (spec 02 Formats, "Code kinds"), as written in `code:`.
        #[derive(
            Debug,
            Clone,
            Copy,
            PartialEq,
            Eq,
            PartialOrd,
            Ord,
            Hash,
            Deserialize,
            JsonSchema,
            strum::Display,
            strum::IntoStaticStr,
        )]
        #[serde(rename_all = "kebab-case")]
        #[strum(serialize_all = "kebab-case")]
        #[schemars(transform = crate::fields::words)]
        pub enum CodeKind {
            $($(#[$doc])* $name,)+
        }

        /// The code kinds as types, so a reference says what it may be called as.
        pub mod kind {
            use super::CodeKind;

            mod sealed {
                pub trait Sealed {}
            }

            /// A code kind as a type.
            pub trait Kind: sealed::Sealed + std::fmt::Debug + Clone + Eq + 'static {
                /// The kind.
                const KIND: CodeKind;
            }

            $(
                $(#[$doc])*
                #[derive(Debug, Clone, PartialEq, Eq)]
                pub enum $name {}
                impl sealed::Sealed for $name {}
                impl Kind for $name {
                    const KIND: CodeKind = CodeKind::$name;
                }
            )+
        }
    };
}

code_kinds! {
    /// Judges a change and returns findings (a rule's `run: forge/<name>`).
    Check,
    /// Reads the packages of a manifest or a lock (a `read` entry's `read_by`).
    Form,
    /// Normalises package names (an ecosystem's `code`).
    Names,
    /// Reads what a version or a range allows (an ecosystem's `code`).
    Versions,
    /// Lists the distributions an environment holds (an ecosystem's `code`).
    Modules,
    /// Prepares a copy of the project's environment (an ecosystem's `code`).
    Prepare,
    /// Turns a path found into an environment's root and values (an ecosystem's `code`).
    Probe,
    /// Answers type questions through a language server (a tool's `language_server`).
    TypeService,
    /// Performs a setup step (a setup action's `run: forge/<name>`).
    SetupAction,
    /// Finds a machine value a sandbox setting needs (a sandbox entry's `{name}` value).
    SandboxValue,
    /// Writes the manifest declaring a rule test project's packages (an ecosystem's `code`).
    WriteDeps,
}

/// A package as a manifest or a lock writes it (03.76).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    /// Its name; the project facts normalise it with the ecosystem's `names`.
    pub name: String,
    /// Its version, or the range it is declared in; `None` where none is written.
    pub version: Option<String>,
}

/// What a version or a range allows, in the notation of its ecosystem (03.25).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Allowed {
    /// The lowest version.
    pub version: DepVersion,
    /// The range, in npm's syntax; `None` for an exact version or one that cannot be read (06.158).
    pub range: Option<VersionRange>,
}

/// A reference from pack data to a pack extension of kind `K`, resolved at load: the entry exists, is of kind
/// `K`, is compiled into Forge, and its pack is the referencing item's pack or one it composes (02.43, 02.44).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(bound = "")]
pub struct CodeRef<K: kind::Kind> {
    name: CodeName,
    pack: PackId,
    #[serde(skip)]
    _kind: PhantomData<fn() -> K>,
}

impl<K: kind::Kind> CodeRef<K> {
    pub(crate) fn new(name: CodeName, pack: PackId) -> CodeRef<K> {
        CodeRef { name, pack, _kind: PhantomData }
    }

    /// The code entry's name.
    pub fn name(&self) -> &CodeName {
        &self.name
    }

    /// The pack whose `code:` binds it.
    pub fn pack(&self) -> &PackId {
        &self.pack
    }

    /// Its kind.
    pub fn kind(&self) -> CodeKind {
        K::KIND
    }
}

impl<K: kind::Kind> fmt::Debug for CodeRef<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CodeRef<{}>({} of {})", K::KIND, self.name, self.pack)
    }
}

/// A trigger a `check` entry's `runs` names (spec 08 "Triggers").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(transform = crate::fields::words)]
pub enum RunsAt {
    /// After an edit.
    AfterEdit,
    /// At the turn's end.
    TurnEnd,
    /// The commit check.
    Commit,
    /// CI on a branch.
    PullRequest,
    /// The whole project.
    FullReport,
}

/// One element of a bundled pack's `code:` list: a pack extension bound to the pack, with what it reads.
#[derive(Debug, Clone)]
pub struct CodeEntry {
    /// The pack that binds it.
    pub(crate) pack: PackId,
    /// Its name, unique per kind across packs (02.41).
    pub name: CodeName,
    /// Its kind.
    pub kind: CodeKind,
    /// The triggers a `check` runs at; `None`: every one. At another it finds nothing (08.66).
    pub runs: Option<Vec<RunsAt>>,
    /// One line: what it does.
    pub description: String,
    /// The data it reads; at run time it reads nothing else (02.45).
    pub data: Vec<DataName>,
    /// The roles it reads.
    pub roles: Vec<RoleName>,
    /// The tools it runs.
    pub tools: Vec<ToolId>,
}

/// What an engine function or a `check` reads, as the type of its function says: one that reads only the change is given
/// it, so no pack has to say it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reads {
    /// The tree the run reads, whatever changed.
    Tree,
    /// What a change does: it does not apply to the whole project (08.28).
    Change,
}

/// A behaviour built into the engine that pack data names (spec 04): an engine function a run calls (04.72), or a
/// decider a policy entry names (04.111). The crate that implements it declares it, the composition root registers
/// it with the pack code, and the loader checks each reference against the declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Builtin {
    /// An engine function.
    Function {
        /// What it reads.
        reads: Reads,
        /// A rule's `review` rests on it: it judges edits the session asks about first (04.20, 09.50).
        review: bool,
    },
    /// A decider.
    Decider {
        /// The decision of a guard naming it (04.111).
        decision: Decision,
        /// Whether it reads a fact, which its guard then names (04.114).
        reads_fact: bool,
    },
}

/// A reference from pack data to a built-in, resolved at load against its declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltinRef {
    name: String,
    builtin: Builtin,
}

impl BuiltinRef {
    pub(crate) fn new(name: &str, builtin: Builtin) -> BuiltinRef {
        BuiltinRef { name: name.to_owned(), builtin }
    }

    /// Its name as written.
    pub fn as_str(&self) -> &str {
        &self.name
    }

    /// Its declaration.
    pub fn builtin(&self) -> Builtin {
        self.builtin
    }
}

/// What the running Forge is built with, as the loader needs to know it (02.40, 02.47, 03.41, 04.22). The
/// composition root implements it from the pack-code registries; forge-packs never names an extension.
pub trait Inventory: Sync {
    /// Every pack extension compiled into this Forge, by kind and name.
    fn code(&self) -> Vec<(CodeKind, String)>;

    /// What the `check` named `name` reads; `None`: this Forge has no such check.
    fn check_reads(&self, name: &CodeName) -> Option<Reads>;

    /// What is wrong with the compiled code itself or against the bundled `entries` that bind it: one name registered
    /// twice, data given two schemas, data read that the entry does not declare or declared that no code gives a
    /// schema for (02.47).
    fn code_issues(&self, entries: &[&CodeEntry]) -> Vec<String>;

    /// Every built-in, by name.
    fn builtins(&self) -> Vec<(String, Builtin)>;

    /// The grammars this Forge parses sources with (a language's `grammar`).
    fn grammars(&self) -> Vec<String>;

    /// The JSON Schema of a data name, as the compiled code that reads it declares it; `None` when no compiled
    /// code declares one (02.38).
    fn data_schema(&self, data: &DataName) -> Option<Value>;

    /// Why a file of a data name does not read as the type of the compiled code that reads it (a pattern that does
    /// not compile), with the pointer of the refused field (02.38).
    fn data_refusal(&self, data: &DataName, file: &Value) -> Option<(String, String)>;

    /// Whether an ast-grep rule compiles for its grammar (04.22); the error says why not.
    fn check_ast_grep(&self, rule: &AstRule) -> Result<(), String>;
}
