//! `ecosystem.yaml`s: read whether their pack is active or not (02.39), merged, ranked (03.35), compiled.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

use crate::ids::{CodeName, EcosystemId, FactName, IdError, LanguageId, PackId, SourceName, ToolId};
use crate::issues::{FileRef, Issues, Origin, ptr};
use crate::load::cond::{FactInfo, no_format};
use crate::load::{Ctx, find_cycle, globs};
use crate::model::Owner;
use crate::model::code::{CodeKind, CodeRef, FormShape, kind};
use crate::model::condition::{EvalTime, Site};
use crate::model::ecosystem::{
    DepRead, DepSource, Ecosystem, EcosystemIndex, EnvEntry, Fact, Language, Lock, Manager, Members, Signal,
    SignalValue,
};
use crate::model::environment::{PackageManifest, Way};
use crate::model::values::DataFormat;
use crate::wire::Kind;
use crate::wire::ecosystem as w;

use super::layout::{Layout, PackDir};

/// One read `ecosystem.yaml`.
pub(crate) struct EcoFile {
    pack: PackId,
    origin: Origin,
    file: FileRef,
    wire: w::EcosystemFile,
}

pub(crate) fn read(layout: &Layout, ctx: &mut Ctx<'_>) -> Vec<EcoFile> {
    let read = |(pack, dir): (&PackId, &PackDir)| {
        let f = dir.ecosystem.as_ref()?;
        let wire =
            ctx.reader.read::<w::EcosystemFile>(Kind::Ecosystem, &f.file, f.content.as_bytes(), &mut ctx.issues)?;
        Some(EcoFile { pack: pack.clone(), origin: dir.origin, file: f.file.clone(), wire })
    };
    layout.packs.iter().filter_map(read).collect()
}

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
        if let Some(v) = s.value.as_ref().filter(|v| !self.values.contains(v)) {
            self.values.push(v.clone());
        }
        for (c, _) in s.when.iter().flat_map(|when| when.walk()) {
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

/// Declared names: ecosystems (03.53), facts with their values and time (03.8, 03.31, 03.32), source names,
/// languages.
/// The names `ecosystem.yaml`s declare, with the file that declared each first.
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

pub(crate) fn names(files: &[EcoFile], ctx: &mut Ctx<'_>) {
    let mut declared = Declared::default();
    for f in files {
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

/// A ranked entry with where it was declared.
struct Ranked<T> {
    rank: u32,
    origin: Origin,
    file: FileRef,
    pointer: String,
    entry: T,
}

impl<T> Ranked<T> {
    fn of(f: &EcoFile, rank: u32, pointer: String, entry: T) -> Ranked<T> {
        Ranked { rank, origin: f.origin, file: f.file.clone(), pointer, entry }
    }
}

/// Orders ranked entries (03.35): one per rank, a project pack's replacing a bundled one of its rank.
fn ranked<T>(mut list: Vec<Ranked<T>>, what: &str, ctx: &mut Ctx<'_>) -> Vec<T> {
    list.sort_by_key(|e| (e.rank, e.origin));
    let mut out: BTreeMap<u32, (Origin, T)> = BTreeMap::new();
    for Ranked { rank, origin, file, pointer, entry } in list {
        match out.get(&rank) {
            Some((Origin::Bundled, _)) if origin == Origin::Project => {
                out.insert(rank, (origin, entry));
            }
            Some(_) => {
                ctx.issues.error(&file, ptr(&pointer, "rank"), format!("two {what} have the rank {rank} (03.35)"))
            }
            None => {
                out.insert(rank, (origin, entry));
            }
        }
    }
    out.into_values().map(|(_, t)| t).collect()
}

/// [`ranked`] within each ecosystem, then all by rank: entries of two ecosystems never compete.
fn per_ecosystem<T>(list: Vec<Ranked<T>>, eco: impl Fn(&T) -> EcosystemId, what: &str, ctx: &mut Ctx<'_>) -> Vec<T> {
    let mut groups: BTreeMap<EcosystemId, Vec<Ranked<T>>> = BTreeMap::new();
    for e in list {
        groups.entry(eco(&e.entry)).or_default().push(e);
    }
    let mut out: Vec<(u32, T)> = Vec::new();
    for (id, group) in groups {
        let mut ranks: Vec<u32> = group.iter().map(|e| e.rank).collect();
        ranks.sort_unstable();
        ranks.dedup();
        // `ranked` keeps one entry per rank, in rank order.
        out.extend(ranks.into_iter().zip(ranked(group, &format!("{what} of {id}"), ctx)));
    }
    out.sort_by_key(|(r, _)| *r);
    out.into_iter().map(|(_, t)| t).collect()
}

/// The ecosystem files, compiled into the index: each section by its own function, then signals ranked per fact,
/// managers checked against their ecosystem's manager fact, dependency sources ranked, locks ordered.
pub(crate) fn compile(files: Vec<EcoFile>, ctx: &mut Ctx<'_>) -> EcosystemIndex {
    let mut index = EcosystemIndex::default();
    let mut signals: BTreeMap<FactName, Vec<Ranked<Signal>>> = BTreeMap::new();
    let mut deps = Vec::new();
    for f in &files {
        let wire = &f.wire;
        let ecosystems = valid(wire.ecosystems.as_ref(), EcosystemId::parse)
            .map(|(id, name, e)| (id.clone(), ecosystem(id, e, f, ptr("/ecosystems", name), ctx)));
        index.ecosystems.extend(ecosystems);
        for (n, _, otherwise) in valid(wire.facts.as_ref(), FactName::parse) {
            let time = ctx.names.facts.get(&n).map_or(EvalTime::Plan, |i| i.time);
            let entry = Fact { name: n.clone(), otherwise: otherwise.clone(), time, signals: Vec::new() };
            index.facts.entry(n).or_insert(entry);
        }
        for (n, name, list) in valid(wire.signals.as_ref(), FactName::parse) {
            let list = each(Some(list), &ptr("/signals", name), |s, p| signal(s, f, p, ctx));
            signals.entry(n).or_default().extend(list);
        }
        deps.extend(each(wire.dependencies.as_ref(), "/dependencies", |d, p| dep_source(d, f, p, ctx)));
        if let Some(ws) = &wire.workspaces {
            index.workspace_packages.extend(ws.packages.iter().flatten().cloned());
            index.workspace_skip.extend(ws.skip.iter().flatten().cloned());
            index
                .workspace_members
                .extend(each(ws.members.as_ref(), "/workspaces/members", |m, p| members(m, f, p, ctx)));
        }
        let languages = valid(wire.languages.as_ref(), LanguageId::parse)
            .filter_map(|(id, name, l)| Some((id.clone(), language(l, f, ptr("/languages", name), ctx)?)));
        index.languages.extend(languages);
    }
    for (name, list) in signals {
        let ordered = ranked(list, &format!("signals of {name}"), ctx);
        if let Some(fact) = index.facts.get_mut(&name) {
            fact.signals = ordered;
        }
    }
    for (name, m) in managers(&files, ctx) {
        check_manager(&index, &name, &m, ctx);
        index.locks.extend(m.locks);
        index.environments.extend(m.environment);
        index.managers.insert(name, m.manager);
    }
    for d in &mut deps {
        d.entry.names = index.ecosystems.get(&d.entry.ecosystem).and_then(|e| e.names.clone());
    }
    index.dependencies = per_ecosystem(deps, |d: &DepSource| d.ecosystem.clone(), "dependency sources", ctx);
    let mut locks = std::mem::take(&mut index.locks);
    // stable: a manager's locks stay as its file orders them
    locks.sort_by_cached_key(|l| (l.ecosystem.clone(), detected(&index, l), l.manager.clone()));
    index.locks = locks;
    index
}

/// 03.55: how early the manager of `lock` is detected: the place of the first signal giving it among those of its
/// ecosystem's manager fact; after them all when none gives it.
fn detected(index: &EcosystemIndex, lock: &Lock) -> usize {
    let fact = index.ecosystems.get(&lock.ecosystem).and_then(|e| index.facts.get(e.manager.as_ref()?));
    let gives = |s: &Signal| matches!(&s.value, SignalValue::Value(v) if *v == lock.manager);
    fact.and_then(|f| f.signals.iter().position(gives)).unwrap_or(usize::MAX)
}

/// The entries of a map section whose names parse, with their names (a name that does not was reported by
/// [`names`]).
fn valid<I, T>(
    entries: Option<&indexmap::IndexMap<String, T>>,
    parse: fn(&str) -> Result<I, IdError>,
) -> impl Iterator<Item = (I, &String, &T)> {
    entries.into_iter().flatten().filter_map(move |(name, e)| Some((parse(name).ok()?, name, e)))
}

/// The entries of a list section compiled by `one`, each given its pointer under `section`.
fn each<T, U>(list: Option<&Vec<T>>, section: &str, mut one: impl FnMut(&T, String) -> Option<U>) -> Vec<U> {
    list.into_iter().flatten().enumerate().filter_map(|(i, x)| one(x, ptr(section, i))).collect()
}

/// The kinds of an ecosystem's code (03.53).
const ECOSYSTEM_CODE: [CodeKind; 5] =
    [CodeKind::Names, CodeKind::Modules, CodeKind::Probe, CodeKind::Prepare, CodeKind::WriteDeps];

/// Whether the code `name` has the kind `kind`.
fn has_kind(name: &str, kind: CodeKind, ctx: &Ctx<'_>) -> bool {
    CodeName::parse(name).is_ok_and(|n| ctx.code.contains_key(&(kind, n)))
}

/// The kind `K` of an ecosystem's code, when it has it.
fn part<K: kind::Kind>(e: &w::Ecosystem, f: &EcoFile, p: &str, ctx: &mut Ctx<'_>) -> Option<CodeRef<K>> {
    let name = e.code.as_deref().filter(|n| has_kind(n, K::KIND, ctx))?;
    ctx.code_ref::<K>(name, &Owner::Pack(f.pack.clone()), &f.file, ptr(p, "code"))
}

/// One ecosystem: its code, its manager fact and its installed manifest's format resolve; its lookup is its own.
fn ecosystem(id: EcosystemId, e: &w::Ecosystem, f: &EcoFile, p: String, ctx: &mut Ctx<'_>) -> Ecosystem {
    let file = &f.file;
    if let Some(name) = e.code.as_deref().filter(|n| !ECOSYSTEM_CODE.iter().any(|k| has_kind(n, *k, ctx))) {
        let kinds = ECOSYSTEM_CODE.map(|k| k.to_string()).join(", ");
        ctx.issues.error(file, ptr(&p, "code"), format!("no code entry {name} is declared of a kind {kinds} (02.43)"));
    }
    let environment = e.environment.as_ref();
    for (i, _) in environment.iter().flat_map(|env| &env.find).enumerate().filter(|(_, w)| **w == Way::Default) {
        let why = "this is the ecosystem's own lookup: only a manager's find ends with default (03.66)";
        ctx.issues.error(file, format!("{p}/environment/find/{i}"), why);
    }
    if e.test_install.is_some() && environment.is_none_or(|env| env.folder.is_none()) {
        let why = "it fills environment.folder: name that folder (04.83)";
        ctx.issues.error(file, ptr(&p, "test_install"), why);
    }
    let package_manifest = environment.and_then(|env| env.package_manifest.as_ref()).and_then(|name| {
        let format = format_of(name, file, format!("{p}/environment/package_manifest"), ctx)?;
        Some(PackageManifest { file: name.clone(), format })
    });
    Ecosystem {
        id,
        names: part::<kind::Names>(e, f, &p, ctx),
        modules: part::<kind::Modules>(e, f, &p, ctx),
        probe: part::<kind::Probe>(e, f, &p, ctx),
        prepare: part::<kind::Prepare>(e, f, &p, ctx),
        write_deps: part::<kind::WriteDeps>(e, f, &p, ctx),
        import_names: e.import_names.clone().unwrap_or_default().into_iter().collect(),
        manager: e.manager.as_deref().and_then(|m| ctx.resolve(m, file, ptr(&p, "manager"))),
        create: e.create.clone(),
        package_manifest,
        environment: e.environment.clone(),
        test_install: e.test_install.clone(),
    }
}

/// The format of the file `name` (03.59); a name `config-formats` does not hold is an error at `pointer`.
fn format_of(name: &str, file: &FileRef, pointer: String, ctx: &mut Ctx<'_>) -> Option<DataFormat> {
    let format = ctx.names.engine.format_of(name);
    if format.is_none() {
        ctx.issues.error(file, pointer, no_format(name));
    }
    format
}

/// One workspace declaration, parsed in the format of its file's name.
fn members(m: &w::Members, f: &EcoFile, p: String, ctx: &mut Ctx<'_>) -> Option<Members> {
    let format = format_of(&m.file, &f.file, ptr(&p, "file"), ctx)?;
    let (file, key) = (m.file.clone(), m.key.clone());
    Some(Members { file, format, key, exclude: m.exclude.is_some(), default: m.default.clone() })
}

/// One signal of a fact: a value or a dependency source, not both; `in` says where a source is read.
fn signal(s: &w::Signal, f: &EcoFile, p: String, ctx: &mut Ctx<'_>) -> Option<Ranked<Signal>> {
    let value = match (&s.value, &s.source) {
        (Some(v), None) => SignalValue::Value(v.clone()),
        (None, Some(n)) => SignalValue::Source(ctx.resolve::<SourceName>(n, &f.file, ptr(&p, "source"))?),
        _ => {
            ctx.issues.error(&f.file, p, "a signal gives value or source, not both");
            return None;
        }
    };
    if s.places.is_some() && s.source.is_none() {
        let why = "it says whose manifests source is read in: beside a value, write it in when, on what is looked for";
        ctx.issues.error(&f.file, ptr(&p, "in"), why);
    }
    let when = ctx.run(s.when.as_ref(), &f.file, ptr(&p, "when"), Site::Signal);
    let places = crate::model::values::Places::new(s.places.as_ref());
    let entry = Signal { value, when, places };
    Some(Ranked::of(f, s.rank, p, entry))
}

/// The format a dependency source's files are read in (03.59): the one of their names, the same for all; a text when
/// it reads no key.
fn source_format(d: &w::DepSource, file: &FileRef, p: &str, ctx: &mut Ctx<'_>) -> Option<DataFormat> {
    let keyed = d.read.iter().filter(|r| r.key.is_some()).count();
    if keyed == 0 {
        return Some(DataFormat::Text);
    }
    if keyed < d.read.len() {
        let why = "a source reads keys or a whole text, not both: write one source for each";
        ctx.issues.error(file, ptr(p, "read"), why);
        return None;
    }
    let mut found = Vec::new();
    for name in d.files.as_slice() {
        found.push((name.as_str(), format_of(name.as_str(), file, ptr(p, "files"), ctx)?));
    }
    let (first, format) = *found.first()?;
    if let Some((other, _)) = found.iter().find(|(_, f)| *f != format) {
        let why = format!("{first} and {other} are of two formats: write one source for each");
        ctx.issues.error(file, ptr(p, "files"), why);
        return None;
    }
    Some(format)
}

/// One dependency source: its read forms are code of the file's pack.
fn dep_source(d: &w::DepSource, f: &EcoFile, p: String, ctx: &mut Ctx<'_>) -> Option<Ranked<DepSource>> {
    let (owner, file) = (&Owner::Pack(f.pack.clone()), &f.file);
    let ecosystem = ctx.resolve::<EcosystemId>(&d.ecosystem, file, ptr(&p, "ecosystem"))?;
    let read = d
        .read
        .iter()
        .enumerate()
        .filter_map(|(j, r)| {
            let form = ctx.code_ref::<kind::Form>(&r.read_by, owner, file, format!("{p}/read/{j}/read_by"))?;
            let shape = ctx
                .code
                .get(&(crate::model::code::CodeKind::Form, form.name().clone()))
                .and_then(|c| c.shape)
                .unwrap_or(FormShape::List);
            Some(DepRead { key: r.key.clone(), form, shape, skip: r.skip.clone().unwrap_or_default() })
        })
        .collect();
    let entry = DepSource {
        name: d.name.as_deref().and_then(|n| SourceName::parse(n).ok()),
        ecosystem,
        names: None,
        files: d.files.clone().into_vec(),
        format: source_format(d, file, &p, ctx)?,
        read,
    };
    Some(Ranked::of(f, d.rank, p, entry))
}

/// A manager with what it declares of a project: its locks and its environment.
struct ReadManager {
    origin: Origin,
    file: FileRef,
    manager: Manager,
    locks: Vec<Lock>,
    environment: Option<EnvEntry>,
}

/// The managers the files declare, by name: a project pack's replaces a bundled one whole, its locks and its
/// environment with it; two of one origin are refused.
fn managers(files: &[EcoFile], ctx: &mut Ctx<'_>) -> BTreeMap<String, ReadManager> {
    let mut out: BTreeMap<String, ReadManager> = BTreeMap::new();
    for (f, (name, m)) in files.iter().flat_map(|f| f.wire.managers.iter().flatten().map(move |m| (f, m))) {
        let at = ptr("/managers", name);
        let Some(read) = manager(name, m, f, &at, ctx) else { continue };
        match out.get(name) {
            Some(first) if first.origin == f.origin => {
                let why = format!("the manager {name} is already declared in {} (03.75)", first.file);
                ctx.issues.error(&f.file, at, why);
            }
            Some(ReadManager { origin: Origin::Project, .. }) => {}
            _ => {
                out.insert(name.clone(), read);
            }
        }
    }
    out
}

/// One manager (03.75).
fn manager(name: &str, m: &w::Manager, f: &EcoFile, at: &str, ctx: &mut Ctx<'_>) -> Option<ReadManager> {
    let ecosystem = ctx.resolve::<EcosystemId>(&m.ecosystem, &f.file, ptr(at, "ecosystem"))?;
    let command = [&m.add, &m.requirements, &m.sync].iter().any(|c| c.is_some());
    if m.declare.is_some() && command {
        let says = "packages are declared by hand only where no command adds them (03.75)";
        ctx.issues.error(&f.file, ptr(at, "declare"), says);
    }
    let locks = locks(name, &ecosystem, m, f, at, ctx);
    let environment = m.environment.as_ref();
    let environment = environment.map(|e| environment_of(name, &ecosystem, e, f, &ptr(at, "environment"), ctx));
    let manager = Manager {
        ecosystem,
        says: m.says.clone(),
        add: m.add.clone(),
        requirements: m.requirements.clone(),
        sync: m.sync.clone(),
        declare: m.declare.clone(),
    };
    Some(ReadManager { origin: f.origin, file: f.file.clone(), manager, locks, environment })
}

/// A manager's locks (03.55), which derive from its `manifest`: each reader is a lock-reader code entry, resolved like
/// every code reference (02.44).
fn locks(
    manager: &str,
    ecosystem: &EcosystemId,
    m: &w::Manager,
    f: &EcoFile,
    at: &str,
    ctx: &mut Ctx<'_>,
) -> Vec<Lock> {
    let (manifest, locks) = match (&m.manifest, &m.locks) {
        (Some(manifest), Some(locks)) => (manifest, locks),
        (None, None) => return Vec::new(),
        (one, _) => {
            let field = if one.is_some() { "manifest" } else { "locks" };
            let why = "a manager's locks derive from its manifest: write both, or neither (03.55)";
            ctx.issues.error(&f.file, ptr(at, field), why);
            return Vec::new();
        }
    };
    let owner = Owner::Pack(f.pack.clone());
    each(Some(locks), &ptr(at, "locks"), |l, p| {
        let reader = match &l.read_by {
            Some(r) => Some(ctx.code_ref::<kind::LockReader>(r, &owner, &f.file, ptr(&p, "read_by"))?),
            None => None,
        };
        Some(Lock {
            ecosystem: ecosystem.clone(),
            manager: manager.to_owned(),
            file: l.file.clone(),
            creates: l.creates.is_some(),
            manifest: manifest.clone(),
            reader,
        })
    })
}

/// A manager's environment (03.66): `default` only ends its ways; a runtime is its launch's.
fn environment_of(
    manager: &str,
    ecosystem: &EcosystemId,
    e: &w::ManagerEnvironment,
    f: &EcoFile,
    p: &str,
    ctx: &mut Ctx<'_>,
) -> EnvEntry {
    let last = e.find.len().saturating_sub(1);
    if let Some(at) = e.find.iter().position(|w| *w == Way::Default).filter(|at| *at < last) {
        let why = "default is the last way: nothing after it is tried (03.66)";
        ctx.issues.error(&f.file, format!("{p}/find/{at}"), why);
    }
    if e.runtime.is_some() && e.launch.is_none() {
        ctx.issues.error(&f.file, ptr(p, "runtime"), "it is the runtime of launch, and there is none (06.21)");
    }
    EnvEntry {
        ecosystem: ecosystem.clone(),
        manager: manager.to_owned(),
        when: ctx.run(e.when.as_ref(), &f.file, ptr(p, "when"), Site::Environment),
        find: e.find.clone(),
        launch: e.launch.clone(),
        runtime: e.runtime.clone(),
    }
}

/// 03.8: a manager's name is a value of its ecosystem's manager fact.
fn check_manager(index: &EcosystemIndex, name: &str, m: &ReadManager, ctx: &mut Ctx<'_>) {
    let ecosystem = &m.manager.ecosystem;
    let fact = index.ecosystems.get(ecosystem).and_then(|e| e.manager.clone());
    let why = match fact.and_then(|f| index.facts.get(&f)) {
        Some(f) if f.values().contains(&name) => return,
        Some(f) => format!("the fact {} cannot take {name} (03.8)", f.name),
        None => format!("the ecosystem {ecosystem} names no manager fact"),
    };
    ctx.issues.error(&m.file, ptr("/managers", name), why);
}

/// One language: its file globs compile, its grammar is built in (03.41), its ecosystem and type tool
/// resolve.
fn language(l: &w::Language, f: &EcoFile, p: String, ctx: &mut Ctx<'_>) -> Option<Language> {
    let file = &f.file;
    let files =
        globs::names(&l.files).map_err(|e| ctx.issues.error(file, ptr(&ptr(&p, "files"), e.index), e.why)).ok()?;
    if let Some(g) = &l.grammar
        && !ctx.inventory.grammars().contains(g)
    {
        ctx.issues.error(file, ptr(&p, "grammar"), format!("this Forge is built with no grammar {g} (03.41)"));
    }
    let ecosystem = l.ecosystem.as_deref().and_then(|e| ctx.resolve(e, file, ptr(&p, "ecosystem")));
    let types = l.types.as_deref().and_then(|t| ctx.resolve::<ToolId>(t, file, ptr(&p, "types")));
    Some(Language {
        files,
        comments: l.comments.clone().unwrap_or_default(),
        grammar: l.grammar.clone(),
        parses: l.parses.clone().unwrap_or_default(),
        ecosystem,
        types,
    })
}
