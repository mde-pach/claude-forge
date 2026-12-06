//! The registry of pack code: every function compiled into this Forge, by kind and name, with the schema of each
//! data name the code reads. Each pack-code crate's `register` fills it; the composition root builds it once,
//! checks it against the Catalog and gives the loader an [`Inventory`] of it ([`Built`]). The engine reaches a
//! function only through a [`CodeRef<K>`] the loader resolved, so a reference's kind and the function's signature
//! agree by type.

use std::collections::BTreeMap;
use std::fmt;

use forge_packs::ids::DataName;
use forge_packs::model::code::Builtin;
use forge_packs::model::code::kind::{self, Kind};
use forge_packs::{Catalog, CodeKind, CodeRef, Inventory};
use schemars::JsonSchema;
use serde_json::Value;

use crate::action::{ActionRequest, CheckFn};
use crate::ecosystem::{FormFn, LockReaderFn, ModulesCode, NamesCode, PrepareFn, WriteDepsFn};
use crate::error::SdkError;
use crate::ports::Ports;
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
    Names => NamesCode,
    Modules => ModulesCode,
    Prepare => PrepareFn,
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

/// A problem of the registry, alone or against the Catalog. Each is a build mistake: the composition root reports
/// them as a `forge-failure`.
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
    /// A registered function no bundled pack's `code:` binds.
    #[error("the {kind} code {name} is registered but no pack binds it")]
    Unbound {
        /// The kind.
        kind: CodeKind,
        /// The name.
        name: String,
    },
    /// A code entry with no registered function (the loader refuses it too, 02.40).
    #[error("pack {pack} binds the {kind} code {name}, which is not registered")]
    Missing {
        /// The binding pack.
        pack: String,
        /// The kind.
        kind: CodeKind,
        /// The name.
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
    /// A function that reads data its code entry does not declare (02.45, resolution 105): the request would not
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

/// Every function compiled into this Forge.
#[derive(Debug, Default)]
pub struct Registry {
    code: BTreeMap<(CodeKind, String), Code>,
    data: BTreeMap<String, Value>,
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

    /// Registers the schema of the data `name` as the type `T` the code reads it as (spec 02.38), and that the
    /// function just added reads it (its code entry must declare it, 02.45). Data files are maps of entries; `T` is
    /// the whole merged map's type.
    pub fn data<T: JsonSchema>(&mut self, name: &str) -> &mut Registry {
        if let Some(last) = &self.last {
            self.reads.entry(last.clone()).or_default().push(name.to_owned());
        }
        let schema = schemars::schema_for!(T).to_value();
        match self.data.get(name) {
            Some(prev) if *prev != schema => self.issues.push(RegistryIssue::DataConflict { name: name.to_owned() }),
            Some(_) => {}
            None => {
                self.data.insert(name.to_owned(), schema);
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

    /// The function a resolved reference names.
    pub fn get<K: Contract>(&self, code: &CodeRef<K>) -> Result<K::Code, RegistryIssue> {
        self.named::<K>(code.name().as_str())
    }

    /// The function of kind `K` named `name` (`forge internal <function>`, where the name comes from the command
    /// line and was checked against the Catalog).
    pub fn named<K: Contract>(&self, name: &str) -> Result<K::Code, RegistryIssue> {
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
        self.data.get(name)
    }

    /// The registry's problems, alone and against `catalog`: duplicates and data conflicts, functions no pack
    /// binds, entries with no function, data read with no schema.
    pub fn check(&self, catalog: &Catalog) -> Vec<RegistryIssue> {
        let mut out = self.issues.clone();
        let mut bound = std::collections::BTreeSet::new();
        for e in catalog.code_entries() {
            let kind = e.kind;
            let key = (kind, e.name.as_str().to_owned());
            if !self.code.contains_key(&key) {
                out.push(RegistryIssue::Missing { pack: e.pack.to_string(), kind, name: key.1.clone() });
            }
            for d in self.reads.get(&key).into_iter().flatten() {
                if !e.data.iter().any(|x| x.as_str() == d) {
                    out.push(RegistryIssue::DataUndeclared { kind, code: key.1.clone(), data: d.clone() });
                }
            }
            for d in &e.data {
                if !self.data.contains_key(d.as_str()) {
                    out.push(RegistryIssue::DataWithoutSchema {
                        kind,
                        code: key.1.clone(),
                        data: d.as_str().to_owned(),
                    });
                }
            }
            bound.insert(key);
        }
        for (kind, name) in self.code.keys() {
            if !bound.contains(&(*kind, name.clone())) {
                out.push(RegistryIssue::Unbound { kind: *kind, name: name.clone() });
            }
        }
        out
    }

    /// `forge internal <function>` for a pack extension of kind `check`: the request's JSON in, the response's JSON
    /// out (spec 08.56). A request that does not parse is an error for the caller to report.
    pub fn call_check(&self, name: &str, request: &[u8], ports: &Ports<'_>) -> Result<Vec<u8>, CallError> {
        let check = self.named::<kind::Check>(name)?;
        let request: ActionRequest =
            serde_json::from_slice(request).map_err(|source| SdkError::Json { what: "action request", source })?;
        let response = check(&request, ports);
        Ok(serde_json::to_vec(&response).map_err(|source| SdkError::Json { what: "action response", source })?)
    }
}

/// Why `forge internal <function>` answered no response.
#[derive(Debug, thiserror::Error)]
pub enum CallError {
    /// No such function.
    #[error(transparent)]
    Registry(#[from] RegistryIssue),
    /// The request or response is not the contract's JSON.
    #[error(transparent)]
    Sdk(#[from] SdkError),
}

/// What the binary parses sources with, besides its pack code: the grammars and the ast-grep rule check. The
/// composition root gives them from the code-search crate.
pub trait Grammars: Sync {
    /// The grammars this Forge parses sources with.
    fn grammars(&self) -> Vec<String>;
    /// Whether an `ast-grep` rule object compiles for `grammar` (spec 04.22); the error says why not.
    fn check_ast_grep(&self, grammar: &str, rule: &Value) -> Result<(), String>;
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

    fn builtins(&self) -> Vec<(String, Builtin)> {
        self.registry.builtins.clone()
    }

    fn grammars(&self) -> Vec<String> {
        self.grammars.grammars()
    }

    fn data_schema(&self, data: &DataName) -> Option<Value> {
        self.registry.data_schema(data.as_str()).cloned()
    }

    fn check_ast_grep(&self, grammar: &str, rule: &Value) -> Result<(), String> {
        self.grammars.check_ast_grep(grammar, rule)
    }
}
