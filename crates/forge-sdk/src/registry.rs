//! The registry of pack code: every function compiled into this Forge, by kind and name, with the schema of each
//! data name the code reads. Each pack-code crate's `register` fills it; the composition root builds it once and
//! gives the loader an [`Inventory`] of it ([`Built`]), which reports what is wrong with it. The pack host
//! (forge-project), alone, takes a function out of it, by the kind and name of a reference the loader resolved.

use std::collections::BTreeMap;
use std::fmt;

use forge_packs::ids::{CodeName, DataName};
use forge_packs::model::ast::AstRule;
use forge_packs::model::code::kind::{self, Kind};
use forge_packs::model::code::{Builtin, CodeEntry, Reads};
use forge_packs::{CodeKind, Inventory, refusal};
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::action::CheckFn;
use crate::ecosystem::{FormFn, LockReaderFn, ModulesFn, NamesFn, PrepareFn, ProbeFn, WriteDepsFn};
use crate::sandbox::SandboxValueFn;
use crate::setup::SetupActionFn;
use crate::types::TypeServiceCode;

/// A code kind's contract: the type of its functions.
pub trait Contract: Kind {
    /// The function (or table of functions) of this kind.
    type Code: Copy;
    /// As a registered [`Code`].
    fn wrap(code: Self::Code) -> Code;
    /// The function of a registered [`Code`] of this kind.
    fn unwrap(code: &Code) -> Option<Self::Code>;
}

/// Each kind's function type, written once: the [`Code`] enum and the [`Contract`] of each kind.
macro_rules! contracts {
    ($($kind:ident => $code:ty),+ $(,)?) => {
        /// One registered function, of its kind's signature.
        #[derive(Clone, Copy)]
        pub enum Code {
            $(
                #[doc = concat!("`", stringify!($kind), "`.")]
                $kind($code),
            )+
        }

        impl Code {
            /// Its kind.
            pub fn kind(&self) -> CodeKind {
                match self {
                    $(Code::$kind(_) => CodeKind::$kind,)+
                }
            }
        }

        $(
            impl Contract for kind::$kind {
                type Code = $code;
                fn wrap(code: $code) -> Code {
                    Code::$kind(code)
                }
                fn unwrap(code: &Code) -> Option<$code> {
                    match code {
                        Code::$kind(c) => Some(*c),
                        _ => None,
                    }
                }
            }
        )+
    };
}

contracts!(
    Check => CheckFn,
    Form => FormFn,
    LockReader => LockReaderFn,
    Names => NamesFn,
    Modules => ModulesFn,
    Prepare => PrepareFn,
    Probe => ProbeFn,
    TypeService => TypeServiceCode,
    SetupAction => SetupActionFn,
    SandboxValue => SandboxValueFn,
    WriteDeps => WriteDepsFn,
);

impl fmt::Debug for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Code({})", self.kind())
    }
}

/// A problem of the registry, alone or against the code entries that bind it. Each is a build mistake: the loader
/// reports it as a load issue (02.47).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RegistryIssue {
    /// Two functions registered under one kind and name.
    #[error("the {kind} code {name} is registered twice")]
    Duplicate {
        /// The kind.
        kind: CodeKind,
        /// The name.
        name: String,
    },
    /// Two schemas registered for one data name.
    #[error("the data {name} is given two different schemas")]
    DataConflict {
        /// The data name.
        name: String,
    },
    /// A code entry declaring data no registered code gives a schema for.
    #[error("the {kind} code {code} reads the data {data}, which no registered code gives a schema for")]
    DataWithoutSchema {
        /// The kind.
        kind: CodeKind,
        /// The code's name.
        code: String,
        /// The data name.
        data: String,
    },
    /// A function that reads data its code entry does not declare (02.45): the request would not
    /// hold it.
    #[error("the {kind} code {code} reads the data {data}, which its code entry does not declare")]
    DataUndeclared {
        /// The kind.
        kind: CodeKind,
        /// The code's name.
        code: String,
        /// The data name.
        data: String,
    },
    /// A reference whose function is not registered (a Catalog loaded with another inventory).
    #[error("the {kind} code {name} is not registered")]
    NotRegistered {
        /// The kind.
        kind: CodeKind,
        /// The name.
        name: String,
    },
}

/// The type the code reads a data name as.
#[derive(Debug)]
struct DataType {
    schema: Value,
    /// Why a file of the data does not read as it, and where.
    refusal: fn(&Value) -> Option<(String, String)>,
}

/// Every function compiled into this Forge.
#[derive(Debug, Default)]
pub struct Registry {
    code: BTreeMap<(CodeKind, String), Code>,
    data: BTreeMap<String, DataType>,
    /// The data each function reads (its `data` calls after its `add`).
    reads: BTreeMap<(CodeKind, String), Vec<String>>,
    /// The function the next `data` call is about.
    last: Option<(CodeKind, String)>,
    /// The engine's built-ins (engine functions, deciders), by name.
    builtins: Vec<(String, Builtin)>,
    issues: Vec<RegistryIssue>,
}

impl Registry {
    /// An empty registry.
    pub fn new() -> Registry {
        Registry::default()
    }

    /// Registers `code` as the function of kind `K` named `name` (its `code:` entry's name).
    pub fn add<K: Contract>(&mut self, name: &str, code: K::Code) -> &mut Registry {
        self.last = Some((K::KIND, name.to_owned()));
        match self.code.entry((K::KIND, name.to_owned())) {
            std::collections::btree_map::Entry::Occupied(_) => {
                self.issues.push(RegistryIssue::Duplicate { kind: K::KIND, name: name.to_owned() });
            }
            std::collections::btree_map::Entry::Vacant(v) => {
                v.insert(K::wrap(code));
            }
        }
        self
    }

    /// Registers the type `T` the code reads the data `name` as (spec 02.38), and that the
    /// function just added reads it (its code entry must declare it, 02.45). Data files are maps of entries; `T` is
    /// the whole merged map's type.
    pub fn data<T: JsonSchema + DeserializeOwned>(&mut self, name: &str) -> &mut Registry {
        if let Some(last) = &self.last {
            self.reads.entry(last.clone()).or_default().push(name.to_owned());
        }
        let schema = schemars::schema_for!(T).to_value();
        match self.data.get(name) {
            Some(prev) if prev.schema != schema => {
                self.issues.push(RegistryIssue::DataConflict { name: name.to_owned() })
            }
            Some(_) => {}
            None => {
                self.data.insert(name.to_owned(), DataType { schema, refusal: refusal::<T> });
            }
        }
        self
    }

    /// Registers the engine's built-ins: each crate that implements some gives their names and declarations
    /// (spec 04.72, 04.111). Pack data names them; no pack binds them.
    pub fn builtins<'n>(&mut self, builtins: impl IntoIterator<Item = (&'n str, Builtin)>) -> &mut Registry {
        self.builtins.extend(builtins.into_iter().map(|(n, b)| (n.to_owned(), b)));
        self
    }

    /// The function of kind `K` named `name`. The pack host's alone (ARCHITECTURE.md invariant 5).
    pub fn get<K: Contract>(&self, name: &str) -> Result<K::Code, RegistryIssue> {
        self.code
            .get(&(K::KIND, name.to_owned()))
            .and_then(K::unwrap)
            .ok_or_else(|| RegistryIssue::NotRegistered { kind: K::KIND, name: name.to_owned() })
    }

    /// Every registered function's kind and name.
    pub fn entries(&self) -> impl Iterator<Item = (CodeKind, &str)> {
        self.code.keys().map(|(k, n)| (*k, n.as_str()))
    }

    /// The schema registered for the data `name`.
    pub fn data_schema(&self, name: &str) -> Option<&Value> {
        self.data.get(name).map(|d| &d.schema)
    }

    /// The registry's problems, alone and against the bundled `entries` that bind it (02.47).
    fn issues(&self, entries: &[&CodeEntry]) -> Vec<RegistryIssue> {
        let mut out = self.issues.clone();
        // An action names functions and checks in one namespace.
        let shadowed =
            self.builtins.iter().filter(|(name, _)| self.code.contains_key(&(CodeKind::Check, name.clone())));
        out.extend(shadowed.map(|(name, _)| RegistryIssue::Duplicate { kind: CodeKind::Check, name: name.clone() }));
        out.extend(entries.iter().flat_map(|e| self.entry_issues(e)));
        out
    }

    /// A `code:` entry's problems: data its function reads that it does not declare, data it declares that has no
    /// schema.
    fn entry_issues(&self, e: &CodeEntry) -> Vec<RegistryIssue> {
        let (kind, code) = (e.kind, e.name.as_str());
        let reads = self.reads.get(&(kind, code.to_owned())).into_iter().flatten();
        let undeclared = reads.filter(|d| !e.data.iter().any(|x| x.as_str() == *d));
        let without_schema = e.data.iter().filter(|d| !self.data.contains_key(d.as_str()));
        undeclared
            .map(|d| RegistryIssue::DataUndeclared { kind, code: code.to_owned(), data: d.clone() })
            .chain(without_schema.map(|d| RegistryIssue::DataWithoutSchema {
                kind,
                code: code.to_owned(),
                data: d.as_str().to_owned(),
            }))
            .collect()
    }
}

/// What the binary parses sources with, besides its pack code: the grammars and the ast-grep rule check. The
/// composition root gives them from the code-search crate.
pub trait Grammars: Sync {
    /// The grammars this Forge parses sources with.
    fn grammars(&self) -> Vec<String>;
    /// Whether an ast-grep rule compiles for its grammar (spec 04.22); the error says why not.
    fn check_ast_grep(&self, rule: &AstRule) -> Result<(), String>;
}

/// The loader's [`Inventory`] of a registry and the binary's grammars.
#[derive(Clone, Copy)]
pub struct Built<'a> {
    /// The pack code.
    pub registry: &'a Registry,
    /// The grammars.
    pub grammars: &'a dyn Grammars,
}

impl Inventory for Built<'_> {
    fn code(&self) -> Vec<(CodeKind, String)> {
        self.registry.entries().map(|(k, n)| (k, n.to_owned())).collect()
    }

    #[expect(clippy::disallowed_methods, reason = "what the check is declared to read; it is not called")]
    fn check_reads(&self, name: &CodeName) -> Option<Reads> {
        self.registry.get::<kind::Check>(name.as_str()).ok().map(|check| check.reads())
    }

    fn code_issues(&self, entries: &[&CodeEntry]) -> Vec<String> {
        self.registry.issues(entries).iter().map(ToString::to_string).collect()
    }

    fn builtins(&self) -> Vec<(String, Builtin)> {
        self.registry.builtins.clone()
    }

    fn grammars(&self) -> Vec<String> {
        self.grammars.grammars()
    }

    fn data_schema(&self, data: &DataName) -> Option<Value> {
        self.registry.data_schema(data.as_str()).cloned()
    }

    fn data_refusal(&self, data: &DataName, file: &Value) -> Option<(String, String)> {
        (self.registry.data.get(data.as_str())?.refusal)(file)
    }

    fn check_ast_grep(&self, rule: &AstRule) -> Result<(), String> {
        self.grammars.check_ast_grep(rule)
    }
}
