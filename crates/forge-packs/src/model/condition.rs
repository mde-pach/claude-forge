//! The one Condition (spec 03): a tree of `all`, `any` and `not` over atoms, compiled once at load and typed by
//! the time it may be judged at. Its evaluator (Kleene logic, reason trees) is forge-model's; this module holds
//! what it evaluates.
//!
//! A condition written at a plan-time site is a [`Condition<Plan>`]: the loader refuses a run atom there, and a
//! fact atom naming a machine fact (03.6), so the type says it reads nothing from the machine. A run-time site's
//! condition is a [`Condition<Run>`]; a run condition may ask what a plan condition does, and the machine.

use std::fmt;
use std::marker::PhantomData;

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::ids::{EcosystemId, FactName, PackId, RuleId, SourceName, ToolId};
use crate::model::package::{Package, PackageOf};
use crate::model::values::{DataFormat, FilePatterns, LiteralPath, Pattern, Places, UnitIs};
use forge_core::keypath::KeyPath;

/// When a condition or a fact is judged (spec 03).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EvalTime {
    /// While planning, from the repository's files and the plan.
    Plan,
    /// Each time a run judges a change, on this machine.
    Run,
}

mod sealed {
    pub trait Sealed {}
}

/// The time a [`Condition`] may be judged at, as a type.
pub trait Time: sealed::Sealed + fmt::Debug + 'static {
    /// The latest time an atom of such a condition may need.
    const LATEST: EvalTime;
}

/// Plan time: the condition reads only the repository and the plan.
#[derive(Debug)]
pub enum Plan {}

/// Run time: the condition may read the machine.
#[derive(Debug)]
pub enum Run {}

impl sealed::Sealed for Plan {}
impl sealed::Sealed for Run {}

impl Time for Plan {
    const LATEST: EvalTime = EvalTime::Plan;
}

impl Time for Run {
    const LATEST: EvalTime = EvalTime::Run;
}

/// A compiled condition. An absent `when` is [`Condition::always`] (03.2).
#[derive(Debug)]
pub struct Condition<T: Time> {
    node: Node,
    _time: PhantomData<fn() -> T>,
}

impl<T: Time> Clone for Condition<T> {
    fn clone(&self) -> Condition<T> {
        Condition { node: self.node.clone(), _time: PhantomData }
    }
}

impl<T: Time> Condition<T> {
    /// The condition that always holds (an absent `when`).
    pub(crate) fn always() -> Condition<T> {
        Condition { node: Node::All(Vec::new()), _time: PhantomData }
    }

    /// The condition `node`, whose atoms the loader took for `T` ([`crate::load`]).
    pub(crate) fn of(node: Node) -> Condition<T> {
        debug_assert!(node.time() <= T::LATEST);
        Condition { node, _time: PhantomData }
    }

    /// Whether this is the empty conjunction (an absent `when`).
    pub fn is_always(&self) -> bool {
        matches!(&self.node, Node::All(children) if children.is_empty())
    }

    /// The tree.
    pub fn node(&self) -> &Node {
        &self.node
    }

    /// The latest time one of its atoms is judged at.
    pub(crate) fn time(&self) -> EvalTime {
        self.node.time()
    }

    /// Every atom, depth first.
    pub fn atoms(&self) -> Vec<&Atom> {
        let mut out = Vec::new();
        self.node.collect_atoms(&mut out);
        out
    }

    /// The atoms that hold where the condition does: every atom under no `not`, depth first.
    pub fn affirmed_atoms(&self) -> Vec<&Atom> {
        let mut out = Vec::new();
        self.node.collect_affirmed(&mut out);
        out
    }
}

/// A node of a condition tree.
#[derive(Debug, Clone)]
pub enum Node {
    /// Holds when every child holds (a mapping with several keys, `all:`); empty: always holds.
    All(Vec<Node>),
    /// Holds when a child holds (`any:`); empty: never holds.
    Any(Vec<Node>),
    /// Holds when the child does not (`not:`).
    Not(Box<Node>),
    /// One test.
    Atom(Atom),
}

impl Node {
    /// The latest time one of its atoms is judged at.
    pub(crate) fn time(&self) -> EvalTime {
        match self {
            Node::All(c) | Node::Any(c) => c.iter().map(Node::time).max().unwrap_or(EvalTime::Plan),
            Node::Not(c) => c.time(),
            Node::Atom(a) => a.time(),
        }
    }

    fn collect_atoms<'a>(&'a self, out: &mut Vec<&'a Atom>) {
        match self {
            Node::All(c) | Node::Any(c) => c.iter().for_each(|n| n.collect_atoms(out)),
            Node::Not(c) => c.collect_atoms(out),
            Node::Atom(a) => out.push(a),
        }
    }

    fn collect_affirmed<'a>(&'a self, out: &mut Vec<&'a Atom>) {
        match self {
            Node::All(c) | Node::Any(c) => c.iter().for_each(|n| n.collect_affirmed(out)),
            Node::Not(_) => {}
            Node::Atom(a) => out.push(a),
        }
    }
}

/// The kind of a value a `key` atom tests (`is`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(transform = crate::wire::words)]
pub enum ValueKind {
    /// A string.
    String,
    /// A list.
    List,
    /// A table (mapping).
    Table,
    /// A boolean.
    Bool,
    /// A number.
    Number,
    /// Null.
    Null,
}

impl ValueKind {
    /// Whether `value` is of this kind.
    pub fn is(self, value: &Value) -> bool {
        match self {
            ValueKind::String => value.is_string(),
            ValueKind::List => value.is_array(),
            ValueKind::Table => value.is_object(),
            ValueKind::Bool => value.is_boolean(),
            ValueKind::Number => value.is_number(),
            ValueKind::Null => value.is_null(),
        }
    }
}

/// A test of a key: it is there, and its value passes each test given (03.38).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeyTest {
    /// The key path; empty: the whole file.
    #[schemars(with = "String")]
    pub key: KeyPath,
    /// The kind of its value.
    pub is: Option<ValueKind>,
    /// Its value.
    pub equals: Option<Value>,
    /// Its text, an item of its list or a key of its table matches.
    pub matches: Option<Pattern>,
}

impl KeyTest {
    /// Whether `value`, a value the key holds, passes every test.
    pub fn passes(&self, value: &Value) -> bool {
        let matched = |p: &Pattern| match value {
            Value::String(s) => p.is_match(s),
            Value::Array(items) => items.iter().filter_map(Value::as_str).any(|s| p.is_match(s)),
            Value::Object(table) => table.keys().any(|k| p.is_match(k)),
            _ => false,
        };
        self.is.is_none_or(|kind| kind.is(value))
            && self.equals.as_ref().is_none_or(|e| e == value)
            && self.matches.as_ref().is_none_or(matched)
    }

    /// Whether `doc` holds the key with a value that passes.
    pub fn holds(&self, doc: &Value) -> bool {
        self.key.matches(doc).iter().any(|m| self.passes(&m.value))
    }
}

/// A `key` atom (spec 03): a file parses and holds a key.
#[derive(Debug, Clone)]
pub struct KeyAtom {
    /// The file, relative to each place.
    pub file: String,
    /// How it parses, from its extension.
    pub format: DataFormat,
    /// The key and the tests of its value.
    pub test: KeyTest,
    /// Where the file is looked for.
    pub places: Places,
}

/// Whose dependencies a `dep` atom reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DepOf {
    /// The unit's dependencies of an ecosystem.
    Ecosystem(EcosystemId),
    /// What a named dependency source declares, at its declared versions.
    Source(SourceName),
}

/// One package a `dep` atom asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepOn {
    /// Whose dependency.
    pub of: DepOf,
    /// The package, as written.
    pub package: Package,
}

/// One leaf of a condition (spec 03, Formats "Condition").
#[derive(Debug, Clone)]
pub enum Atom {
    /// A file matches the list (a glob ending in `/` matches a directory holding a file).
    Files {
        /// The list.
        files: FilePatterns,
        /// A line of the file, of at most 1 MiB, matches (`^`, `$` anchor lines).
        content: Option<Pattern>,
        /// Where they are looked for.
        places: Places,
    },
    /// One of these files is on this machine, git-ignored or not (`git_ignored`, run time).
    LocalFiles {
        /// The files.
        files: Vec<LiteralPath>,
        /// A line of the file matches.
        content: Option<Pattern>,
        /// Where they are looked for.
        places: Places,
    },
    /// A file parses and holds a key.
    Key(KeyAtom),
    /// One of the packages is a dependency of the unit, in its range.
    Dep {
        /// The packages, any of which counts.
        packages: Vec<DepOn>,
        /// Where the dependencies are looked for.
        places: Places,
    },
    /// The fact has one of the values in the unit. One atom per fact: a `facts` map of several is their `all`.
    Fact {
        /// The fact.
        fact: FactName,
        /// Its accepted values (each one it can take, 03.8).
        values: Vec<String>,
        /// Whose value is asked.
        places: Places,
        /// The fact's time: `Run` for a machine fact.
        time: EvalTime,
    },
    /// One of the packs is active in the unit.
    Packs(Vec<PackId>),
    /// One of the rules is active in the unit and decided `project` or undecided (setup sites only).
    Rules(Vec<RuleId>),
    /// The project configures one of the tools for the unit (06.56, setup and norm sites only).
    Configured(Vec<ToolId>),
    /// The unit's environment of that ecosystem is found on this machine (03.66; run time).
    Environment(EcosystemId),
    /// One of the packages is installed on this machine, in its range (run time).
    Installed {
        /// The packages.
        packages: Vec<PackageOf>,
        /// Whose environments are looked in.
        places: Places,
    },
    /// The unit is one of these kinds (03.3: a condition naming it is not spread from the root).
    Unit(Vec<UnitIs>),
    /// The environment variable is set, not empty, and matches (run time).
    Env {
        /// The variable.
        var: String,
        /// The pattern its value matches.
        matches: Pattern,
    },
}

impl Atom {
    /// When the atom is judged.
    pub fn time(&self) -> EvalTime {
        match self {
            Atom::Fact { time, .. } => *time,
            atom => atom.kind().time(),
        }
    }

    /// The atom's key as written in a condition.
    pub fn kind(&self) -> AtomKind {
        match self {
            Atom::Files { .. } => AtomKind::Files,
            Atom::Key(_) => AtomKind::Key,
            Atom::Dep { .. } => AtomKind::Dep,
            Atom::Fact { .. } => AtomKind::Facts,
            Atom::Packs(_) => AtomKind::Packs,
            Atom::Rules(_) => AtomKind::Rules,
            Atom::Configured(_) => AtomKind::Configured,
            Atom::Env { .. } => AtomKind::Env,
            Atom::LocalFiles { .. } => AtomKind::GitIgnored,
            Atom::Environment(_) => AtomKind::Environment,
            Atom::Installed { .. } => AtomKind::Installed,
            Atom::Unit(_) => AtomKind::Unit,
        }
    }
}

/// The atom keys of a condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum AtomKind {
    /// `files`.
    Files,
    /// `key`.
    Key,
    /// `dep`.
    Dep,
    /// `facts`.
    Facts,
    /// `packs`.
    Packs,
    /// `rules`.
    Rules,
    /// `configured`.
    Configured,
    /// `env` (run).
    Env,
    /// `git_ignored` (run).
    GitIgnored,
    /// `environment` (run).
    Environment,
    /// `installed` (run).
    Installed,
    /// `unit`.
    Unit,
}

impl AtomKind {
    /// The key as written.
    pub fn as_str(self) -> &'static str {
        self.into()
    }

    /// When an atom of this kind is judged; a fact, when its own signals are.
    pub(crate) fn time(self) -> EvalTime {
        match self {
            AtomKind::Env | AtomKind::GitIgnored | AtomKind::Environment | AtomKind::Installed => EvalTime::Run,
            _ => EvalTime::Plan,
        }
    }
}

/// A place a condition is written (spec 03, Sites): it fixes the atoms the condition may use, its [`Time`] when they are judged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::Display)]
pub enum Site {
    /// `pack.yaml` `when`.
    #[strum(to_string = "pack when")]
    Pack,
    /// A norm's `when`.
    #[strum(to_string = "norm when")]
    Norm,
    /// A capability's `when`.
    #[strum(to_string = "capability when")]
    Capability,
    /// A catalogue's `when`.
    #[strum(to_string = "catalogue when")]
    Catalogue,
    /// A policy's `when`.
    #[strum(to_string = "policy when")]
    Policy,
    /// A setup's `when`.
    #[strum(to_string = "setup when")]
    Setup,
    /// A setup action's `when`.
    #[strum(to_string = "setup action when")]
    SetupAction,
    /// A tool's `on_path_when`.
    #[strum(to_string = "on_path_when")]
    OnPath,
    /// The `also_when` of a tool's audit.
    #[strum(to_string = "audit also_when")]
    Audit,
    /// A rule's `when`.
    #[strum(to_string = "rule when")]
    Rule,
    /// A `run` enforcement's `when`.
    #[strum(to_string = "enforcement when")]
    Enforcement,
    /// A tool substitute's `when`.
    #[strum(to_string = "substitute when")]
    Substitute,
    /// The `when` of an MCP server's language.
    #[strum(to_string = "MCP language when")]
    Language,
    /// An ecosystem signal's `when`.
    #[strum(to_string = "signal when")]
    Signal,
    /// An ecosystem environment entry's `when`.
    #[strum(to_string = "environment entry when")]
    Environment,
}

impl Site {
    /// Whether an atom of this kind may be written here (the Sites table; time is checked apart).
    pub(crate) fn allows(self, kind: AtomKind) -> bool {
        match kind {
            AtomKind::Rules | AtomKind::Configured => matches!(self, Site::Norm | Site::Setup | Site::SetupAction),
            // what environment entries find: their own `when` and the signals they read cannot ask it
            AtomKind::Packs | AtomKind::Environment | AtomKind::Installed => {
                !matches!(self, Site::Signal | Site::Environment)
            }
            _ => true,
        }
    }
}
