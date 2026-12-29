//! `ecosystem.yaml`s: read whether their pack is active or not (02.39), merged, ranked (03.35), compiled.

pub(crate) mod declared;
mod managers;
mod reads;

use std::collections::BTreeMap;

use crate::ids::{CodeName, CommandId, EcosystemId, FactName, IdError, LanguageId, PackId, SourceName, ToolId};
use crate::issues::{FileRef, Origin, ptr};
use crate::load::{Ctx, globs};
use crate::model::Owner;
use crate::model::code::{CodeRef, kind};
use crate::model::condition::{EvalTime, Site};
use crate::model::ecosystem::{
    DepSource, Ecosystem, EcosystemIndex, Fact, Language, Listing, Lock, MemberList, Members, Notation, Signal,
    TestDeclaration, TestManifest,
};
use crate::model::environment::{PackageManifest, Way, WrittenManifest};
use crate::model::steps::Step;
use crate::model::support::{AskedRun, CONFIG_DIR, CommandModel};
use crate::model::values::{DataFormat, file_or_folder};
use crate::wire::Kind;
use crate::wire::ecosystem as w;

use super::layout::{Layout, PackDir};
use super::support::check_kept_by;
use managers::{check_manager, managers};
use reads::{format_of, package_reads, read_format};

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
pub(crate) fn compile(
    files: Vec<EcoFile>,
    commands: &BTreeMap<CommandId, CommandModel>,
    ctx: &mut Ctx<'_>,
) -> EcosystemIndex {
    let mut index = EcosystemIndex::default();
    let packages = |pack: &PackId| {
        let of = files.iter().find(|f| f.pack == *pack)?.wire.workspaces.as_ref()?.units.as_ref()?;
        (!of.is_empty()).then(|| of.clone())
    };
    let mut signals: BTreeMap<FactName, Vec<Ranked<Signal>>> = BTreeMap::new();
    let (mut deps, mut locks) = (Vec::new(), Vec::new());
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
            let list = each(Some(list), &ptr("/signals", name), |s, p| Some(signal(s, f, p, ctx)));
            signals.entry(n).or_default().extend(list);
        }
        deps.extend(each(wire.dependencies.as_ref(), "/dependencies", |d, p| dep_source(d, f, p, ctx)));
        if let Some(ws) = &wire.workspaces {
            let unit = |name: &String, at: String| {
                file_or_folder(name.clone()).map_err(|why| ctx.issues.error(&f.file, at, why)).ok()
            };
            index.workspace_packages.extend(each(ws.units.as_ref(), "/workspaces/units", unit));
            index.workspace_skip.extend(ws.skip.iter().flatten().cloned());
            let of = std::iter::once(f.pack.clone()).chain(f.pack.ancestors()).find_map(|p| packages(&p));
            let of = of.unwrap_or_default();
            index
                .workspace_members
                .extend(each(ws.members.as_ref(), "/workspaces/members", |m, p| members(m, &of, f, p, ctx)));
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
    for (name, m) in managers(&files, commands, ctx) {
        check_manager(&index, &name, &m, ctx);
        locks.extend(m.locks);
        index.environments.extend(m.environment);
        index.managers.insert(name, m.manager);
    }
    for d in &mut deps {
        let ecosystem = index.ecosystems.get(&d.entry.ecosystem);
        d.entry.notation = ecosystem.map(|e| e.notation.clone()).unwrap_or_default();
    }
    index.dependencies = per_ecosystem(deps, |d: &DepSource| d.ecosystem.clone(), "dependency sources", ctx);
    // stable: a manager's locks stay as its file orders them
    locks.sort_by_cached_key(|l| (l.ecosystem.clone(), detected(&index, l), l.manager.clone()));
    index.locks = locks;
    index
}

/// 03.55: how early the manager of `lock` is detected: the place of the first signal giving it among those of its
/// ecosystem's manager fact; after them all when none gives it.
fn detected(index: &EcosystemIndex, lock: &Lock) -> usize {
    let fact = index.ecosystems.get(&lock.ecosystem).and_then(|e| index.facts.get(e.manager.as_ref()?));
    fact.and_then(|f| f.signals.iter().position(|s| s.value == lock.manager)).unwrap_or(usize::MAX)
}

/// The entries of a map section whose names parse, with their names (a name that does not was reported by
/// [`declared::names`]).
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

/// The kind `K` of an ecosystem's code (03.53), when it has it.
fn part<K: kind::Kind>(e: &w::Ecosystem, f: &EcoFile, p: &str, ctx: &mut Ctx<'_>) -> Option<CodeRef<K>> {
    let name = e.code.as_deref()?;
    let entry = (K::KIND, CodeName::parse(name).ok()?);
    ctx.code.contains_key(&entry).then(|| ctx.code_ref(name, &Owner::Pack(f.pack.clone()), &f.file, ptr(p, "code")))?
}

/// One ecosystem: its code, its manager fact and its installed manifest's format resolve; its lookup is its own.
fn ecosystem(id: EcosystemId, e: &w::Ecosystem, f: &EcoFile, p: String, ctx: &mut Ctx<'_>) -> Ecosystem {
    let file = &f.file;
    let environment = e.environment.as_ref();
    if let Some(i) = environment.and_then(|env| env.find.iter().position(|w| *w == Way::Default)) {
        let why = "this is the ecosystem's own lookup: only a manager's find names it (03.66)";
        ctx.issues.error(file, format!("{p}/environment/find/{i}"), why);
    }
    let commands = environment.into_iter().flat_map(|env| &env.find).enumerate();
    commands.for_each(|(i, way)| check_way(way, file, format!("{p}/environment/find/{i}"), ctx));
    let (mut package_manifest, mut listed) = (None, None);
    let at = format!("{p}/environment/package_manifest");
    match environment.and_then(|env| env.package_manifest.as_ref()) {
        None => {}
        Some(WrittenManifest::OfPackage(name)) => {
            let format = ctx.format(name, file, at);
            package_manifest = format.map(|format| PackageManifest { file: name.clone(), format });
        }
        Some(WrittenManifest::Listed(l)) => {
            let format = read_format(Some(&l.read), l.files.as_slice(), file, (&at, "files"), ctx);
            let read = package_reads(Some(&l.read), f, &at, ctx);
            listed = format.map(|format| Listing { files: l.files.clone().into_vec(), format, read });
        }
    }
    if let Some(install) = &e.test_install {
        ctx.asks(install, file, ptr(&p, "test_install"));
    }
    let test_manifest = e.test_manifest.as_ref().and_then(|m| {
        let format = match &m.add {
            TestDeclaration::Line(_) => DataFormat::Text,
            TestDeclaration::Keys(_) => ctx.format(&m.file, file, format!("{p}/test_manifest/file"))?,
        };
        Some(TestManifest { file: m.file.clone(), format, start: m.start.clone(), add: m.add.clone() })
    });
    for (i, _) in e.ranges.iter().flatten().enumerate().filter(|(_, step)| matches!(step, Step::Capture(_))) {
        let why = "a range is one text, and `capture` makes a list of it: rewrite it with `replace` (03.78)";
        ctx.issues.error(file, ptr(&ptr(&p, "ranges"), i), why);
    }
    let read = Ecosystem {
        id,
        pack: f.pack.clone(),
        notation: Notation {
            names: part::<kind::Names>(e, f, &p, ctx),
            versions: part::<kind::Versions>(e, f, &p, ctx),
            ranges: e.ranges.clone().unwrap_or_default(),
        },
        modules: part::<kind::Modules>(e, f, &p, ctx),
        probe: part::<kind::Probe>(e, f, &p, ctx),
        prepare: part::<kind::Prepare>(e, f, &p, ctx),
        test_manifest,
        import_names: e.import_names.clone().unwrap_or_default().into_iter().collect(),
        manager: e.manager.as_deref().and_then(|m| ctx.resolve(m, file, ptr(&p, "manager"))),
        create: e.create.clone(),
        package_manifest,
        listed,
        environment: e.environment.clone(),
        test_install: e.test_install.clone(),
    };
    if read.notation.versions.is_some() && e.ranges.is_some() {
        let why = "the ecosystem's `versions` code reads its ranges: there is nothing to make npm's (03.78)";
        ctx.issues.error(file, ptr(&p, "ranges"), why);
    }
    let kinds = [
        read.notation.names.is_some(),
        read.notation.versions.is_some(),
        read.modules.is_some(),
        read.probe.is_some(),
        read.prepare.is_some(),
    ];
    if let Some(name) = e.code.as_deref().filter(|_| !kinds.contains(&true)) {
        ctx.issues.error(file, ptr(&p, "code"), format!("no code entry {name} is declared for an ecosystem (02.43)"));
    }
    read
}

/// One workspace declaration, parsed in the format of its file's name; `of`: the manifests of the packages it lists.
fn members(m: &w::Members, of: &[String], f: &EcoFile, p: String, ctx: &mut Ctx<'_>) -> Option<Members> {
    let files = m.files.clone().into_vec();
    let mut refuse = |at: &str, why: &str| ctx.issues.error(&f.file, format!("{p}{at}"), why);
    let (format, list) = match (&m.key, m.lines.as_slice()) {
        (Some(key), []) => {
            if m.within.is_some() {
                refuse("/within", "it keeps the lines `lines` reads, and there are none");
            }
            (format_of(&files, &f.file, (&p, "files"), ctx)?, MemberList::Key(key.clone()))
        }
        (None, lines @ [_, ..]) => {
            if !lines.iter().all(|form| form.groups().any(|g| g == "path")) {
                refuse("/lines", "nothing names the member: its group is `path`");
            }
            (DataFormat::Text, MemberList::Lines { within: m.within.clone(), lines: lines.to_vec() })
        }
        _ => {
            refuse("", "the members are at a `key` or on `lines`: one of them says where");
            return None;
        }
    };
    Some(Members { files, format, list, exclude: m.exclude.is_some(), default: m.default.clone(), of: of.to_vec() })
}

/// One signal of a fact.
fn signal(s: &w::Signal, f: &EcoFile, p: String, ctx: &mut Ctx<'_>) -> Ranked<Signal> {
    let when = ctx.run(Some(&s.when), &f.file, ptr(&p, "when"), Site::Signal);
    Ranked::of(f, s.rank, p, Signal { value: s.value.clone(), when })
}

/// 03.68: what a way asks is a command: a tool resolves in the environment that is looked for.
fn check_way(way: &Way, file: &FileRef, at: String, ctx: &mut Ctx<'_>) {
    let Way::Asked(asked) = way else { return };
    check_kept_by(asked, &[CONFIG_DIR], (file, &at), ctx);
    if let AskedRun::Operation(_) = asked.run {
        let why = "the environment is found before any tool is: write the words of the command (03.68)";
        ctx.issues.error(file, ptr(&at, "run"), why);
    }
}

/// One dependency source.
fn dep_source(d: &w::DepSource, f: &EcoFile, p: String, ctx: &mut Ctx<'_>) -> Option<Ranked<DepSource>> {
    let file = &f.file;
    let ecosystem = ctx.resolve::<EcosystemId>(&d.ecosystem, file, ptr(&p, "ecosystem"))?;
    let entry = DepSource {
        name: d.name.as_deref().and_then(|n| SourceName::parse(n).ok()),
        ecosystem,
        notation: Notation::default(),
        files: d.files.clone().into_vec(),
        read: package_reads(Some(&d.read), f, &p, ctx),
        format: read_format(Some(&d.read), d.files.as_slice(), file, (&p, "files"), ctx)?,
    };
    Some(Ranked::of(f, d.rank, p, entry))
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
        ids: l.ids.clone().unwrap_or_default(),
        comments: l.comments.clone().unwrap_or_default(),
        grammar: l.grammar.clone(),
        parses: l.parses.clone().unwrap_or_default(),
        ecosystem,
        types,
    })
}
