//! The one Condition (spec 03): a tree of `all`, `any` and `not` over atoms, compiled once at load and typed by
//! the time it may be judged at. Its evaluator (Kleene logic, reason trees) is forge-model's; this module holds
//! what it evaluates.
//!
//! A condition written at a plan-time site is a [`Condition<Plan>`]: the loader refuses a run atom there, and a
//! fact atom naming a machine fact (03.6), so the type says it reads nothing from the machine. A run-time site's
//! condition is a [`Condition<Run>`]; every plan condition is also a run condition ([`Condition::into_run`]).

use std::fmt;
use std::marker::PhantomData;

use forge_core::version::VersionRange;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::ids::{EcosystemId, FactName, PackId, RoleName, RuleId, SourceName, ToolId};
use crate::model::values::{DataFormat, Globs, Pattern, Places, UnitIs};
use forge_core::glob::Glob;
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
    pub fn always() -> Condition<T> {
        Condition { node: Node::All(Vec::new()), _time: PhantomData }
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
    pub fn time(&self) -> EvalTime {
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

impl Condition<Plan> {
    /// The same condition at a run-time site (Plan ⊂ Run).
    pub fn into_run(self) -> Condition<Run> {
        Condition { node: self.node, _time: PhantomData }
    }

    /// A plan condition from a tree, refused (given back) when an atom is judged at run time.
    pub fn try_from_node(node: Node) -> Result<Condition<Plan>, Box<Node>> {
        if node.time() == EvalTime::Plan { Ok(Condition { node, _time: PhantomData }) } else { Err(Box::new(node)) }
    }
}

impl Condition<Run> {
    /// A run condition from any tree: a residual that forge-model leaves to judge at run time.
    pub fn from_tree(node: Node) -> Condition<Run> {
        Condition { node, _time: PhantomData }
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
    pub fn time(&self) -> EvalTime {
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

/// One test a `key` atom asks of the value at its key; every test given must hold.
#[derive(Debug, Clone)]
pub enum KeyTest {
    /// The value is of this kind (`is`).
    Is(ValueKind),
    /// The value equals this one (`equals`).
    Equals(Value),
    /// The value is not empty (`nonempty: true`).
    NonEmpty,
    /// The value is a list with an item matching (`matches`).
    ItemMatches(Pattern),
}

/// A `key` atom (spec 03): a file parses and holds a key.
#[derive(Debug, Clone)]
pub struct KeyAtom {
    /// The file, relative to each place.
    pub file: String,
    /// The file as a glob, compiled at load: what the plan's inputs match it by (09.20).
    pub file_glob: Box<Glob>,
    /// How it parses, from its extension.
    pub format: DataFormat,
    /// The key path; empty: the file parses.
    pub at: KeyPath,
    /// The tests of its value.
    pub tests: Vec<KeyTest>,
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

/// One leaf of a condition (spec 03, Formats "Condition").
#[derive(Debug, Clone)]
pub enum Atom {
    /// A file of the unit matches a glob (a glob ending in `/` matches a directory holding a file).
    Files {
        /// The globs.
        globs: Globs,
        /// Where they are matched.
        places: Places,
    },
    /// A file of the unit matches a glob and is in no role marked `non_source`.
    Sources(Globs),
    /// A line of a matching file of at most 1 MiB matches the pattern.
    Content {
        /// The files read.
        files: Globs,
        /// The line pattern (`^`, `$` anchor lines).
        pattern: Pattern,
        /// Where the files are looked for.
        places: Places,
    },
    /// A file parses and holds a key.
    Key(KeyAtom),
    /// One of the names is a dependency of the unit, in the range.
    Dep {
        /// Whose dependencies: an ecosystem's, or what one named source declares.
        of: DepOf,
        /// The package names, any of which counts.
        names: Vec<String>,
        /// The range the version must be in; absent: any version.
        range: Option<VersionRange>,
        /// Where the dependencies are looked for.
        places: Places,
    },
    /// That dependency source declares a dependency in the unit.
    Declares(SourceName),
    /// The unit publishes a library to that ecosystem.
    Library(EcosystemId),
    /// The repository shows evidence of publishing to that ecosystem.
    Published(EcosystemId),
    /// The fact has one of the values in the unit. One atom per fact: a `facts` map of several is their `all`.
    Fact {
        /// The fact.
        fact: FactName,
        /// Its accepted values (each one it can take, 03.8).
        values: Vec<String>,
        /// The fact's time: `Run` for a machine fact.
        time: EvalTime,
    },
    /// One of the packs is active in the unit.
    Packs(Vec<PackId>),
    /// One of the roles matches a file of the unit.
    Roles(Vec<RoleName>),
    /// One of the rules is active in the unit and decided `project` or undecided (setup sites only).
    Rules(Vec<RuleId>),
    /// The project configures one of the tools for the unit (06.56, setup and norm sites only).
    Configured(Vec<ToolId>),
    /// The unit's environment of that ecosystem is found on this machine (03.66; run time).
    Environment(EcosystemId),
    /// The unit is one of these kinds (03.3: a condition naming it is not spread from the root).
    Unit(Vec<UnitIs>),
    /// The environment variable is set, not empty, and matches (run time).
    Env {
        /// The variable.
        var: String,
        /// The pattern its value matches; absent: any value.
        matches: Option<Pattern>,
    },
    /// The file exists on this machine, git-ignored or not, and a line matches (run time).
    LocalFile {
        /// The file.
        file: String,
        /// The line pattern; absent: existing is enough.
        pattern: Option<Pattern>,
        /// Where it is looked for.
        places: Places,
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
            Atom::Sources(_) => AtomKind::Sources,
            Atom::Content { .. } => AtomKind::Content,
            Atom::Key(_) => AtomKind::Key,
            Atom::Dep { .. } => AtomKind::Dep,
            Atom::Declares(_) => AtomKind::Declares,
            Atom::Library(_) => AtomKind::Library,
            Atom::Published(_) => AtomKind::Published,
            Atom::Fact { .. } => AtomKind::Facts,
            Atom::Packs(_) => AtomKind::Packs,
            Atom::Roles(_) => AtomKind::Roles,
            Atom::Rules(_) => AtomKind::Rules,
            Atom::Configured(_) => AtomKind::Configured,
            Atom::Env { .. } => AtomKind::Env,
            Atom::LocalFile { .. } => AtomKind::LocalFile,
            Atom::Environment(_) => AtomKind::Environment,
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
    /// `sources`.
    Sources,
    /// `content`.
    Content,
    /// `key`.
    Key,
    /// `dep`.
    Dep,
    /// `declares`.
    Declares,
    /// `library`.
    Library,
    /// `published`.
    Published,
    /// `facts`.
    Facts,
    /// `packs`.
    Packs,
    /// `roles`.
    Roles,
    /// `rules`.
    Rules,
    /// `configured`.
    Configured,
    /// `env` (run).
    Env,
    /// `local_file` (run).
    LocalFile,
    /// `environment` (run).
    Environment,
    /// `unit`.
    Unit,
}

impl AtomKind {
    /// The key as written.
    pub fn as_str(self) -> &'static str {
        self.into()
    }

    /// When an atom of this kind is judged; a fact, when its own signals are.
    pub fn time(self) -> EvalTime {
        match self {
            AtomKind::Env | AtomKind::LocalFile | AtomKind::Environment => EvalTime::Run,
            _ => EvalTime::Plan,
        }
    }
}

/// A place a condition is written (spec 03, Sites): it fixes the condition's time and the atoms it may use.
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
    /// A tool's `provision.expose.when`.
    #[strum(to_string = "provision.expose.when")]
    Expose,
    /// A rule's `when`.
    #[strum(to_string = "rule when")]
    Rule,
    /// A `run` enforcement's `when`.
    #[strum(to_string = "enforcement when")]
    Enforcement,
    /// A tool substitute's `when`.
    #[strum(to_string = "substitute when")]
    Substitute,
    /// A tool reader's `when`.
    #[strum(to_string = "reader when")]
    Reader,
    /// An ecosystem signal's `when`.
    #[strum(to_string = "signal when")]
    Signal,
    /// An ecosystem environment entry's `when`.
    #[strum(to_string = "environment entry when")]
    Environment,
    /// An ecosystem library entry's `when`.
    #[strum(to_string = "library entry when")]
    Library,
}

impl Site {
    /// When the site's condition is judged.
    pub fn time(self) -> EvalTime {
        match self {
            Site::Rule
            | Site::Enforcement
            | Site::Substitute
            | Site::Reader
            | Site::Signal
            | Site::Environment
            | Site::Setup
            | Site::SetupAction => EvalTime::Run,
            Site::Pack
            | Site::Norm
            | Site::Capability
            | Site::Catalogue
            | Site::Policy
            | Site::Expose
            | Site::Library => EvalTime::Plan,
        }
    }

    /// Whether an atom of this kind may be written here (the Sites table; time is checked apart).
    pub fn allows(self, kind: AtomKind) -> bool {
        match kind {
            AtomKind::Rules | AtomKind::Configured => matches!(self, Site::Norm | Site::Setup | Site::SetupAction),
            AtomKind::Packs | AtomKind::Roles => !matches!(self, Site::Signal | Site::Environment | Site::Library),
            AtomKind::Facts => self != Site::Library,
            // what environment entries find: their own `when` and the signals they read cannot ask it
            AtomKind::Environment => !matches!(self, Site::Signal | Site::Environment | Site::Library),
            _ => true,
        }
    }
}
