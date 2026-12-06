//! The pack ↔ code boundary (spec 02, "Code binding"): code entries bind pack extensions compiled into Forge to
//! packs, and items reference them through [`CodeRef`]s typed by their kind, resolved and checked at load.
//!
//! This crate holds no function: the extensions themselves live in the pack-code crates, registered by kind and
//! name. The composition root describes them to the loader as an [`Inventory`], and maps a [`CodeRef<K>`] to the
//! function of kind `K` and that name.

use std::fmt;
use std::marker::PhantomData;

use serde_json::Value;

use crate::ids::{CodeName, DataName, PackId, RoleName, ToolId};

/// The roles pack extensions play (spec 02 Formats, "Code kinds").
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CodeKind {
    /// Judges a change and returns findings (a rule's `extension` action).
    Check,
    /// Reads one manifest entry into dependencies (a dependency source's `read[].form`).
    Form,
    /// Reads resolved versions from a lock file (a lock's `reader`).
    LockReader,
    /// Normalises package names (an ecosystem's `names`).
    Names,
    /// Lists the modules an installed distribution provides (an ecosystem's `modules`).
    Modules,
    /// Prepares a copy of the project's environment (an environment's `base.prepare`).
    Prepare,
    /// Answers type questions through a language server (a tool's `serve`).
    TypeService,
    /// Performs a setup step (a setup action's `extension`).
    SetupAction,
    /// Finds a machine value a sandbox setting needs (a sandbox entry's `{name}` value).
    SandboxValue,
    /// Writes the manifest declaring a rule test project's packages (an ecosystem's `write_deps`).
    WriteDeps,
}

impl CodeKind {
    /// Every kind.
    pub const ALL: [CodeKind; 10] = [
        CodeKind::Check,
        CodeKind::Form,
        CodeKind::LockReader,
        CodeKind::Names,
        CodeKind::Modules,
        CodeKind::Prepare,
        CodeKind::TypeService,
        CodeKind::SetupAction,
        CodeKind::SandboxValue,
        CodeKind::WriteDeps,
    ];

    /// The kind as written in `code:`.
    pub fn as_str(self) -> &'static str {
        match self {
            CodeKind::Check => "check",
            CodeKind::Form => "form",
            CodeKind::LockReader => "lock-reader",
            CodeKind::Names => "names",
            CodeKind::Modules => "modules",
            CodeKind::Prepare => "prepare",
            CodeKind::TypeService => "type-service",
            CodeKind::SetupAction => "setup-action",
            CodeKind::SandboxValue => "sandbox-value",
            CodeKind::WriteDeps => "write-deps",
        }
    }
}

impl fmt::Display for CodeKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The code kinds as types, so a reference says what it may be called as.
pub mod kind {
    use super::CodeKind;

    mod sealed {
        pub trait Sealed {}
    }

    /// A code kind as a type.
    pub trait Kind: sealed::Sealed + std::fmt::Debug + 'static {
        /// The kind.
        const KIND: CodeKind;
    }

    macro_rules! kinds {
        ($($(#[$doc:meta])* $name:ident),+ $(,)?) => {$(
            $(#[$doc])*
            #[derive(Debug)]
            pub enum $name {}
            impl sealed::Sealed for $name {}
            impl Kind for $name {
                const KIND: CodeKind = CodeKind::$name;
            }
        )+};
    }

    kinds!(
        /// `check`.
        Check,
        /// `form`.
        Form,
        /// `lock-reader`.
        LockReader,
        /// `names`.
        Names,
        /// `modules`.
        Modules,
        /// `prepare`.
        Prepare,
        /// `type-service`.
        TypeService,
        /// `setup-action`.
        SetupAction,
        /// `sandbox-value`.
        SandboxValue,
        /// `write-deps`.
        WriteDeps,
    );
}

/// A reference from pack data to a pack extension of kind `K`, resolved at load: the entry exists, is of kind
/// `K`, is compiled into Forge, and its pack is the referencing item's pack or one it composes (02.43, 02.44).
pub struct CodeRef<K: kind::Kind> {
    name: CodeName,
    pack: PackId,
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

impl<K: kind::Kind> Clone for CodeRef<K> {
    fn clone(&self) -> CodeRef<K> {
        CodeRef { name: self.name.clone(), pack: self.pack.clone(), _kind: PhantomData }
    }
}

impl<K: kind::Kind> fmt::Debug for CodeRef<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CodeRef<{}>({} of {})", K::KIND, self.name, self.pack)
    }
}

impl<K: kind::Kind> PartialEq for CodeRef<K> {
    fn eq(&self, other: &CodeRef<K>) -> bool {
        self.name == other.name && self.pack == other.pack
    }
}

impl<K: kind::Kind> Eq for CodeRef<K> {}

/// What a manifest entry read by a `form` looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FormShape {
    /// A list of requirement strings.
    List,
    /// A table name → range.
    Table,
    /// A text (a requirements file).
    Text,
    /// A pinned package manager.
    Pin,
}

/// What an entry binds: its kind, with a `form`'s shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntryKind {
    /// `check`.
    Check,
    /// `form`, with the shape of what it reads.
    Form(FormShape),
    /// `lock-reader`.
    LockReader,
    /// `names`.
    Names,
    /// `modules`.
    Modules,
    /// `prepare`.
    Prepare,
    /// `type-service`.
    TypeService,
    /// `setup-action`.
    SetupAction,
    /// `sandbox-value`.
    SandboxValue,
    /// `write-deps`.
    WriteDeps,
}

impl EntryKind {
    /// The code kind.
    pub fn code_kind(self) -> CodeKind {
        match self {
            EntryKind::Check => CodeKind::Check,
            EntryKind::Form(_) => CodeKind::Form,
            EntryKind::LockReader => CodeKind::LockReader,
            EntryKind::Names => CodeKind::Names,
            EntryKind::Modules => CodeKind::Modules,
            EntryKind::Prepare => CodeKind::Prepare,
            EntryKind::TypeService => CodeKind::TypeService,
            EntryKind::SetupAction => CodeKind::SetupAction,
            EntryKind::SandboxValue => CodeKind::SandboxValue,
            EntryKind::WriteDeps => CodeKind::WriteDeps,
        }
    }
}

/// One element of a bundled pack's `code:` list: a pack extension bound to the pack, with what it reads.
#[derive(Debug, Clone)]
pub struct CodeEntry {
    /// The pack that binds it.
    pub pack: PackId,
    /// Its name, unique per kind across packs (02.41).
    pub name: CodeName,
    /// Its kind.
    pub kind: EntryKind,
    /// One line: what it does.
    pub description: String,
    /// The data it reads; at run time it reads nothing else (02.45).
    pub data: Vec<DataName>,
    /// The roles it reads.
    pub roles: Vec<RoleName>,
    /// The tools it runs.
    pub tools: Vec<ToolId>,
}

/// What the running Forge is built with, as the loader needs to know it (02.40, 02.47, 03.41, 04.22). The
/// composition root implements it from the pack-code registries; forge-packs never names an extension.
pub trait Inventory: Sync {
    /// Every pack extension compiled into this Forge, by kind and name.
    fn code(&self) -> Vec<(CodeKind, String)>;

    /// The grammars this Forge parses sources with (a language's `grammar`).
    fn grammars(&self) -> Vec<String>;

    /// The JSON Schema of a data name, as the compiled code that reads it declares it; `None` when no compiled
    /// code declares one (02.38).
    fn data_schema(&self, data: &DataName) -> Option<Value>;

    /// Whether an `ast-grep` enforcement's rule object (`rule`, with its `constraints` and `utils`) compiles for
    /// a grammar (04.22); the error says why not.
    fn check_ast_grep(&self, grammar: &str, rule: &Value) -> Result<(), String>;
}

/// An inventory with nothing compiled in: every code entry and every grammar is refused. For reading packs where
/// no binary's contents matter (schema export, offline tools).
#[derive(Debug, Clone, Copy, Default)]
pub struct EmptyInventory;

impl Inventory for EmptyInventory {
    fn code(&self) -> Vec<(CodeKind, String)> {
        Vec::new()
    }

    fn grammars(&self) -> Vec<String> {
        Vec::new()
    }

    fn data_schema(&self, _: &DataName) -> Option<Value> {
        None
    }

    fn check_ast_grep(&self, grammar: &str, _: &Value) -> Result<(), String> {
        Err(format!("this Forge has no grammar {grammar}"))
    }
}
