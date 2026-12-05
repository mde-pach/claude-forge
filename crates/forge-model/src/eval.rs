//! The one condition evaluator (spec 03.1–03.13): Kleene logic over [`Truth`], each evaluation recorded as a
//! [`Verdict`] whose [`Reason`] tree says, for each atom, the unit and what was [`Seen`]. Every site — pack
//! activation, items, signals, libraries, run gates, enforcement and tool conditions — is judged here, through a
//! [`Judge`] built for its moment.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;

use forge_packs::ids::{FactName, PackId, RoleName, RuleId};
use forge_packs::model::condition::EvalTime;
use forge_packs::model::condition::{Atom, Condition, KeyAtom, KeyTest, Node, Time};
use forge_packs::model::ecosystem::SignalValue;
use forge_packs::model::support::RoleMarker;
use forge_packs::model::values::{Globs, Place, Places, Polarity};
use serde_json::Value;

use crate::deps::DepVersion;
use crate::doc;
use crate::facts::{FactCause, FactOrigin, FactValue, ProjectFacts};
use crate::files::{CONTENT_LIMIT, has_wildcard, join};
use crate::ports::Machine;
use crate::units::{UnitId, Where};

/// A condition's result (spec 03 "Truth").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Truth {
    /// It holds.
    True,
    /// It does not hold.
    False,
    /// It depends on a run atom and was judged at plan time.
    Unknown,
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
        /// The unit it was judged in.
        unit: UnitId,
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

/// What an atom observed in its unit. Never the value of an environment variable, which may be a secret.
#[derive(Debug, Clone, PartialEq)]
pub enum Seen {
    /// A run atom (or a machine fact) judged at plan time: not read (03.5, 03.13).
    Deferred,
    /// A file that matched (repository path).
    File(String),
    /// No file matched.
    NoFile,
    /// A line that matched (`content`, `local_file`).
    Line {
        /// The repository path.
        path: String,
        /// The line, from 1.
        line: usize,
    },
    /// A file was read and no line matched.
    NoLine,
    /// A `key` atom's file and what it held.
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
        /// Its version.
        version: DepVersion,
    },
    /// None of the names is a dependency.
    NoDependency,
    /// A pinned package manager, with its version.
    Pin {
        /// The manager.
        manager: String,
        /// Its version.
        version: DepVersion,
    },
    /// No manifest pins it.
    NoPin,
    /// Whether the source declares something, the unit publishes a library, the repository publishes
    /// (`declares`, `library`, `published`).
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
    /// A role's file here.
    RoleFile {
        /// The role.
        role: RoleName,
        /// The repository path.
        path: String,
    },
    /// No named role has a file here.
    NoRoleFile,
    /// An environment variable.
    Env(EnvSeen),
}

/// What a `key` atom found at its key.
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
    /// Not set.
    Unset,
    /// Set and empty.
    Empty,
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
            Seen::Key {
                path,
                found: KeyFound::Value(v),
            } => write!(f, "{path} has {v}"),
            Seen::Key {
                path,
                found: KeyFound::Missing,
            } => write!(f, "{path} lacks it"),
            Seen::Key {
                path,
                found: KeyFound::Unparsable(e),
            } => write!(f, "{path} does not parse ({e})"),
            Seen::Dependency { name, version } => write!(f, "{name} {version}"),
            Seen::NoDependency => f.write_str("not a dependency"),
            Seen::Pin { manager, version } => write!(f, "{manager} {version} pinned"),
            Seen::NoPin => f.write_str("nothing pinned"),
            Seen::Found(b) => f.write_str(if *b { "yes" } else { "no" }),
            Seen::Fact {
                value,
                origin: FactOrigin::ThisMachine,
            } => write!(f, "{value} (this machine)"),
            Seen::Fact {
                value,
                origin: FactOrigin::Repository,
            } => write!(f, "{value}"),
            Seen::Active(a) if a.is_empty() => f.write_str("none active"),
            Seen::Active(a) => write!(f, "{} active", a.join(", ")),
            Seen::RoleFile { role, path } => write!(f, "{path} ({role})"),
            Seen::NoRoleFile => f.write_str("no file of the roles"),
            Seen::Env(EnvSeen::Unset) => f.write_str("unset"),
            Seen::Env(EnvSeen::Empty) => f.write_str("empty"),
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

/// The plan state the `packs` and `rules` atoms read: where each pack is active, where each rule is active and
/// decided `project` or undecided (05.68).
#[derive(Debug, Clone, Default)]
pub struct PlanState {
    /// Each active pack's units.
    pub packs: BTreeMap<PackId, Where>,
    /// Each rule active and binding the project, with its units.
    pub rules: BTreeMap<RuleId, Where>,
}

static NO_STATE: PlanState = PlanState {
    packs: BTreeMap::new(),
    rules: BTreeMap::new(),
};

/// Judges conditions: the project facts, the moment, and the plan state known so far. Build one with
/// [`ProjectFacts::judge`] (facts and activation), or [`crate::Plan::judge`] / [`crate::Plan::judge_at_run`].
pub struct Judge<'a, 'c> {
    facts: &'a ProjectFacts<'c>,
    moment: Moment<'a>,
    state: &'a PlanState,
    machine_facts: RefCell<BTreeMap<(FactName, UnitId), FactValue<'c>>>,
}

impl fmt::Debug for Judge<'_, '_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Judge")
            .field("moment", &self.moment)
            .finish_non_exhaustive()
    }
}

impl<'a, 'c> Judge<'a, 'c> {
    /// A judge over `facts` at `moment`, with the plan state `state`.
    pub fn new(
        facts: &'a ProjectFacts<'c>,
        moment: Moment<'a>,
        state: &'a PlanState,
    ) -> Judge<'a, 'c> {
        Judge {
            facts,
            moment,
            state,
            machine_facts: RefCell::new(BTreeMap::new()),
        }
    }

    /// A judge with no plan state (facts and libraries: their sites name no pack, role or rule).
    pub(crate) fn bare(facts: &'a ProjectFacts<'c>, moment: Moment<'a>) -> Judge<'a, 'c> {
        Judge::new(facts, moment, &NO_STATE)
    }

    /// The moment it judges at.
    pub fn moment(&self) -> Moment<'a> {
        self.moment
    }

    /// Evaluates `condition` in `unit` (03.3, 03.4).
    pub fn eval<T: Time>(&self, condition: &'c Condition<T>, unit: UnitId) -> Verdict<'c> {
        self.node(condition.node(), unit)
    }

    /// Evaluates `condition` in every unit of `at`, the root first: the units where it holds (03.3: holding in the
    /// root unit is every unit) and each unit's verdict.
    pub fn eval_units<T: Time>(&self, condition: &'c Condition<T>, at: &Where) -> PerUnit<'c> {
        let mut verdicts = Vec::new();
        for unit in at.units(self.facts.units()) {
            verdicts.push((unit, self.eval(condition, unit)));
        }
        PerUnit { verdicts }
    }

    fn node(&self, node: &'c Node, unit: UnitId) -> Verdict<'c> {
        match node {
            Node::All(children) => {
                let verdicts: Vec<Verdict<'c>> =
                    children.iter().map(|c| self.node(c, unit)).collect();
                let truth = if verdicts.iter().any(|v| v.truth == Truth::False) {
                    Truth::False
                } else if verdicts.iter().any(|v| v.truth == Truth::Unknown) {
                    Truth::Unknown
                } else {
                    Truth::True
                };
                Verdict {
                    truth,
                    reason: Reason::All(verdicts),
                }
            }
            Node::Any(children) => {
                let verdicts: Vec<Verdict<'c>> =
                    children.iter().map(|c| self.node(c, unit)).collect();
                let truth = if verdicts.iter().any(|v| v.truth == Truth::True) {
                    Truth::True
                } else if verdicts.iter().any(|v| v.truth == Truth::Unknown) {
                    Truth::Unknown
                } else {
                    Truth::False
                };
                Verdict {
                    truth,
                    reason: Reason::Any(verdicts),
                }
            }
            Node::Not(child) => {
                let v = self.node(child, unit);
                Verdict {
                    truth: v.truth.not(),
                    reason: Reason::Not(Box::new(v)),
                }
            }
            Node::Atom(atom) => {
                let (truth, seen) = self.atom(atom, unit);
                Verdict {
                    truth,
                    reason: Reason::Atom { atom, unit, seen },
                }
            }
        }
    }

    /// The units an atom looks in, in order (`in: [unit | project]`).
    fn places(&self, places: &Places, unit: UnitId) -> Vec<UnitId> {
        let units = self.facts.units();
        let mut out: Vec<UnitId> = Vec::new();
        for p in places.iter() {
            let u = match p {
                Place::Unit => unit,
                Place::Project => units.get(unit).project_root(),
            };
            if !out.contains(&u) {
                out.push(u);
            }
        }
        out
    }

    /// The first file of `unit` that `globs` match (include and no exclude, reach and `dir/` rules), as a
    /// repository path.
    fn first_file(
        &self,
        globs: &Globs,
        unit: UnitId,
        extra: &dyn Fn(&str) -> bool,
    ) -> Option<String> {
        let files = self.facts.files();
        let u = self.facts.units().get(unit);
        let hit = |rel: &str, polarity: Polarity| {
            globs
                .entries()
                .iter()
                .any(|e| e.polarity == polarity && files.hits(&e.glob, u.dir(), rel))
        };
        let literal = globs.entries().iter().all(|e| {
            e.polarity == Polarity::Include
                && !has_wildcard(e.glob.as_str())
                && !e.glob.as_str().ends_with('/')
        });
        if literal {
            // Names without wildcards: looked up, not scanned.
            return globs
                .entries()
                .iter()
                .map(|e| u.path_of(e.glob.as_str()))
                .find(|p| files.contains(p) && self.facts.units().of_path(p) == unit && extra(p));
        }
        u.files()
            .iter()
            .filter(|rel| hit(rel, Polarity::Include) && !hit(rel, Polarity::Exclude))
            .map(|rel| u.path_of(rel))
            .find(|p| extra(p))
    }

    fn atom(&self, atom: &'c Atom, unit: UnitId) -> (Truth, Seen) {
        if atom.time() == EvalTime::Run && matches!(self.moment, Moment::Plan) {
            return (Truth::Unknown, Seen::Deferred);
        }
        let facts = self.facts;
        match atom {
            Atom::Files { globs, places } => {
                for u in self.places(places, unit) {
                    if let Some(p) = self.first_file(globs, u, &|_| true) {
                        return (Truth::True, Seen::File(p));
                    }
                }
                (Truth::False, Seen::NoFile)
            }
            Atom::Sources(globs) => {
                let non_source = |p: &str| {
                    !facts
                        .roles()
                        .is_marked(facts.files(), facts.units(), RoleMarker::NonSource, p)
                };
                match self.first_file(globs, unit, &non_source) {
                    Some(p) => (Truth::True, Seen::File(p)),
                    None => (Truth::False, Seen::NoFile),
                }
            }
            Atom::Content {
                files: globs,
                pattern,
                places,
            } => {
                let read_any = std::cell::Cell::new(false);
                for u in self.places(places, unit) {
                    let found = std::cell::RefCell::new(None);
                    self.first_file(globs, u, &|p| {
                        let Some(text) = facts.files().text(p) else {
                            return false;
                        };
                        if text.len() > CONTENT_LIMIT {
                            return false;
                        }
                        read_any.set(true);
                        let line = text.lines().position(|l| pattern.is_match(l));
                        *found.borrow_mut() = line.map(|i| (p.to_owned(), i + 1));
                        line.is_some()
                    });
                    if let Some((path, line)) = found.into_inner() {
                        return (Truth::True, Seen::Line { path, line });
                    }
                }
                (
                    Truth::False,
                    if read_any.get() {
                        Seen::NoLine
                    } else {
                        Seen::NoFile
                    },
                )
            }
            Atom::Key(key) => self.key(key, unit),
            Atom::Dep {
                ecosystem,
                names,
                range,
            } => {
                let deps = facts.deps(unit).of(ecosystem);
                let found: Vec<_> = names
                    .iter()
                    .filter_map(|n| deps.and_then(|d| d.get(&facts.normalise(ecosystem, n))))
                    .collect();
                let in_range = found
                    .iter()
                    .find(|d| range.as_ref().is_none_or(|r| d.version.satisfies(r)));
                match in_range.or(found.first()) {
                    None => (Truth::False, Seen::NoDependency),
                    Some(d) => (
                        Truth::of(in_range.is_some()),
                        Seen::Dependency {
                            name: d.name.clone(),
                            version: d.version.clone(),
                        },
                    ),
                }
            }
            Atom::Pin {
                manager,
                range,
                places,
            } => {
                let mut seen = Seen::NoPin;
                for u in self.places(places, unit) {
                    for pin in facts
                        .deps(u)
                        .pins()
                        .iter()
                        .filter(|p| &p.manager == manager)
                    {
                        let holds = range.as_ref().is_none_or(|r| pin.version.satisfies(r));
                        seen = Seen::Pin {
                            manager: pin.manager.clone(),
                            version: pin.version.clone(),
                        };
                        if holds {
                            return (Truth::True, seen);
                        }
                    }
                }
                (Truth::False, seen)
            }
            Atom::Declares(source) => {
                let holds = facts.deps(unit).declares(source);
                (Truth::of(holds), Seen::Found(holds))
            }
            Atom::Library(ecosystem) => {
                let holds = facts.library(unit, ecosystem);
                (Truth::of(holds), Seen::Found(holds))
            }
            Atom::Published(ecosystem) => {
                let holds = facts.published().contains(ecosystem);
                (Truth::of(holds), Seen::Found(holds))
            }
            Atom::Fact { fact, values, .. } => match self.fact(fact, unit) {
                FactValue::Unknown => (Truth::Unknown, Seen::Deferred),
                FactValue::Known { value, cause } => (
                    Truth::of(values.contains(&value)),
                    Seen::Fact {
                        value,
                        origin: cause.origin(),
                    },
                ),
            },
            Atom::Packs(packs) => {
                let active: Vec<String> = packs
                    .iter()
                    .filter(|p| self.state.packs.get(*p).is_some_and(|w| w.contains(unit)))
                    .map(ToString::to_string)
                    .collect();
                (Truth::of(!active.is_empty()), Seen::Active(active))
            }
            Atom::Roles(roles) => {
                let u = facts.units().get(unit);
                for name in roles {
                    let Some(role) = facts.roles().get(name) else {
                        continue;
                    };
                    if let Some(p) = u
                        .files()
                        .iter()
                        .map(|r| u.path_of(r))
                        .find(|p| role.matches(facts.files(), facts.units(), p))
                    {
                        return (
                            Truth::True,
                            Seen::RoleFile {
                                role: name.clone(),
                                path: p,
                            },
                        );
                    }
                }
                (Truth::False, Seen::NoRoleFile)
            }
            Atom::Rules(rules) => {
                let active: Vec<String> = rules
                    .iter()
                    .filter(|r| self.state.rules.get(*r).is_some_and(|w| w.contains(unit)))
                    .map(ToString::to_string)
                    .collect();
                (Truth::of(!active.is_empty()), Seen::Active(active))
            }
            Atom::Env { var, matches } => {
                let Moment::Run(machine) = self.moment else {
                    return (Truth::Unknown, Seen::Deferred);
                };
                let seen = match machine.env(var) {
                    None => EnvSeen::Unset,
                    Some(v) if v.is_empty() => EnvSeen::Empty,
                    Some(v) if matches.as_ref().is_none_or(|m| m.is_match(&v)) => EnvSeen::Matches,
                    Some(_) => EnvSeen::NoMatch,
                };
                (Truth::of(seen == EnvSeen::Matches), Seen::Env(seen))
            }
            Atom::LocalFile {
                file,
                pattern,
                places,
            } => {
                let Moment::Run(machine) = self.moment else {
                    return (Truth::Unknown, Seen::Deferred);
                };
                let mut seen = Seen::NoFile;
                for u in self.places(places, unit) {
                    let path = join(facts.units().get(u).dir(), file);
                    let Some(bytes) = machine.read_local(&path) else {
                        continue;
                    };
                    let Some(pattern) = pattern else {
                        return (Truth::True, Seen::File(path));
                    };
                    let text = String::from_utf8_lossy(&bytes);
                    if let Some(i) = text.lines().position(|l| pattern.is_match(l)) {
                        return (Truth::True, Seen::Line { path, line: i + 1 });
                    }
                    seen = Seen::NoLine;
                }
                (Truth::False, seen)
            }
        }
    }

    fn key(&self, key: &KeyAtom, unit: UnitId) -> (Truth, Seen) {
        let mut first: Option<Seen> = None;
        for u in self.places(&key.places, unit) {
            let path = join(self.facts.units().get(u).dir(), &key.file);
            let Some(text) = self.facts.files().text(&path) else {
                continue;
            };
            let found = match doc::parse(key.format, &text) {
                Err(e) => KeyFound::Unparsable(e),
                Ok(v) => {
                    doc::navigate(&v, key.at.as_str()).map_or(KeyFound::Missing, KeyFound::Value)
                }
            };
            let holds = match &found {
                KeyFound::Value(v) => key.tests.iter().all(|t| key_test(t, v)),
                KeyFound::Missing | KeyFound::Unparsable(_) => false,
            };
            let seen = Seen::Key { path, found };
            if holds {
                return (Truth::True, seen);
            }
            first.get_or_insert(seen);
        }
        (Truth::False, first.unwrap_or(Seen::NoFile))
    }

    /// A fact's value in a unit at this moment (03.30–03.33).
    pub fn fact(&self, fact: &FactName, unit: UnitId) -> FactValue<'c> {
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
                self.machine_facts
                    .borrow_mut()
                    .insert((fact.clone(), unit), v.clone());
                v
            }
        }
    }

    /// A fact's value from its signals, the first by rank whose `when` holds, else its `otherwise` (03.30).
    pub(crate) fn compute_fact(
        &self,
        fact: &FactName,
        unit: UnitId,
        origin: FactOrigin,
    ) -> FactValue<'c> {
        let catalog: &'c forge_packs::Catalog = self.facts.catalog();
        let Some(decl) = catalog.ecosystems().facts.get(fact) else {
            return FactValue::Unknown;
        };
        let values = decl.values();
        for signal in &decl.signals {
            let verdict = self.eval(&signal.when, unit);
            if verdict.truth != Truth::True {
                continue;
            }
            let value = match &signal.value {
                SignalValue::Value(v) => Some(v.clone()),
                SignalValue::Pinned => self
                    .places(&signal.places, unit)
                    .into_iter()
                    .flat_map(|u| self.facts.deps(u).pins().iter())
                    .map(|p| p.manager.clone())
                    .find(|m| values.contains(&m.as_str())),
            };
            if let Some(value) = value {
                return FactValue::Known {
                    value,
                    cause: FactCause::Signal {
                        rank: signal.rank,
                        file: signal.file.clone(),
                        verdict,
                        origin,
                    },
                };
            }
        }
        FactValue::Known {
            value: decl.otherwise.clone(),
            cause: FactCause::Otherwise { origin },
        }
    }
}

fn key_test(test: &KeyTest, v: &Value) -> bool {
    match test {
        KeyTest::Is(kind) => doc::is_kind(v, *kind),
        KeyTest::Equals(e) => e == v,
        KeyTest::NonEmpty => doc::is_nonempty(v),
        KeyTest::ItemMatches(p) => v
            .as_array()
            .is_some_and(|a| a.iter().filter_map(Value::as_str).any(|s| p.is_match(s))),
    }
}

/// A condition's verdicts in each unit it was judged in.
#[derive(Debug, Clone)]
pub struct PerUnit<'c> {
    verdicts: Vec<(UnitId, Verdict<'c>)>,
}

impl<'c> PerUnit<'c> {
    /// Each unit's verdict, in unit order.
    pub fn verdicts(&self) -> &[(UnitId, Verdict<'c>)] {
        &self.verdicts
    }

    /// The units where it is not false (true, or unknown at plan time, 03.9): every unit when it holds at the root
    /// (03.3).
    pub fn not_false(&self) -> Option<Where> {
        if self
            .of(UnitId::ROOT)
            .is_some_and(|v| v.truth == Truth::True)
        {
            return Some(Where::Everywhere);
        }
        let units: std::collections::BTreeSet<UnitId> = self
            .verdicts
            .iter()
            .filter(|(_, v)| v.truth != Truth::False)
            .map(|(u, _)| *u)
            .collect();
        (!units.is_empty()).then_some(Where::Units(units))
    }

    /// The units where it holds, as a [`Where`] (03.3).
    pub fn holding(&self) -> Option<Where> {
        Where::of_units(
            self.verdicts
                .iter()
                .filter(|(_, v)| v.truth == Truth::True)
                .map(|(u, _)| *u)
                .collect(),
        )
    }

    /// The verdict in one unit.
    pub fn of(&self, unit: UnitId) -> Option<&Verdict<'c>> {
        self.verdicts
            .iter()
            .find(|(u, _)| *u == unit)
            .map(|(_, v)| v)
    }

    /// The verdict at the root unit, else the first judged.
    pub fn first(&self) -> Option<&Verdict<'c>> {
        self.of(UnitId::ROOT)
            .or_else(|| self.verdicts.first().map(|(_, v)| v))
    }
}
