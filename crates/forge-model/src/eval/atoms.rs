//! What each atom observes (spec 03 "Atoms"): the project's files and dependencies, the plan state, the facts and,
//! at run time, the machine. The evaluator's logic is in the parent module.

use std::cell::RefCell;

use forge_core::version::VersionRange;
use forge_packs::ids::RoleName;
use forge_packs::model::condition::{Atom, DepOf, EvalTime, KeyAtom, KeyTest};
use forge_packs::model::support::RoleMarker;
use forge_packs::model::values::{Globs, Pattern, Places, Polarity, UnitIs};
use serde_json::Value;

use super::{EnvSeen, Judge, KeyFound, Moment, Seen, Truth};
use crate::LineAnswer;
use crate::deps::Dependency;
use crate::doc;
use crate::facts::FactValue;
use crate::patterns::{By, PathPattern, Places as _};
use crate::ports::Machine;
use crate::units::{UnitId, UnitKind};
use forge_core::glob::{GlobEntry, list_matches};
use forge_core::relpath::join;

impl<'a, 'c> Judge<'a, 'c> {
    /// The first file of `unit` that `globs` match (include and no exclude, reach and `dir/` rules), as a
    /// repository path.
    fn first_file(&self, globs: &Globs, unit: UnitId, extra: &dyn Fn(&str) -> bool) -> Option<String> {
        let files = self.facts.files();
        let u = self.facts.units().get(unit);
        let literal = globs
            .entries()
            .iter()
            .all(|e| e.polarity == Polarity::Include && e.glob.is_literal() && !e.glob.as_str().ends_with('/'));
        if literal {
            // Names without wildcards: looked up, not scanned.
            return globs
                .entries()
                .iter()
                .filter_map(|e| u.path_of(e.glob.as_str()))
                .find(|p| files.contains(p) && self.facts.units().of_path(p) == unit && extra(p));
        }
        let hits = |p: &String| {
            let hit = |e: &GlobEntry| files.vendored().hits(By::Unit, &e.glob, u.dir(), p);
            list_matches(globs.entries(), |e| e.polarity, hit)
        };
        let first = u.files().iter().filter_map(|rel| u.path_of(rel)).filter(hits).find(|p| extra(p));
        match &first {
            // one file answers it: while it is there, no other changes the answer
            Some(p) => {
                files.contains(p);
            }
            None => files.asked_files(&PathPattern::of(globs, By::Unit), Some(u.dir())),
        }
        first
    }

    pub(super) fn atom(&self, atom: &'c Atom, unit: UnitId) -> (Truth, Seen) {
        let machine = match self.moment {
            Moment::Run(machine) => Some(machine),
            Moment::Plan => None,
        };
        if atom.time() == EvalTime::Run && machine.is_none() {
            return DEFERRED;
        }
        let facts = self.facts;
        match atom {
            Atom::Files { globs, places } => {
                let file = self.places(places, unit).into_iter().find_map(|u| self.first_file(globs, u, &|_| true));
                hit(file.map(Seen::File), Seen::NoFile)
            }
            Atom::Sources(globs) => {
                let non_source = |p: &str| !facts.is_marked(RoleMarker::NonSource, p);
                hit(self.first_file(globs, unit, &non_source).map(Seen::File), Seen::NoFile)
            }
            Atom::Content { files: globs, pattern, places } => self.content(globs, pattern, places, unit),
            Atom::Key(key) => self.key(key, unit),
            Atom::Dep { of, names, range, places } => self.dep(of, names, range.as_ref(), self.places(places, unit)),
            Atom::Declares(source) => found(!facts.deps(unit).of_source(source).is_empty()),
            Atom::Library(ecosystem) => found(facts.library(unit, ecosystem)),
            Atom::Published(ecosystem) => found(facts.published().contains(ecosystem)),
            Atom::Fact { fact, values, .. } => match self.fact(fact, unit) {
                FactValue::Unknown => DEFERRED,
                FactValue::Known { value, cause } => {
                    (Truth::of(values.contains(&value)), Seen::Fact { value, origin: cause.origin() })
                }
            },
            Atom::Packs(packs) => active_in(packs, |p| self.state.packs.get(p).is_some_and(|w| w.contains(unit))),
            Atom::Roles(roles) => self.roles(roles, unit),
            Atom::Rules(rules) => active_in(rules, |r| self.state.rules.get(r).is_some_and(|w| w.contains(unit))),
            Atom::Configured(tools) => {
                active_in(tools, |t| self.state.configured.get(t).is_some_and(|units| units.contains(&unit)))
            }
            Atom::Env { var, matches } => machine.map_or(DEFERRED, |m| env(m, var, matches.as_ref())),
            Atom::LocalFile { file, pattern, places } => {
                machine.map_or(DEFERRED, |m| self.local_file(m, file, pattern.as_ref(), self.places(places, unit)))
            }
            Atom::Unit(kinds) => found(kinds.iter().any(|k| unit_is(*k, facts.units().get(unit).kind()))),
            Atom::Environment(ecosystem) => {
                let dir = facts.units().get(unit).dir();
                machine.and_then(|m| m.environment(dir, ecosystem.as_str())).map_or(DEFERRED, found)
            }
        }
    }

    /// The first line `pattern` matches in a file of the places that `globs` match (a file over the content limit
    /// is not read).
    fn content(&self, globs: &Globs, pattern: &Pattern, places: &Places, unit: UnitId) -> (Truth, Seen) {
        let files = self.facts.files();
        let read_any = std::cell::Cell::new(false);
        for u in self.places(places, unit) {
            let found = RefCell::new(None);
            self.first_file(globs, u, &|p| match files.first_line(p, pattern) {
                LineAnswer::Unreadable => false,
                LineAnswer::None => {
                    read_any.set(true);
                    false
                }
                LineAnswer::At(line) => {
                    read_any.set(true);
                    *found.borrow_mut() = Some((p.to_owned(), line));
                    true
                }
            });
            if let Some((path, line)) = found.into_inner() {
                return (Truth::True, Seen::Line { path, line });
            }
        }
        (Truth::False, if read_any.get() { Seen::NoLine } else { Seen::NoFile })
    }

    /// The first of the dependencies named in the places that is in `range`, else the first named.
    fn dep(&self, of: &DepOf, names: &[String], range: Option<&VersionRange>, places: Vec<UnitId>) -> (Truth, Seen) {
        let found: Vec<&Dependency> = places.into_iter().flat_map(|u| self.named(of, names, u)).collect();
        let in_range = found.iter().find(|d| range.is_none_or(|r| d.within(r)));
        match in_range.or(found.first()) {
            None => (Truth::False, Seen::NoDependency),
            Some(d) => (Truth::of(in_range.is_some()), Seen::Dependency { name: d.name.clone(), version: d.shown() }),
        }
    }

    /// The dependencies of a unit an ecosystem or a source has under `names` (normalised by the ecosystem).
    fn named(&self, of: &DepOf, names: &[String], unit: UnitId) -> Vec<&'a Dependency> {
        let (facts, deps) = (self.facts, self.facts.deps(unit));
        match of {
            DepOf::Ecosystem(e) => names.iter().filter_map(|n| deps.of(e)?.get(&facts.normalise(e, n))).collect(),
            DepOf::Source(s) => {
                let names: Vec<String> = match facts.source_ecosystem(s) {
                    Some(e) => names.iter().map(|n| facts.normalise(e, n)).collect(),
                    None => names.to_vec(),
                };
                deps.of_source(s).iter().filter(|d| names.contains(&d.name)).collect()
            }
        }
    }

    /// The first file of the unit one of `roles` matches.
    fn roles(&self, roles: &[RoleName], unit: UnitId) -> (Truth, Seen) {
        let facts = self.facts;
        let role_file = roles.iter().find_map(|name| {
            Some(Seen::RoleFile { role: name.clone(), path: facts.first_role_file(name, unit)?.to_owned() })
        });
        hit(role_file, Seen::NoRoleFile)
    }

    /// The first of the places where the machine has `file` (with a line `pattern` matches, when it is given).
    fn local_file(
        &self,
        machine: &dyn Machine,
        file: &str,
        pattern: Option<&Pattern>,
        places: Vec<UnitId>,
    ) -> (Truth, Seen) {
        let mut seen = Seen::NoFile;
        for u in places {
            let Some(path) = join(self.facts.units().get(u).dir(), file) else { continue };
            let Some(bytes) = machine.read_local(&path) else {
                continue;
            };
            let Some(pattern) = pattern else {
                return (Truth::True, Seen::File(path));
            };
            if let Some(i) = String::from_utf8_lossy(&bytes).lines().position(|l| pattern.is_match(l)) {
                return (Truth::True, Seen::Line { path, line: i + 1 });
            }
            seen = Seen::NoLine;
        }
        (Truth::False, seen)
    }

    fn key(&self, key: &KeyAtom, unit: UnitId) -> (Truth, Seen) {
        let mut first: Option<Seen> = None;
        for u in self.places(&key.places, unit) {
            let Some(path) = join(self.facts.units().get(u).dir(), &key.file) else { continue };
            let Some(text) = self.facts.files().text(&path) else {
                continue;
            };
            let found = match key.format.parse(&text) {
                Err(e) => KeyFound::Unparsable(e),
                Ok(v) => key.at.value(&v).map_or(KeyFound::Missing, KeyFound::Value),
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
}

fn key_test(test: &KeyTest, v: &Value) -> bool {
    match test {
        KeyTest::Is(kind) => doc::is_kind(v, *kind),
        KeyTest::Equals(e) => e == v,
        KeyTest::NonEmpty => doc::is_nonempty(v),
        KeyTest::ItemMatches(p) => {
            v.as_array().is_some_and(|a| a.iter().filter_map(Value::as_str).any(|s| p.is_match(s)))
        }
    }
}

/// A `packs` or `rules` atom: true when one of `ids` is active here, the active ones seen.
fn active_in<I: ToString>(ids: &[I], active: impl Fn(&I) -> bool) -> (Truth, Seen) {
    let on: Vec<String> = ids.iter().filter(|i| active(i)).map(ToString::to_string).collect();
    (Truth::of(!on.is_empty()), Seen::Active(on))
}

/// An atom judged only when it runs.
const DEFERRED: (Truth, Seen) = (Truth::Unknown, Seen::Deferred);

/// True with what was seen, else false with `miss`.
fn hit(seen: Option<Seen>, miss: Seen) -> (Truth, Seen) {
    seen.map_or((Truth::False, miss), |seen| (Truth::True, seen))
}

/// Whether something was found.
/// Whether a unit of `kind` is `is`.
fn unit_is(is: UnitIs, kind: UnitKind) -> bool {
    matches!(
        (is, kind),
        (UnitIs::Root, UnitKind::Root)
            | (UnitIs::Project, UnitKind::Project)
            | (UnitIs::Member, UnitKind::Member { .. })
    )
}

fn found(holds: bool) -> (Truth, Seen) {
    (Truth::of(holds), Seen::Found(holds))
}

/// How an environment variable is set, against an optional pattern.
fn env(machine: &dyn Machine, var: &str, matches: Option<&Pattern>) -> (Truth, Seen) {
    let seen = match machine.env(var) {
        None => EnvSeen::Unset,
        Some(v) if v.is_empty() => EnvSeen::Empty,
        Some(v) if matches.is_none_or(|m| m.is_match(&v)) => EnvSeen::Matches,
        Some(_) => EnvSeen::NoMatch,
    };
    (Truth::of(seen == EnvSeen::Matches), Seen::Env(seen))
}
