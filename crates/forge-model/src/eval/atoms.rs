//! What each atom observes (spec 03 "Atoms"): the project's files and dependencies, the plan state, the facts and,
//! at run time, the machine. The evaluator's logic is in the parent module.

use std::cell::RefCell;

use forge_packs::ids::FactName;
use forge_packs::model::condition::{Atom, DepOf, DepOn, EvalTime, KeyAtom, KeyTest};
use forge_packs::model::package::PackageOf;
use forge_packs::model::values::{FilePattern, FilePatterns, LiteralPath, Pattern, Places, Polarity, UnitIs};
use serde_json::Value;

use super::{EnvSeen, Judge, KeyFound, Moment, Seen, Truth};
use crate::LineAnswer;
use crate::deps::Dependency;
use crate::doc;
use crate::facts::FactValue;
use crate::files::first_line_of;
use crate::patterns::By;
use crate::ports::{InstalledHere, Machine};
use crate::units::{UnitId, UnitKind};
use forge_core::relpath::join;

/// The file a pattern names, when it is no wildcard, directory, role or `!`.
fn literal(e: &FilePattern) -> Option<&str> {
    match e {
        FilePattern::Glob { polarity: Polarity::Include, glob, .. } if glob.is_literal() => {
            Some(glob.as_str()).filter(|g| !g.ends_with('/'))
        }
        FilePattern::Glob { .. } | FilePattern::Role { .. } => None,
    }
}

impl<'a, 'c> Judge<'a, 'c> {
    /// The first file of `unit` that `list` holds (reach and `dir/` rules) and `extra` takes, as a repository path.
    fn first_file(&self, list: &FilePatterns, unit: UnitId, extra: &dyn Fn(&str) -> bool) -> Option<String> {
        let (facts, files) = (self.facts, self.facts.files());
        let u = facts.units().get(unit);
        if let Some(names) = list.entries().iter().map(literal).collect::<Option<Vec<&str>>>() {
            // Names without wildcards: looked up, not scanned.
            return names
                .into_iter()
                .filter_map(|name| u.path_of(name))
                .find(|p| files.contains(p) && facts.units().of_path(p) == unit && extra(p));
        }
        let held = |p: &String| {
            list.is_match(|e| match e {
                FilePattern::Glob { glob, .. } => files.vendored().hits(By::Unit, glob, u.dir(), p),
                FilePattern::Role { role, .. } => facts.has_role(p, role),
            })
        };
        let first = u.files().iter().filter_map(|rel| u.path_of(rel)).filter(held).find(|p| extra(p));
        match &first {
            // one file answers it: while it is there, no other changes the answer
            Some(p) => {
                files.contains(p);
            }
            None => facts.asked(list, unit),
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
            Atom::Files { files, content: None, places } => {
                let file = self.places(places, unit).into_iter().find_map(|u| self.first_file(files, u, &|_| true));
                file.map_or((Truth::False, Seen::NoFile), |path| (Truth::True, Seen::File(path)))
            }
            Atom::Files { files, content: Some(pattern), places } => self.content(files, pattern, places, unit),
            Atom::LocalFiles { files, content, places } => {
                machine.map_or(DEFERRED, |m| self.local_files(m, files, content.as_ref(), self.places(places, unit)))
            }
            Atom::Key(key) => self.key(key, unit),
            Atom::Dep { packages, places } => self.dep(packages, self.places(places, unit)),
            Atom::Fact { fact, values, places, .. } => self.fact_in(fact, values, self.places(places, unit)),
            Atom::Packs(packs) => active_in(packs, |p| self.state.packs.get(p).is_some_and(|w| w.contains(unit))),
            Atom::Rules(rules) => active_in(rules, |r| self.state.rules.get(r).is_some_and(|w| w.contains(unit))),
            Atom::Configured(tools) => {
                active_in(tools, |t| self.state.configured.get(t).is_some_and(|units| units.contains(&unit)))
            }
            Atom::Env { var, matches } => machine.map_or(DEFERRED, |m| env(m, var, matches)),
            Atom::Unit(kinds) => found(kinds.iter().any(|k| unit_is(*k, facts.units().get(unit).kind()))),
            Atom::Environment(ecosystem) => {
                let dir = facts.units().get(unit).dir();
                machine.and_then(|m| m.environment(dir, ecosystem.as_str())).map_or(DEFERRED, found)
            }
            Atom::Installed { packages, places } => {
                machine.map_or(DEFERRED, |m| self.installed(m, packages, self.places(places, unit)))
            }
        }
    }

    /// The first line `pattern` matches in a file of the places that `list` holds (a file over the content limit
    /// is not read).
    fn content(&self, list: &FilePatterns, pattern: &Pattern, places: &Places, unit: UnitId) -> (Truth, Seen) {
        let files = self.facts.files();
        let read_any = std::cell::Cell::new(false);
        for u in self.places(places, unit) {
            let found = RefCell::new(None);
            self.first_file(list, u, &|p| match files.first_line(p, pattern) {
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

    /// The first of the packages that is a dependency in the places, in its range, else the first that is one.
    fn dep(&self, packages: &[DepOn], places: Vec<UnitId>) -> (Truth, Seen) {
        let mut first = None;
        for (on, d) in places
            .into_iter()
            .flat_map(|u| packages.iter().map(move |on| (on, u)))
            .flat_map(|(on, u)| self.named(on, u).into_iter().map(move |d| (on, d)))
        {
            let seen = Seen::Dependency { name: d.name.clone(), version: d.shown() };
            if on.package.range.as_ref().is_none_or(|r| d.within(r)) {
                return (Truth::True, seen);
            }
            first.get_or_insert(seen);
        }
        (Truth::False, first.unwrap_or(Seen::NoDependency))
    }

    /// The dependencies of a unit that are the package `on` (its name normalised by the ecosystem; `*`: every one).
    fn named(&self, on: &DepOn, unit: UnitId) -> Vec<&'a Dependency> {
        let (facts, name) = (self.facts, on.package.name.as_str());
        match &on.of {
            DepOf::Ecosystem(e) if name == "*" => facts.deps(unit).of(e).into_iter().flat_map(|d| d.values()).collect(),
            DepOf::Ecosystem(e) => facts.dependency(unit, e, name).into_iter().collect(),
            DepOf::Source(s) => {
                let name = match facts.source_ecosystem(s) {
                    Some(e) => facts.normalise(e, name),
                    None => name.to_owned(),
                };
                facts.deps(unit).of_source(s).iter().filter(|d| name == "*" || d.name == name).collect()
            }
        }
    }

    /// Whether the fact has one of `values` in one of the places: the first that has, else the first.
    fn fact_in(&self, fact: &'c FactName, values: &[String], places: Vec<UnitId>) -> (Truth, Seen) {
        let one = |u| match self.fact(fact, u) {
            FactValue::Unknown => DEFERRED,
            FactValue::Known { value, origin } => (Truth::of(values.contains(&value)), Seen::Fact { value, origin }),
        };
        let mut all = places.into_iter().map(one);
        let first = all.next().unwrap_or(DEFERRED);
        all.fold(first, |best, next| if next.0 > best.0 { next } else { best })
    }

    /// The first of the places where the machine has one of `files` (with a line `pattern` matches, when given).
    fn local_files(
        &self,
        machine: &dyn Machine,
        files: &[LiteralPath],
        pattern: Option<&Pattern>,
        places: Vec<UnitId>,
    ) -> (Truth, Seen) {
        let mut seen = Seen::NoFile;
        for (u, file) in places.into_iter().flat_map(|u| files.iter().map(move |f| (u, f))) {
            let Some(path) = join(self.facts.units().get(u).dir(), file.as_str()) else { continue };
            let Some(bytes) = machine.read_local(&path) else {
                continue;
            };
            let Some(pattern) = pattern else {
                return (Truth::True, Seen::File(path));
            };
            match first_line_of(&String::from_utf8_lossy(&bytes), pattern) {
                LineAnswer::At(line) => return (Truth::True, Seen::Line { path, line }),
                LineAnswer::None => seen = Seen::NoLine,
                LineAnswer::Unreadable => {}
            }
        }
        (Truth::False, seen)
    }

    /// The first of the packages installed in the places' environments, in its range, else the first installed.
    fn installed(&self, machine: &dyn Machine, packages: &[PackageOf], places: Vec<UnitId>) -> (Truth, Seen) {
        let mut first = None;
        for (u, package) in places.into_iter().flat_map(|u| packages.iter().map(move |p| (u, p))) {
            let dir = self.facts.units().get(u).dir();
            let version = match machine.installed(dir, &package.ecosystem, &package.name) {
                InstalledHere::Unknown => return DEFERRED,
                InstalledHere::Absent => continue,
                InstalledHere::At(version) => version,
            };
            let seen = Seen::Dependency { name: package.name.clone(), version: version.to_string() };
            if package.range.as_ref().is_none_or(|r| r.contains(&version)) {
                return (Truth::True, seen);
            }
            first.get_or_insert(seen);
        }
        (Truth::False, first.unwrap_or(Seen::NotInstalled))
    }

    fn key(&self, key: &KeyAtom, unit: UnitId) -> (Truth, Seen) {
        let mut first: Option<Seen> = None;
        for u in self.places(&key.places, unit) {
            let Some(path) = join(self.facts.units().get(u).dir(), &key.file) else { continue };
            let Some(parsed) = self.facts.files().document(&path, key.format) else { continue };
            let found = match parsed {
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

/// Whether a unit of `kind` is `is`.
fn unit_is(is: UnitIs, kind: UnitKind) -> bool {
    matches!(
        (is, kind),
        (UnitIs::Root, UnitKind::Root)
            | (UnitIs::Project, UnitKind::Project)
            | (UnitIs::Member, UnitKind::Member { .. })
    )
}

/// Whether something was found.
fn found(holds: bool) -> (Truth, Seen) {
    (Truth::of(holds), Seen::Found(holds))
}

/// How an environment variable is set, against its pattern.
fn env(machine: &dyn Machine, var: &str, matches: &Pattern) -> (Truth, Seen) {
    let seen = match machine.env(var) {
        None => EnvSeen::Unset,
        Some(v) if matches.is_match(&v) => EnvSeen::Matches,
        Some(_) => EnvSeen::NoMatch,
    };
    (Truth::of(seen == EnvSeen::Matches), Seen::Env(seen))
}
