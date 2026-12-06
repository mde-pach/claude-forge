//! `ecosystem.yaml`s: read whether their pack is active or not (02.39), merged, ranked (03.35), compiled.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::ids::{EcosystemId, FactName, LanguageId, PackId, SourceName};
use crate::issues::{FileRef, Origin, ptr};
use crate::load::cond::{self, At, FactInfo};
use crate::load::{Ctx, find_cycle, globs};
use crate::model::code::{EntryKind, FormShape, kind};
use crate::model::condition::{EvalTime, Site};
use crate::model::ecosystem::{
    DepRead, DepSource, Ecosystem, EcosystemIndex, Fact, Language, Library, Lock, ManifestFormat, Precedence, Publish,
    Signal, SignalValue, Strictness, ToolRun,
};
use crate::model::values::Pattern;
use crate::model::{Owner, Section};
use crate::wire::Kind;
use crate::wire::ecosystem as w;

use super::layout::Layout;

/// One read `ecosystem.yaml`.
pub(crate) struct EcoFile {
    pack: PackId,
    origin: Origin,
    file: FileRef,
    wire: w::EcosystemFile,
    raw: Value,
}

pub(crate) fn read(layout: &Layout, ctx: &mut Ctx<'_>) -> Vec<EcoFile> {
    let mut out = Vec::new();
    for (pack, dir) in &layout.packs {
        let Some(f) = &dir.ecosystem else { continue };
        if let Some((wire, raw)) =
            ctx.reader.read_raw::<w::EcosystemFile>(Kind::Ecosystem, &f.file, f.content.as_bytes(), &mut ctx.issues)
        {
            out.push(EcoFile { pack: pack.clone(), origin: dir.origin, file: f.file.clone(), wire, raw });
        }
    }
    out
}

/// Declared names: ecosystems (03.53), facts with their values and time (03.8, 03.31, 03.32), source names,
/// languages.
pub(crate) fn names(files: &[EcoFile], ctx: &mut Ctx<'_>) {
    let mut seen_eco: BTreeMap<EcosystemId, FileRef> = BTreeMap::new();
    let mut seen_lang: BTreeMap<LanguageId, FileRef> = BTreeMap::new();
    let mut facts: BTreeMap<FactName, (Vec<String>, bool, Vec<FactName>)> = BTreeMap::new();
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
                        e.insert((vec![fact.otherwise.clone()], false, Vec::new()));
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
                    && !entry.0.contains(v)
                {
                    entry.0.push(v.clone());
                }
                if let Some(when) = &s.when {
                    entry.1 |= cond::has_run_atom(when);
                    entry.2.extend(cond::facts_named(when).iter().filter_map(|f| FactName::parse(f).ok()));
                }
            }
        }
    }
    // 03.31: no cycle between facts.
    let edges: BTreeMap<FactName, Vec<FactName>> = facts.iter().map(|(k, v)| (k.clone(), v.2.clone())).collect();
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
    let mut machine: BTreeSet<FactName> = facts.iter().filter(|(_, v)| v.1).map(|(k, _)| k.clone()).collect();
    loop {
        let more: Vec<FactName> = facts
            .iter()
            .filter(|(k, v)| !machine.contains(*k) && v.2.iter().any(|d| machine.contains(d)))
            .map(|(k, _)| k.clone())
            .collect();
        if more.is_empty() {
            break;
        }
        machine.extend(more);
    }
    for (name, (values, _, _)) in facts {
        let time = if machine.contains(&name) { EvalTime::Run } else { EvalTime::Plan };
        ctx.names.facts.insert(name, FactInfo { values, time });
    }
    ctx.names.ecosystems = seen_eco.into_keys().collect();
    ctx.names.languages = seen_lang.into_keys().collect();
}

/// A ranked entry with its origin, file and pointer.
type RankedEntry<T> = (u32, Origin, FileRef, String, T);

/// Orders ranked entries (03.35): one per rank, a project pack's replacing a bundled one of its rank.
fn ranked<T>(mut list: Vec<(u32, Origin, FileRef, String, T)>, what: &str, ctx: &mut Ctx<'_>) -> Vec<T> {
    list.sort_by_key(|e| (e.0, e.1));
    let mut out: BTreeMap<u32, (Origin, T)> = BTreeMap::new();
    for (rank, origin, file, pointer, t) in list {
        match out.get(&rank) {
            Some((Origin::Bundled, _)) if origin == Origin::Project => {
                out.insert(rank, (origin, t));
            }
            Some(_) => {
                ctx.issues.error(&file, ptr(&pointer, "rank"), format!("two {what} have the rank {rank} (03.35)"))
            }
            None => {
                out.insert(rank, (origin, t));
            }
        }
    }
    out.into_values().map(|(_, t)| t).collect()
}

fn places(p: Option<&Vec<crate::wire::condition::Place>>) -> crate::model::values::Places {
    use crate::model::values::Place;
    crate::model::values::Places::new(
        p.map(|v| {
            v.iter()
                .map(|p| match p {
                    crate::wire::condition::Place::Unit => Place::Unit,
                    crate::wire::condition::Place::Project => Place::Project,
                })
                .collect()
        })
        .unwrap_or_default(),
    )
}

/// [`ranked`] within each ecosystem, then all by rank.
fn per_ecosystem<T>(
    list: Vec<RankedEntry<T>>,
    eco: impl Fn(&T) -> EcosystemId,
    what: &str,
    ctx: &mut Ctx<'_>,
) -> Vec<T> {
    let mut groups: BTreeMap<EcosystemId, Vec<RankedEntry<T>>> = BTreeMap::new();
    for e in list {
        groups.entry(eco(&e.4)).or_default().push(e);
    }
    let mut out: Vec<(u32, T)> = Vec::new();
    for (id, group) in groups {
        let ranks: Vec<u32> = {
            let mut r: Vec<u32> = group.iter().map(|e| e.0).collect();
            r.sort_unstable();
            r.dedup();
            r
        };
        let kept = ranked(group, &format!("{what} of {id}"), ctx);
        // `ranked` keeps one entry per rank, in rank order.
        out.extend(ranks.into_iter().zip(kept));
    }
    out.sort_by_key(|(r, _)| *r);
    out.into_iter().map(|(_, t)| t).collect()
}

fn section(raw: &Value, pointer: &str) -> Section {
    Section::new(raw.pointer(pointer).cloned().unwrap_or(Value::Null))
}

fn format(f: w::ManifestFormat) -> ManifestFormat {
    match f {
        w::ManifestFormat::Toml => ManifestFormat::Toml,
        w::ManifestFormat::Json => ManifestFormat::Json,
        w::ManifestFormat::Text => ManifestFormat::Text,
    }
}

pub(crate) fn compile(files: Vec<EcoFile>, ctx: &mut Ctx<'_>) -> EcosystemIndex {
    let mut index = EcosystemIndex::default();
    let mut signals: BTreeMap<FactName, Vec<RankedEntry<Signal>>> = BTreeMap::new();
    let mut deps = Vec::new();
    let mut locks = Vec::new();
    let mut runs = Vec::new();
    // A tool run's `manager` is a value of its ecosystem's manager fact, checked once every ecosystem is known.
    let mut managers: Vec<(FileRef, String, EcosystemId, String)> = Vec::new();
    for f in &files {
        let owner = Owner::Pack(f.pack.clone());
        let file = &f.file;
        for (id, e) in f.wire.ecosystems.iter().flatten() {
            let Ok(eid) = EcosystemId::parse(id) else {
                continue;
            };
            let p = ptr("/ecosystems", id);
            let names = e.names.as_deref().and_then(|n| ctx.code_ref::<kind::Names>(n, &owner, file, ptr(&p, "names")));
            let modules =
                e.modules.as_deref().and_then(|n| ctx.code_ref::<kind::Modules>(n, &owner, file, ptr(&p, "modules")));
            let prepare =
                e.environment.as_ref().and_then(|env| env.base.prepare.as_deref()).and_then(|n| {
                    ctx.code_ref::<kind::Prepare>(n, &owner, file, format!("{p}/environment/base/prepare"))
                });
            let write_deps = e
                .write_deps
                .as_deref()
                .and_then(|n| ctx.code_ref::<kind::WriteDeps>(n, &owner, file, ptr(&p, "write_deps")));
            let manager = e.manager.as_deref().and_then(|m| fact(m, file, ptr(&p, "manager"), ctx));
            index.ecosystems.insert(
                eid.clone(),
                Ecosystem {
                    label: e.label.clone().unwrap_or_else(|| eid.to_string()),
                    id: eid,
                    pack: f.pack.clone(),
                    description: e.description.clone(),
                    names,
                    modules,
                    import_names: e.import_names.clone().unwrap_or_default().into_iter().collect(),
                    manager,
                    spec: section(&f.raw, &p),
                    prepare,
                    write_deps,
                },
            );
        }
        for (name, fact) in f.wire.facts.iter().flatten() {
            let Ok(n) = FactName::parse(name) else {
                continue;
            };
            let time = ctx.names.facts.get(&n).map_or(EvalTime::Plan, |i| i.time);
            index.facts.entry(n.clone()).or_insert(Fact {
                name: n,
                pack: f.pack.clone(),
                description: fact.description.clone(),
                otherwise: fact.otherwise.clone(),
                time,
                signals: Vec::new(),
            });
        }
        for (name, list) in f.wire.signals.iter().flatten() {
            let Ok(n) = FactName::parse(name) else {
                continue;
            };
            for (i, s) in list.iter().enumerate() {
                let p = ptr(&ptr("/signals", name), i);
                let value = match (&s.value, s.pinned) {
                    (Some(v), None) => SignalValue::Value(v.clone()),
                    (None, Some(_)) => SignalValue::Pinned,
                    _ => {
                        ctx.issues.error(file, p, "a signal gives value or pinned: true, not both");
                        continue;
                    }
                };
                let at = At { file, pointer: ptr(&p, "when"), site: Site::Signal, default_file: None };
                let when = cond::run(s.when.as_ref(), &at, &ctx.names, &mut ctx.issues);
                signals.entry(n.clone()).or_default().push((
                    s.rank,
                    f.origin,
                    file.clone(),
                    p,
                    Signal { rank: s.rank, value, when, places: places(s.places.as_ref()), file: file.clone() },
                ));
            }
        }
        for (i, d) in f.wire.dependencies.iter().flatten().enumerate() {
            let p = ptr("/dependencies", i);
            let Some(eco) = ecosystem(&d.ecosystem, file, ptr(&p, "ecosystem"), ctx) else {
                continue;
            };
            let mut read = Vec::new();
            for (j, r) in d.read.iter().enumerate() {
                let rp = ptr(&ptr(&p, "read"), j);
                let Some(form) = ctx.code_ref::<kind::Form>(&r.form, &owner, file, ptr(&rp, "form")) else {
                    continue;
                };
                let shape =
                    match ctx.code.get(&(crate::model::code::CodeKind::Form, form.name().clone())).map(|c| c.kind) {
                        Some(EntryKind::Form(s)) => s,
                        _ => FormShape::List,
                    };
                read.push(DepRead { key: r.key.clone(), form, shape, skip: r.skip.clone().unwrap_or_default() });
            }
            let dep = DepSource {
                rank: d.rank,
                name: d.name.as_deref().and_then(|n| SourceName::parse(n).ok()),
                ecosystem: eco,
                files: d.files.clone().into_vec(),
                format: format(d.format),
                strict: if d.strict == Some(true) { Strictness::Strict } else { Strictness::Lenient },
                precedence: if d.replaces == Some(true) { Precedence::Replaces } else { Precedence::First },
                read,
            };
            deps.push((d.rank, f.origin, file.clone(), p, dep));
        }
        for (i, l) in f.wire.locks.iter().flatten().enumerate() {
            let p = ptr("/locks", i);
            let Some(eco) = ecosystem(&l.ecosystem, file, ptr(&p, "ecosystem"), ctx) else {
                continue;
            };
            // 03.55: the reader is a lock-reader of the lock's ecosystem's pack (or one it composes).
            let eco_owner = files
                .iter()
                .find(|g| g.wire.ecosystems.as_ref().is_some_and(|m| m.contains_key(eco.as_str())))
                .map_or_else(|| owner.clone(), |g| Owner::Pack(g.pack.clone()));
            let owner = if f.origin == Origin::Project { owner.clone() } else { eco_owner };
            let Some(reader) = ctx.code_ref::<kind::LockReader>(&l.reader, &owner, file, ptr(&p, "reader")) else {
                continue;
            };
            locks.push((
                l.rank,
                f.origin,
                file.clone(),
                p,
                Lock { rank: l.rank, ecosystem: eco, lock: l.lock.clone(), reader },
            ));
        }
        for (i, r) in f.wire.tool_runs.iter().flatten().enumerate() {
            let p = ptr("/tool_runs", i);
            let Some(eco) = ecosystem(&r.ecosystem, file, ptr(&p, "ecosystem"), ctx) else {
                continue;
            };
            if let Some(m) = &r.manager {
                managers.push((file.clone(), ptr(&p, "manager"), eco.clone(), m.clone()));
            }
            let spec = section(&f.raw, &p);
            runs.push((
                r.rank,
                f.origin,
                file.clone(),
                p,
                ToolRun { rank: r.rank, ecosystem: eco, spec, run: r.run.clone().unwrap_or_default() },
            ));
        }
        if let Some(ws) = &f.wire.workspaces {
            index.workspace_packages.extend(ws.packages.iter().flatten().cloned());
            index.workspace_skip.extend(ws.skip.iter().flatten().cloned());
            for (i, _) in ws.members.iter().flatten().enumerate() {
                index.workspace_members.push(section(&f.raw, &format!("/workspaces/members/{i}")));
            }
        }
        for (i, l) in f.wire.libraries.iter().flatten().enumerate() {
            let p = ptr("/libraries", i);
            let Some(eco) = ecosystem(&l.ecosystem, file, ptr(&p, "ecosystem"), ctx) else {
                continue;
            };
            let at = At { file, pointer: ptr(&p, "when"), site: Site::Library, default_file: Some(&l.file) };
            let when = cond::plan(Some(&l.when), &at, &ctx.names, &mut ctx.issues);
            index.libraries.push(Library { ecosystem: eco, file: l.file.clone(), when });
        }
        for (i, pb) in f.wire.publish.iter().flatten().enumerate() {
            let p = ptr("/publish", i);
            let Some(eco) = ecosystem(&pb.ecosystem, file, ptr(&p, "ecosystem"), ctx) else {
                continue;
            };
            let ci = globs::files(&pb.ci).map_err(|e| ctx.issues.error(file, ptr(&p, "ci"), e)).ok();
            let matches = Pattern::new(&pb.matches).map_err(|e| ctx.issues.error(file, ptr(&p, "matches"), e)).ok();
            if let (Some(ci), Some(matches)) = (ci, matches) {
                index.publish.push(Publish {
                    ecosystem: eco,
                    ci,
                    matches,
                    files: pb.files.clone().unwrap_or_default(),
                });
            }
        }
        for (id, l) in f.wire.languages.iter().flatten() {
            let Ok(lid) = LanguageId::parse(id) else {
                continue;
            };
            let p = ptr("/languages", id);
            let Ok(files_globs) = globs::files(&l.files).map_err(|e| ctx.issues.error(file, ptr(&p, "files"), e))
            else {
                continue;
            };
            if let Some(g) = &l.grammar
                && !ctx.inventory.grammars().contains(g)
            {
                ctx.issues.error(file, ptr(&p, "grammar"), format!("this Forge is built with no grammar {g} (03.41)"));
            }
            let ecosystem = l.ecosystem.as_deref().and_then(|e| ecosystem(e, file, ptr(&p, "ecosystem"), ctx));
            let types = l.types.as_ref().and_then(|t| {
                let tool = ctx.tool(&t.tool, file, format!("{p}/types/tool"))?;
                Some((tool, t.edits.clone()))
            });
            index.languages.insert(
                lid.clone(),
                Language {
                    id: lid,
                    pack: f.pack.clone(),
                    description: l.description.clone(),
                    files: files_globs,
                    grammar: l.grammar.clone(),
                    parses: l.parses.clone().unwrap_or_default(),
                    example: l.example.clone(),
                    ecosystem,
                    modules: section(&f.raw, &format!("{p}/modules")),
                    types,
                },
            );
        }
    }
    for (name, list) in signals {
        let ordered = ranked(list, &format!("signals of {name}"), ctx);
        if let Some(fact) = index.facts.get_mut(&name) {
            fact.signals = ordered;
        }
    }
    for (file, pointer, eco, value) in managers {
        let fact = index.ecosystems.get(&eco).and_then(|e| e.manager.clone());
        match fact.and_then(|f| index.facts.get(&f)) {
            Some(f) if f.values().contains(&value.as_str()) => {}
            Some(f) => ctx.issues.error(&file, pointer, format!("the fact {} cannot take {value} (03.8)", f.name)),
            None => ctx.issues.error(&file, pointer, format!("the ecosystem {eco} names no manager fact")),
        }
    }
    // Ranks order entries of one ecosystem: entries of two ecosystems never compete.
    index.dependencies = per_ecosystem(deps, |d: &DepSource| d.ecosystem.clone(), "dependency sources", ctx);
    index.locks = per_ecosystem(locks, |l: &Lock| l.ecosystem.clone(), "locks", ctx);
    index.tool_runs = per_ecosystem(runs, |r: &ToolRun| r.ecosystem.clone(), "tool runs", ctx);
    index
}

fn ecosystem(s: &str, file: &FileRef, pointer: String, ctx: &mut Ctx<'_>) -> Option<EcosystemId> {
    let at = At { file, pointer, site: Site::Signal, default_file: None };
    cond::ecosystem(s, &at, &ctx.names, &mut ctx.issues)
}

pub(crate) fn fact(s: &str, file: &FileRef, pointer: String, ctx: &mut Ctx<'_>) -> Option<FactName> {
    match FactName::parse(s) {
        Ok(f) if ctx.names.facts.contains_key(&f) => Some(f),
        Ok(f) => {
            ctx.issues.error(file, pointer, format!("no fact {f} is declared (02.54)"));
            None
        }
        Err(e) => {
            ctx.issues.error(file, pointer, e.to_string());
            None
        }
    }
}
