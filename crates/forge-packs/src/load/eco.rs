//! `ecosystem.yaml`s: read whether their pack is active or not (02.39), merged, ranked (03.35), compiled.

use std::collections::{BTreeMap, BTreeSet};

use crate::ids::{EcosystemId, FactName, LanguageId, PackId, SourceName, ToolId};
use crate::issues::{FileRef, Origin, ptr};
use crate::load::cond::{self, At, FactInfo};
use crate::load::{Ctx, find_cycle, globs};
use crate::model::Owner;
use crate::model::code::{FormShape, kind};
use crate::model::condition::{EvalTime, Site};
use crate::model::ecosystem::{
    DepRead, DepSource, Ecosystem, EcosystemIndex, Fact, Language, Library, Lock, Publish, Signal, SignalValue, ToolRun,
};
use crate::model::values::Pattern;
use crate::wire::Kind;
use crate::wire::ecosystem as w;

use super::layout::Layout;

/// One read `ecosystem.yaml`.
pub(crate) struct EcoFile {
    pack: PackId,
    origin: Origin,
    file: FileRef,
    wire: w::EcosystemFile,
}

pub(crate) fn read(layout: &Layout, ctx: &mut Ctx<'_>) -> Vec<EcoFile> {
    let mut out = Vec::new();
    for (pack, dir) in &layout.packs {
        let Some(f) = &dir.ecosystem else { continue };
        if let Some(wire) =
            ctx.reader.read::<w::EcosystemFile>(Kind::Ecosystem, &f.file, f.content.as_bytes(), &mut ctx.issues)
        {
            out.push(EcoFile { pack: pack.clone(), origin: dir.origin, file: f.file.clone(), wire });
        }
    }
    out
}

/// Declared names: ecosystems (03.53), facts with their values and time (03.8, 03.31, 03.32), source names,
/// languages.
/// What the signals of a declared fact say about it.
#[derive(Default)]
struct FactSeen {
    /// The values it can take: its `otherwise`, then its signals' values.
    values: Vec<String>,
    /// Whether a signal reads the machine (an `env` or `local_file` atom).
    reads_machine: bool,
    /// The facts its signals name.
    names: Vec<FactName>,
}

pub(crate) fn names(files: &[EcoFile], ctx: &mut Ctx<'_>) {
    let mut seen_eco: BTreeMap<EcosystemId, FileRef> = BTreeMap::new();
    let mut seen_lang: BTreeMap<LanguageId, FileRef> = BTreeMap::new();
    let mut facts: BTreeMap<FactName, FactSeen> = BTreeMap::new();
    for f in files {
        for id in f.wire.ecosystems.iter().flat_map(|m| m.keys()) {
            let p = ptr("/ecosystems", id);
            match EcosystemId::parse(id) {
                Ok(e) => {
                    if let Some(prev) = seen_eco.insert(e.clone(), f.file.clone()) {
                        ctx.issues.error(
                            &f.file,
                            p,
                            format!("the ecosystem {e} is already declared in {prev} (03.53)"),
                        );
                    }
                }
                Err(e) => ctx.issues.error(&f.file, p, e.to_string()),
            }
        }
        for id in f.wire.languages.iter().flat_map(|m| m.keys()) {
            let p = ptr("/languages", id);
            match LanguageId::parse(id) {
                Ok(l) => {
                    if let Some(prev) = seen_lang.insert(l.clone(), f.file.clone()) {
                        ctx.issues.error(&f.file, p, format!("the language {l} is already declared in {prev}"));
                    }
                }
                Err(e) => ctx.issues.error(&f.file, p, e.to_string()),
            }
        }
        for (name, fact) in f.wire.facts.iter().flatten() {
            let p = ptr("/facts", name);
            match FactName::parse(name) {
                Ok(n) => match facts.entry(n) {
                    std::collections::btree_map::Entry::Occupied(e) => {
                        ctx.issues.error(&f.file, p, format!("the fact {} is already declared (03 facts)", e.key()));
                    }
                    std::collections::btree_map::Entry::Vacant(e) => {
                        e.insert(FactSeen { values: vec![fact.otherwise.clone()], ..FactSeen::default() });
                    }
                },
                Err(e) => ctx.issues.error(&f.file, p, e.to_string()),
            }
        }
        for d in f.wire.dependencies.iter().flatten() {
            if let Some(n) = d.name.as_deref().and_then(|n| SourceName::parse(n).ok()) {
                ctx.names.sources.insert(n);
            }
        }
    }
    // Signals: values and what they read.
    for f in files {
        for (name, signals) in f.wire.signals.iter().flatten() {
            let Ok(n) = FactName::parse(name) else {
                continue;
            };
            let Some(entry) = facts.get_mut(&n) else {
                ctx.issues.error(&f.file, ptr("/signals", name), format!("no fact {n} is declared (02.54)"));
                continue;
            };
            for s in signals {
                if let Some(v) = &s.value
                    && !entry.values.contains(v)
                {
                    entry.values.push(v.clone());
                }
                if let Some(when) = &s.when {
                    for (c, _) in when.walk() {
                        entry.reads_machine |= c.env.is_some() || c.local_file.is_some();
                        entry
                            .names
                            .extend(c.facts.iter().flat_map(|f| f.keys()).filter_map(|f| FactName::parse(f).ok()));
                    }
                }
            }
        }
    }
    // 03.31: no cycle between facts.
    let edges: BTreeMap<FactName, Vec<FactName>> = facts.iter().map(|(k, v)| (k.clone(), v.names.clone())).collect();
    let mut state = BTreeMap::new();
    for name in edges.keys() {
        if let Some(cycle) = find_cycle(name, &edges, &mut state, &mut Vec::new())
            && let Some(f) =
                files.iter().find(|f| f.wire.signals.as_ref().is_some_and(|s| s.contains_key(name.as_str())))
        {
            let path: Vec<String> = cycle.iter().map(ToString::to_string).collect();
            ctx.issues.error(
                &f.file,
                ptr("/signals", name),
                format!("the facts' signals form a cycle: {} (03.31)", path.join(" → ")),
            );
        }
    }
    // A machine fact: a signal reads the machine, or names a machine fact (fixed point).
    let mut machine: BTreeSet<FactName> =
        facts.iter().filter(|(_, v)| v.reads_machine).map(|(k, _)| k.clone()).collect();
    loop {
        let more: Vec<FactName> = facts
            .iter()
            .filter(|(k, v)| !machine.contains(*k) && v.names.iter().any(|d| machine.contains(d)))
            .map(|(k, _)| k.clone())
            .collect();
        if more.is_empty() {
            break;
        }
        machine.extend(more);
    }
    for (name, FactSeen { values, .. }) in facts {
        let time = if machine.contains(&name) { EvalTime::Run } else { EvalTime::Plan };
        ctx.names.facts.insert(name, FactInfo { values, time });
    }
    ctx.names.ecosystems = seen_eco.into_keys().collect();
    ctx.names.languages = seen_lang.into_keys().collect();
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
/// tool-run managers checked against their ecosystem's manager fact, and the per-ecosystem lists ranked.
pub(crate) fn compile(files: Vec<EcoFile>, ctx: &mut Ctx<'_>) -> EcosystemIndex {
    let mut index = EcosystemIndex::default();
    let mut signals: BTreeMap<FactName, Vec<Ranked<Signal>>> = BTreeMap::new();
    let (mut deps, mut locks, mut runs) = (Vec::new(), Vec::new(), Vec::new());
    for f in &files {
        for (id, e) in f.wire.ecosystems.iter().flatten() {
            if let Ok(eid) = EcosystemId::parse(id) {
                let eco = ecosystem(eid, e, f, ptr("/ecosystems", id), ctx);
                index.ecosystems.insert(eco.id.clone(), eco);
            }
        }
        for (name, fact) in f.wire.facts.iter().flatten() {
            if let Ok(n) = FactName::parse(name) {
                let time = ctx.names.facts.get(&n).map_or(EvalTime::Plan, |i| i.time);
                let entry = Fact {
                    name: n.clone(),
                    pack: f.pack.clone(),
                    description: fact.description.clone(),
                    otherwise: fact.otherwise.clone(),
                    time,
                    signals: Vec::new(),
                };
                index.facts.entry(n).or_insert(entry);
            }
        }
        for (name, list) in f.wire.signals.iter().flatten() {
            if let Ok(n) = FactName::parse(name) {
                let p = ptr("/signals", name);
                let list = list.iter().enumerate().filter_map(|(i, s)| signal(s, f, ptr(&p, i), ctx));
                signals.entry(n).or_default().extend(list);
            }
        }
        deps.extend(
            f.wire
                .dependencies
                .iter()
                .flatten()
                .enumerate()
                .filter_map(|(i, d)| dep_source(d, f, ptr("/dependencies", i), ctx)),
        );
        locks.extend(
            f.wire.locks.iter().flatten().enumerate().filter_map(|(i, l)| lock(l, f, &files, ptr("/locks", i), ctx)),
        );
        runs.extend(
            f.wire
                .tool_runs
                .iter()
                .flatten()
                .enumerate()
                .filter_map(|(i, r)| tool_run(r, f, ptr("/tool_runs", i), ctx)),
        );
        if let Some(ws) = &f.wire.workspaces {
            index.workspace_packages.extend(ws.packages.iter().flatten().cloned());
            index.workspace_skip.extend(ws.skip.iter().flatten().cloned());
            index.workspace_members.extend(ws.members.iter().flatten().cloned());
        }
        let file = &f.file;
        index.libraries.extend(
            f.wire
                .libraries
                .iter()
                .flatten()
                .enumerate()
                .filter_map(|(i, l)| library(l, file, ptr("/libraries", i), ctx)),
        );
        index.publish.extend(
            f.wire
                .publish
                .iter()
                .flatten()
                .enumerate()
                .filter_map(|(i, pb)| publish(pb, file, ptr("/publish", i), ctx)),
        );
        for (id, l) in f.wire.languages.iter().flatten() {
            if let Some(lang) =
                LanguageId::parse(id).ok().and_then(|lid| language(lid, l, f, ptr("/languages", id), ctx))
            {
                index.languages.insert(lang.id.clone(), lang);
            }
        }
    }
    for (name, list) in signals {
        let ordered = ranked(list, &format!("signals of {name}"), ctx);
        if let Some(fact) = index.facts.get_mut(&name) {
            fact.signals = ordered;
        }
    }
    check_managers(&index, &runs, ctx);
    index.dependencies = per_ecosystem(deps, |d: &DepSource| d.ecosystem.clone(), "dependency sources", ctx);
    index.locks = per_ecosystem(locks, |l: &Lock| l.ecosystem.clone(), "locks", ctx);
    index.tool_runs = per_ecosystem(runs, |r: &ToolRun| r.ecosystem.clone(), "tool runs", ctx);
    index
}

/// One ecosystem: its code (names, modules, prepare, write_deps) and its manager fact resolve.
fn ecosystem(id: EcosystemId, e: &w::Ecosystem, f: &EcoFile, p: String, ctx: &mut Ctx<'_>) -> Ecosystem {
    let (owner, file) = (&Owner::Pack(f.pack.clone()), &f.file);
    let names = e.names.as_deref().and_then(|n| ctx.code_ref::<kind::Names>(n, owner, file, ptr(&p, "names")));
    let modules = e.modules.as_deref().and_then(|n| ctx.code_ref::<kind::Modules>(n, owner, file, ptr(&p, "modules")));
    let prepare = e
        .environment
        .as_ref()
        .and_then(|env| env.base.prepare.as_deref())
        .and_then(|n| ctx.code_ref::<kind::Prepare>(n, owner, file, format!("{p}/environment/base/prepare")));
    let write_deps =
        e.write_deps.as_deref().and_then(|n| ctx.code_ref::<kind::WriteDeps>(n, owner, file, ptr(&p, "write_deps")));
    let manager = e.manager.as_deref().and_then(|m| ctx.resolve(m, file, ptr(&p, "manager")));
    Ecosystem {
        label: e.label.clone().unwrap_or_else(|| id.to_string()),
        id,
        pack: f.pack.clone(),
        description: e.description.clone(),
        names,
        modules,
        import_names: e.import_names.clone().unwrap_or_default().into_iter().collect(),
        manager,
        installed: e.installed.clone(),
        environment: e.environment.clone(),
        install: e.install.clone().unwrap_or_default(),
        prepare,
        write_deps,
    }
}

/// One signal of a fact: a value or a dependency source, not both.
fn signal(s: &w::Signal, f: &EcoFile, p: String, ctx: &mut Ctx<'_>) -> Option<Ranked<Signal>> {
    let value = match (&s.value, &s.source) {
        (Some(v), None) => SignalValue::Value(v.clone()),
        (None, Some(n)) => SignalValue::Source(ctx.resolve::<SourceName>(n, &f.file, ptr(&p, "source"))?),
        _ => {
            ctx.issues.error(&f.file, p, "a signal gives value or source, not both");
            return None;
        }
    };
    let when = ctx.run(s.when.as_ref(), &f.file, ptr(&p, "when"), Site::Signal);
    let places = crate::model::values::Places::new(s.places.as_ref());
    let entry = Signal { rank: s.rank, value, when, places, file: f.file.clone() };
    Some(Ranked::of(f, s.rank, p, entry))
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
            let form = ctx.code_ref::<kind::Form>(&r.form, owner, file, format!("{p}/read/{j}/form"))?;
            let shape = ctx
                .code
                .get(&(crate::model::code::CodeKind::Form, form.name().clone()))
                .and_then(|c| c.shape)
                .unwrap_or(FormShape::List);
            Some(DepRead { key: r.key.clone(), form, shape, skip: r.skip.clone().unwrap_or_default() })
        })
        .collect();
    let entry = DepSource {
        rank: d.rank,
        name: d.name.as_deref().and_then(|n| SourceName::parse(n).ok()),
        ecosystem,
        files: d.files.clone().into_vec(),
        format: d.format,
        strict: d.strict == Some(true),
        replaces: d.replaces == Some(true),
        read,
    };
    Some(Ranked::of(f, d.rank, p, entry))
}

/// One lock (03.55): its reader is a lock-reader of the lock's ecosystem's pack (or one it composes); a project
/// pack's, of its own.
fn lock(l: &w::Lock, f: &EcoFile, files: &[EcoFile], p: String, ctx: &mut Ctx<'_>) -> Option<Ranked<Lock>> {
    let ecosystem = ctx.resolve::<EcosystemId>(&l.ecosystem, &f.file, ptr(&p, "ecosystem"))?;
    let declaring = files
        .iter()
        .find(|g| g.wire.ecosystems.as_ref().is_some_and(|m| m.contains_key(ecosystem.as_str())))
        .filter(|_| f.origin != Origin::Project)
        .unwrap_or(f);
    let owner = Owner::Pack(declaring.pack.clone());
    let reader = ctx.code_ref::<kind::LockReader>(&l.reader, &owner, &f.file, ptr(&p, "reader"))?;
    Some(Ranked::of(f, l.rank, p, Lock { rank: l.rank, ecosystem, lock: l.lock.clone(), reader }))
}

/// One tool run; its manager is checked once every ecosystem is known ([`check_managers`]).
fn tool_run(r: &w::ToolRun, f: &EcoFile, p: String, ctx: &mut Ctx<'_>) -> Option<Ranked<ToolRun>> {
    let ecosystem = ctx.resolve::<EcosystemId>(&r.ecosystem, &f.file, ptr(&p, "ecosystem"))?;
    let entry =
        ToolRun { rank: r.rank, ecosystem, manager: r.manager.clone(), run: r.run.clone(), runtime: r.runtime.clone() };
    Some(Ranked::of(f, r.rank, p, entry))
}

/// 03.8: a tool run's `manager` is a value of its ecosystem's manager fact.
fn check_managers(index: &EcosystemIndex, runs: &[Ranked<ToolRun>], ctx: &mut Ctx<'_>) {
    for run in runs {
        let Some(value) = &run.entry.manager else {
            continue;
        };
        let (eco, pointer) = (&run.entry.ecosystem, ptr(&run.pointer, "manager"));
        let fact = index.ecosystems.get(eco).and_then(|e| e.manager.clone());
        match fact.and_then(|f| index.facts.get(&f)) {
            Some(f) if f.values().contains(&value.as_str()) => {}
            Some(f) => ctx.issues.error(&run.file, pointer, format!("the fact {} cannot take {value} (03.8)", f.name)),
            None => ctx.issues.error(&run.file, pointer, format!("the ecosystem {eco} names no manager fact")),
        }
    }
}

/// One library: its `when` reads its file by default.
fn library(l: &w::Library, file: &FileRef, p: String, ctx: &mut Ctx<'_>) -> Option<Library> {
    let ecosystem = ctx.resolve::<EcosystemId>(&l.ecosystem, file, ptr(&p, "ecosystem"))?;
    let at = At { file, pointer: ptr(&p, "when"), site: Site::Library, default_file: Some(&l.file) };
    let when = cond::plan(Some(&l.when), &at, &ctx.names, &mut ctx.issues);
    Some(Library { ecosystem, file: l.file.clone(), when })
}

/// One publish entry: its CI globs and pattern compile.
fn publish(pb: &w::Publish, file: &FileRef, p: String, ctx: &mut Ctx<'_>) -> Option<Publish> {
    let ecosystem = ctx.resolve::<EcosystemId>(&pb.ecosystem, file, ptr(&p, "ecosystem"))?;
    let ci = globs::files(&pb.ci).map_err(|e| ctx.issues.error(file, ptr(&p, "ci"), e)).ok();
    let matches = Pattern::new(&pb.matches).map_err(|e| ctx.issues.error(file, ptr(&p, "matches"), e)).ok();
    Some(Publish { ecosystem, ci: ci?, matches: matches?, files: pb.files.clone().unwrap_or_default() })
}

/// One language: its file globs compile, its grammar is built in (03.41), its ecosystem and type tool
/// resolve.
fn language(id: LanguageId, l: &w::Language, f: &EcoFile, p: String, ctx: &mut Ctx<'_>) -> Option<Language> {
    let file = &f.file;
    let files = globs::names(&l.files).map_err(|e| ctx.issues.error(file, ptr(&p, "files"), e)).ok()?;
    if let Some(g) = &l.grammar
        && !ctx.inventory.grammars().contains(g)
    {
        ctx.issues.error(file, ptr(&p, "grammar"), format!("this Forge is built with no grammar {g} (03.41)"));
    }
    let ecosystem = l.ecosystem.as_deref().and_then(|e| ctx.resolve(e, file, ptr(&p, "ecosystem")));
    let types = l.types.as_ref().and_then(|t| {
        let tool = ctx.resolve::<ToolId>(&t.tool, file, format!("{p}/types/tool"))?;
        Some((tool, t.edits.clone()))
    });
    Some(Language {
        id,
        pack: f.pack.clone(),
        description: l.description.clone(),
        files,
        grammar: l.grammar.clone(),
        parses: l.parses.clone().unwrap_or_default(),
        example: l.example.clone(),
        ecosystem,
        types,
    })
}
