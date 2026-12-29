//! The names `ecosystem.yaml`s declare: ecosystems, languages, and facts with what their signals say of each.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

use super::{EcoFile, valid};
use crate::ids::{EcosystemId, FactName, IdError, LanguageId, SourceName};
use crate::issues::{FileRef, Issues, ptr};
use crate::load::cond::FactInfo;
use crate::load::{Ctx, find_cycle};
use crate::model::condition::EvalTime;
use crate::wire::ecosystem as w;

/// What the signals of a declared fact say about it.
#[derive(Default)]
struct FactSeen {
    /// The values it can take: the one without a signal, then its signals' values.
    values: Vec<String>,
    /// Whether a signal reads the machine: an atom judged at run time.
    reads_machine: bool,
    /// The facts its signals name.
    names: Vec<FactName>,
}

impl FactSeen {
    /// What one of its signals says: a value it can take, what the signal's `when` reads.
    fn see(&mut self, s: &w::Signal) {
        if !self.values.contains(&s.value) {
            self.values.push(s.value.clone());
        }
        for (c, _) in s.when.walk() {
            self.reads_machine |= c.reads_machine();
            self.names.extend(c.facts.iter().flat_map(|f| f.keys()).filter_map(|f| FactName::parse(f).ok()));
        }
    }
}

/// The names of a section's entries that parse, with their entries and pointers; a name that does not parse is
/// an error.
fn parsed<'a, I, T>(
    entries: Option<&'a indexmap::IndexMap<String, T>>,
    section: &str,
    parse: fn(&str) -> Result<I, IdError>,
    file: &FileRef,
    issues: &mut Issues,
) -> Vec<(I, &'a T, String)> {
    let one = |(name, entry): (&String, &'a T)| match parse(name) {
        Ok(id) => Some((id, entry, ptr(section, name))),
        Err(e) => {
            issues.error(file, ptr(section, name), e.to_string());
            None
        }
    };
    entries.into_iter().flatten().filter_map(one).collect()
}

/// The names `ecosystem.yaml`s declare: ecosystems (03.53) and languages, each with the file that declared it first,
/// and facts with their values and time (03.8, 03.31, 03.32).
#[derive(Default)]
struct Declared {
    ecosystems: BTreeMap<EcosystemId, FileRef>,
    languages: BTreeMap<LanguageId, FileRef>,
    facts: BTreeMap<FactName, FactSeen>,
}

impl Declared {
    /// The names one file declares; a name declared twice is an error.
    fn file(&mut self, f: &EcoFile, issues: &mut Issues) {
        let file = &f.file;
        let ecosystems = parsed(f.wire.ecosystems.as_ref(), "/ecosystems", EcosystemId::parse, file, issues);
        for (e, p, prev) in again(ecosystems, &mut self.ecosystems, file) {
            issues.error(file, p, format!("the ecosystem {e} is already declared in {prev} (03.53)"));
        }
        let languages = parsed(f.wire.languages.as_ref(), "/languages", LanguageId::parse, file, issues);
        for (l, p, prev) in again(languages, &mut self.languages, file) {
            issues.error(file, p, format!("the language {l} is already declared in {prev}"));
        }
        for (n, otherwise, p) in parsed(f.wire.facts.as_ref(), "/facts", FactName::parse, file, issues) {
            match self.facts.entry(n) {
                Entry::Occupied(e) => {
                    issues.error(file, p, format!("the fact {} is already declared (03 facts)", e.key()))
                }
                Entry::Vacant(e) => {
                    e.insert(FactSeen { values: vec![otherwise.clone()], ..FactSeen::default() });
                }
            }
        }
    }
}

/// The names of `named` declared before, with the file that did; the others are recorded as declared in `file`.
fn again<I: Ord + Clone, T>(
    named: Vec<(I, &T, String)>,
    seen: &mut BTreeMap<I, FileRef>,
    file: &FileRef,
) -> Vec<(I, String, FileRef)> {
    let declared_before = |(id, _, p): (I, &T, String)| Some((id.clone(), p, seen.insert(id, file.clone())?));
    named.into_iter().filter_map(declared_before).collect()
}

/// The names the files declare, for every other file to name.
pub(crate) fn names(files: &[EcoFile], ctx: &mut Ctx<'_>) {
    let mut declared = Declared::default();
    for f in files {
        let managers =
            f.wire.ecosystems.iter().flatten().filter_map(|(_, e)| FactName::parse(e.manager.as_deref()?).ok());
        ctx.names.managers.extend(managers);
        declared.file(f, &mut ctx.issues);
        let sources = f.wire.dependencies.iter().flatten().filter_map(|d| SourceName::parse(d.name.as_deref()?).ok());
        ctx.names.sources.extend(sources);
    }
    let Declared { ecosystems, languages, mut facts } = declared;
    see_signals(files, &mut facts, ctx);
    check_fact_cycles(files, &facts, ctx);
    let machine = machine_facts(&facts);
    for (name, FactSeen { values, .. }) in facts {
        let time = if machine.contains(&name) { EvalTime::Run } else { EvalTime::Plan };
        ctx.names.facts.insert(name, FactInfo { values, time });
    }
    ctx.names.ecosystems = ecosystems.into_keys().collect();
    ctx.names.languages = languages.into_keys().collect();
}

/// What each fact's signals say about it; a signal of no declared fact is an error (02.54).
fn see_signals(files: &[EcoFile], facts: &mut BTreeMap<FactName, FactSeen>, ctx: &mut Ctx<'_>) {
    let signals = files.iter().flat_map(|f| valid(f.wire.signals.as_ref(), FactName::parse).map(move |s| (f, s)));
    for (f, (n, name, signals)) in signals {
        match facts.get_mut(&n) {
            Some(seen) => signals.iter().for_each(|s| seen.see(s)),
            None => ctx.issues.error(&f.file, ptr("/signals", name), format!("no fact {n} is declared (02.54)")),
        }
    }
}

/// 03.31: no cycle between facts.
fn check_fact_cycles(files: &[EcoFile], facts: &BTreeMap<FactName, FactSeen>, ctx: &mut Ctx<'_>) {
    let edges: BTreeMap<FactName, Vec<FactName>> = facts.iter().map(|(k, v)| (k.clone(), v.names.clone())).collect();
    let mut state = BTreeMap::new();
    for name in edges.keys() {
        let Some(cycle) = find_cycle(name, &edges, &mut state, &mut Vec::new()) else { continue };
        let declaring = files.iter().find(|f| f.wire.signals.as_ref().is_some_and(|s| s.contains_key(name.as_str())));
        if let Some(f) = declaring {
            let path: Vec<String> = cycle.iter().map(ToString::to_string).collect();
            let why = format!("the facts' signals form a cycle: {} (03.31)", path.join(" → "));
            ctx.issues.error(&f.file, ptr("/signals", name), why);
        }
    }
}

/// The machine facts: a signal reads the machine, or names a machine fact (to a fixed point).
fn machine_facts(facts: &BTreeMap<FactName, FactSeen>) -> BTreeSet<FactName> {
    let mut machine: BTreeSet<FactName> =
        facts.iter().filter(|(_, v)| v.reads_machine).map(|(k, _)| k.clone()).collect();
    loop {
        let names_machine = |v: &FactSeen| v.names.iter().any(|d| machine.contains(d));
        let more: Vec<FactName> =
            facts.iter().filter(|(k, v)| !machine.contains(*k) && names_machine(v)).map(|(k, _)| k.clone()).collect();
        if more.is_empty() {
            return machine;
        }
        machine.extend(more);
    }
}
