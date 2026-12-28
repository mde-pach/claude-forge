//! The one condition evaluator (spec 03.1–03.13): Kleene logic over [`Truth`], each evaluation recorded as a
//! [`Verdict`] whose [`Reason`] tree says, for each atom, the unit and what was [`Seen`]. Every site — pack
//! activation, items, signals, run gates, enforcement and tool conditions — is judged here, through a
//! [`Judge`] built for its moment.

mod atoms;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use forge_core::ids::ToolId;
use std::fmt;

use forge_packs::ids::{FactName, PackId, RuleId};
use forge_packs::model::condition::{Atom, Condition, EvalTime, Node, Time};
use forge_packs::model::file_test::FileTest;
use forge_packs::model::values::{LiteralPath, Places};
use serde_json::Value;

use crate::facts::{FactOrigin, FactValue, ProjectFacts};
use crate::ports::Machine;
use crate::units::{UnitId, Where};

/// A condition's result (spec 03 "Truth"), in Kleene order: `all` is the least of its children, `any` the greatest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Truth {
    /// It does not hold.
    False,
    /// It depends on a run atom and was judged at plan time.
    Unknown,
    /// It holds.
    True,
}

impl Truth {
    fn not(self) -> Truth {
        match self {
            Truth::True => Truth::False,
            Truth::False => Truth::True,
            Truth::Unknown => Truth::Unknown,
        }
    }

    fn of(holds: bool) -> Truth {
        if holds { Truth::True } else { Truth::False }
    }
}

/// One evaluation: its truth and why.
#[derive(Debug, Clone)]
pub struct Verdict<'c> {
    /// The result.
    pub truth: Truth,
    /// The record of the evaluation.
    pub reason: Reason<'c>,
}

/// The reason tree (spec 03 "Reason tree"): every node with its children's verdicts, every atom with its unit and
/// observation. Every child is kept, so `forge explain` prints the whole tree and `forge status` the failing
/// branch ([`Verdict::deciding`]).
#[derive(Debug, Clone)]
pub enum Reason<'c> {
    /// `all` (a mapping of several atoms, or an absent `when` when empty).
    All(Vec<Verdict<'c>>),
    /// `any`.
    Any(Vec<Verdict<'c>>),
    /// `not`.
    Not(Box<Verdict<'c>>),
    /// One atom, judged in one unit.
    Atom {
        /// The atom as the catalog holds it.
        atom: &'c Atom,
        /// What was observed.
        seen: Seen,
    },
}

impl<'c> Verdict<'c> {
    /// Whether it holds.
    pub fn holds(&self) -> bool {
        self.truth == Truth::True
    }

    /// The atoms that decided the truth, depth first: for a false `all` its false children, for a true `any` its
    /// true ones, for an unknown node its unknown children; under a `not`, those of the child. The one line of
    /// `forge status` (03.11), and the deferred atoms of 03.13.
    pub fn deciding(&self) -> Vec<&Verdict<'c>> {
        let mut out = Vec::new();
        self.collect_deciding(&mut out);
        out
    }

    /// Its deciding atoms, in one line (03.11): `<atom>: <what was seen>; …`.
    pub fn because(&self) -> String {
        let atoms = self.deciding().into_iter().filter_map(|decides| match &decides.reason {
            Reason::Atom { atom, seen } => Some(format!("{}: {seen}", atom_text(atom))),
            _ => None,
        });
        let parts: Vec<String> = atoms.collect();
        if parts.is_empty() { "its condition".to_owned() } else { parts.join("; ") }
    }

    fn collect_deciding<'s>(&'s self, out: &mut Vec<&'s Verdict<'c>>) {
        match &self.reason {
            Reason::Atom { .. } => out.push(self),
            Reason::Not(child) => child.collect_deciding(out),
            Reason::All(children) | Reason::Any(children) => {
                for c in children.iter().filter(|c| c.truth == self.truth) {
                    c.collect_deciding(out);
                }
            }
        }
    }
}

/// An atom with its argument, as written in a condition (03.11): `files [never.flag]`, `env ACME_X`.
pub fn atom_text(atom: &Atom) -> String {
    fn list<T: std::fmt::Display>(items: impl IntoIterator<Item = T>) -> String {
        format!("[{}]", items.into_iter().map(|i| i.to_string()).collect::<Vec<_>>().join(", "))
    }
    fn held(test: &FileTest) -> String {
        let content = test.content.iter().map(|c| format!(" {c}/"));
        let key = test.key.iter().flat_map(|k| &k.keys).map(|key| format!(" {key}"));
        content.chain(key).collect()
    }
    let arg = match atom {
        Atom::Files { files, holds, .. } => format!("{}{}", list(files.patterns()), held(holds)),
        Atom::LocalFiles { files, holds, .. } => {
            format!("{}{}", list(files.iter().map(LiteralPath::as_str)), held(holds))
        }
        Atom::Dep { packages, .. } => packages.iter().map(|on| on.package.to_string()).collect::<Vec<_>>().join(" | "),
        Atom::Fact { fact, values, .. } => format!("{fact} = {}", values.join(" | ")),
        Atom::Packs(p) => list(p),
        Atom::Rules(r) => list(r),
        Atom::Configured(t) => list(t),
        Atom::Env { var, matches } => format!("{var} /{matches}/"),
        Atom::Environment(e) => e.to_string(),
        Atom::Installed { packages, .. } => list(packages),
        Atom::Unit(k) => list(k),
    };
    format!("{} {arg}", atom.kind().as_str())
}

/// What an atom observed in its unit. Never the value of an environment variable, which may be a secret.
#[derive(Debug, Clone, PartialEq)]
pub enum Seen {
    /// A run atom (or a machine fact) judged at plan time: not read (03.5, 03.13).
    Deferred,
    /// A file that matched (repository path).
    File(String),
    /// No file matched.
    NoFile,
    /// A line that matched (`content`).
    Line {
        /// The repository path.
        path: String,
        /// The line, from 1.
        line: usize,
    },
    /// A file was read and no line matched.
    NoLine,
    /// The file a `key` was read in and what it held.
    Key {
        /// The repository path.
        path: String,
        /// The value at the key, or why there is none.
        found: KeyFound,
    },
    /// A dependency, with its version (in the range or not: the truth says).
    Dependency {
        /// The name, normalised.
        name: String,
        /// Its version: the lock's or the exact one, else the declared range (03.25).
        version: String,
    },
    /// None of the names is a dependency.
    NoDependency,
    /// None of the packages is installed here.
    NotInstalled,
    /// Whether the unit is of the kind, its environment found.
    Found(bool),
    /// A fact's value here.
    Fact {
        /// The value.
        value: String,
        /// Whose value it is (a machine fact's is this machine's, 03.34).
        origin: FactOrigin,
    },
    /// The named packs (or rules) active here, of those named.
    Active(Vec<String>),
    /// An environment variable.
    Env(EnvSeen),
}

/// What was found at a `key`.
#[derive(Debug, Clone, PartialEq)]
pub enum KeyFound {
    /// The value (its tests held or not: the truth says).
    Value(Value),
    /// The file has no such key.
    Missing,
    /// The file does not parse.
    Unparsable(String),
}

/// What an `env` atom saw, without the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvSeen {
    /// Not set, or empty.
    Unset,
    /// Set; its value matches (or no pattern was asked).
    Matches,
    /// Set; its value does not match.
    NoMatch,
}

impl fmt::Display for Seen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Seen::Deferred => f.write_str("judged when it runs"),
            Seen::File(p) => write!(f, "{p}"),
            Seen::NoFile => f.write_str("no file"),
            Seen::Line { path, line } => write!(f, "{path}:{line}"),
            Seen::NoLine => f.write_str("no line matches"),
            Seen::Key { path, found: KeyFound::Value(v) } => write!(f, "{path} has {v}"),
            Seen::Key { path, found: KeyFound::Missing } => write!(f, "{path} lacks it"),
            Seen::Key { path, found: KeyFound::Unparsable(e) } => write!(f, "{path} does not parse ({e})"),
            Seen::Dependency { name, version } => write!(f, "{name} {version}"),
            Seen::NoDependency => f.write_str("not a dependency"),
            Seen::NotInstalled => f.write_str("not installed"),
            Seen::Found(b) => f.write_str(if *b { "yes" } else { "no" }),
            Seen::Fact { value, origin: FactOrigin::ThisMachine } => write!(f, "{value} (this machine)"),
            Seen::Fact { value, origin: FactOrigin::Repository } => write!(f, "{value}"),
            Seen::Active(a) if a.is_empty() => f.write_str("none active"),
            Seen::Active(a) => write!(f, "{} active", a.join(", ")),
            Seen::Env(EnvSeen::Unset) => f.write_str("unset"),
            Seen::Env(EnvSeen::Matches) => f.write_str("set"),
            Seen::Env(EnvSeen::NoMatch) => f.write_str("set, not matching"),
        }
    }
}

/// When a condition is judged, and what it may read then.
#[derive(Clone, Copy)]
pub enum Moment<'a> {
    /// Plan time: the repository's files and the plan; run atoms are [`Truth::Unknown`].
    Plan,
    /// Run time, on this machine.
    Run(&'a dyn Machine),
}

impl fmt::Debug for Moment<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Moment::Plan => f.write_str("Plan"),
            Moment::Run(_) => f.write_str("Run"),
        }
    }
}

/// The plan state the `packs`, `rules` and `configured` atoms read: where each pack is active, where each rule is active and
/// decided `project` or undecided (05.68).
#[derive(Debug, Clone, Default)]
pub struct PlanState {
    /// Each active pack's units.
    pub packs: BTreeMap<PackId, Where>,
    /// Each rule active and binding the project, with its units.
    pub rules: BTreeMap<RuleId, Where>,
    /// Each tool a `configured` atom names, with the units the project configures it for (06.56).
    pub configured: BTreeMap<ToolId, BTreeSet<UnitId>>,
}

static NO_STATE: PlanState = PlanState { packs: BTreeMap::new(), rules: BTreeMap::new(), configured: BTreeMap::new() };

/// Judges conditions: the project facts, the moment, and the plan state known so far. Build one with
/// [`ProjectFacts::judge`] (facts and activation), or [`crate::Plan::judge`] / [`crate::Plan::judge_at_run`].
pub struct Judge<'a, 'c> {
    facts: &'a ProjectFacts<'c>,
    moment: Moment<'a>,
    state: &'a PlanState,
    machine_facts: RefCell<BTreeMap<(FactName, UnitId), FactValue>>,
}

impl fmt::Debug for Judge<'_, '_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Judge").field("moment", &self.moment).finish_non_exhaustive()
    }
}

impl<'a, 'c> Judge<'a, 'c> {
    /// A judge over `facts` at `moment`, with the plan state `state`.
    pub fn new(facts: &'a ProjectFacts<'c>, moment: Moment<'a>, state: &'a PlanState) -> Judge<'a, 'c> {
        Judge { facts, moment, state, machine_facts: RefCell::new(BTreeMap::new()) }
    }

    /// A judge with no plan state (facts: their signals name no pack or rule).
    pub(crate) fn bare(facts: &'a ProjectFacts<'c>, moment: Moment<'a>) -> Judge<'a, 'c> {
        Judge::new(facts, moment, &NO_STATE)
    }

    /// Evaluates `condition` in `unit` (03.3, 03.4).
    pub fn eval<T: Time>(&self, condition: &'c Condition<T>, unit: UnitId) -> Verdict<'c> {
        self.node(condition.node(), unit)
    }

    /// Evaluates `condition` in every unit of `at`, the root first: the units where it holds (03.3: holding in the
    /// root unit is every unit, unless it names a `unit` atom) and each unit's verdict.
    pub fn eval_units<T: Time>(&self, condition: &'c Condition<T>, at: &Where) -> PerUnit<'c> {
        let mut verdicts = Vec::new();
        for unit in at.units(self.facts.units()) {
            verdicts.push((unit, self.eval(condition, unit)));
        }
        // 03.3: a unit's kind and a fact are the unit's own: the root's do not stand for the other units'
        let spreads = !condition.atoms().iter().any(|a| matches!(a, Atom::Unit(_) | Atom::Fact { .. }));
        PerUnit { verdicts, spreads }
    }

    fn node(&self, node: &'c Node, unit: UnitId) -> Verdict<'c> {
        match node {
            Node::All(children) => {
                let verdicts: Vec<Verdict<'c>> = children.iter().map(|c| self.node(c, unit)).collect();
                let truth = verdicts.iter().map(|v| v.truth).min().unwrap_or(Truth::True);
                Verdict { truth, reason: Reason::All(verdicts) }
            }
            Node::Any(children) => {
                let verdicts: Vec<Verdict<'c>> = children.iter().map(|c| self.node(c, unit)).collect();
                let truth = verdicts.iter().map(|v| v.truth).max().unwrap_or(Truth::False);
                Verdict { truth, reason: Reason::Any(verdicts) }
            }
            Node::Not(child) => {
                let v = self.node(child, unit);
                Verdict { truth: v.truth.not(), reason: Reason::Not(Box::new(v)) }
            }
            Node::Atom(atom) => {
                let (truth, seen) = self.atom(atom, unit);
                Verdict { truth, reason: Reason::Atom { atom, seen } }
            }
        }
    }

    /// The units an atom looks in, in order (`in`).
    fn places(&self, places: &Places, unit: UnitId) -> Vec<UnitId> {
        self.facts.units().in_places(places, unit)
    }

    /// A fact's value in a unit at this moment (03.30–03.33).
    pub fn fact(&self, fact: &FactName, unit: UnitId) -> FactValue {
        let Some(decl) = self.facts.catalog().ecosystems().facts.get(fact) else {
            return FactValue::Unknown;
        };
        match (decl.time, self.moment) {
            (EvalTime::Plan, _) => self.facts.repo_fact(fact, unit),
            (EvalTime::Run, Moment::Plan) => FactValue::Unknown,
            (EvalTime::Run, Moment::Run(_)) => {
                if let Some(v) = self.machine_facts.borrow().get(&(fact.clone(), unit)) {
                    return v.clone();
                }
                let v = self.compute_fact(fact, unit, FactOrigin::ThisMachine);
                self.machine_facts.borrow_mut().insert((fact.clone(), unit), v.clone());
                v
            }
        }
    }

    /// A fact's value from its signals, the first by rank whose `when` holds, else the one `facts` gives it (03.30).
    pub(crate) fn compute_fact(&self, fact: &FactName, unit: UnitId, origin: FactOrigin) -> FactValue {
        let catalog: &'c forge_packs::Catalog = self.facts.catalog();
        let Some(decl) = catalog.ecosystems().facts.get(fact) else {
            return FactValue::Unknown;
        };
        for signal in &decl.signals {
            if self.eval(&signal.when, unit).truth == Truth::True {
                return FactValue::Known { value: signal.value.clone(), origin };
            }
        }
        FactValue::Known { value: decl.otherwise.clone(), origin }
    }
}

/// A condition's verdicts in each unit it was judged in.
#[derive(Debug, Clone)]
pub struct PerUnit<'c> {
    verdicts: Vec<(UnitId, Verdict<'c>)>,
    /// Holding at the root means every unit (03.3): false for a condition naming a `unit` atom.
    spreads: bool,
}

impl<'c> PerUnit<'c> {
    /// Each unit's verdict, in unit order.
    pub fn verdicts(&self) -> &[(UnitId, Verdict<'c>)] {
        &self.verdicts
    }

    /// The units where it is not false (true, or unknown at plan time, 03.9): every unit when it holds at the root
    /// (03.3).
    pub fn not_false(&self) -> Option<Where> {
        if self.spreads && self.of(UnitId::ROOT).is_some_and(|v| v.truth == Truth::True) {
            return Some(Where::Everywhere);
        }
        let units: std::collections::BTreeSet<UnitId> =
            self.verdicts.iter().filter(|(_, v)| v.truth != Truth::False).map(|(u, _)| *u).collect();
        (!units.is_empty()).then_some(Where::Units(units))
    }

    /// The units where it holds, as a [`Where`] (03.3).
    pub fn holding(&self) -> Option<Where> {
        let units: std::collections::BTreeSet<UnitId> =
            self.verdicts.iter().filter(|(_, v)| v.truth == Truth::True).map(|(u, _)| *u).collect();
        if self.spreads { Where::of_units(units) } else { (!units.is_empty()).then_some(Where::Units(units)) }
    }

    /// The verdict in one unit.
    pub fn of(&self, unit: UnitId) -> Option<&Verdict<'c>> {
        self.verdicts.iter().find(|(u, _)| *u == unit).map(|(_, v)| v)
    }

    /// The verdict at the root unit, else the first judged.
    pub fn first(&self) -> Option<&Verdict<'c>> {
        self.of(UnitId::ROOT).or_else(|| self.verdicts.first().map(|(_, v)| v))
    }
}
