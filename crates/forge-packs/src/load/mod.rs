//! The loader: inputs → [`Catalog`], in one pass that collects every issue (02.51).
//!
//! Order: layout (which file is which) → `pack.yaml`s → code entries → every other file parsed → the names
//! conditions may reference → packs compiled → ecosystems → roles, tools, commands → data → rules, policies,
//! capabilities, setups → cross-item checks (replaces, cycles, data consumers) → content lints (warnings).

mod checks;
pub(crate) mod cond;
mod eco;
pub(crate) mod globs;
mod items;
mod layout;
mod support;

use std::collections::{BTreeMap, BTreeSet};

use crate::catalog::Catalog;
use crate::ids::{CodeName, DataName, PackId, RoleName, ToolId};
use crate::issues::{FileRef, Issues, Origin, ptr};
use crate::model::code::{CodeEntry, CodeKind, CodeRef, EntryKind, FormShape, Inventory, kind};
use crate::model::condition::Site;
use crate::model::items::{Activation, Norm, Pack, Shape, ToolOff};
use crate::model::support::Data;
use crate::model::{Owner, Provenance};
use crate::source::{BundledChecks, Inputs, TreeFile};
use crate::wire::{self, Kind, Reader};

use cond::{At, Names};
use layout::{ItemKind, Layout, PackDir};

/// An item file found in the layout, before it is read.
#[derive(Debug, Clone)]
pub(crate) struct Found {
    /// The id as a path (`python/no-raw-sql`, `my-rule`).
    pub(crate) id: String,
    pub(crate) owner: Owner,
    pub(crate) file: TreeFile,
    /// The pack file a project-layer file replaced.
    pub(crate) overrides: Option<FileRef>,
}

impl Found {
    pub(crate) fn provenance(&self) -> Provenance {
        Provenance {
            file: self.file.file.clone(),
            owner: self.owner.clone(),
            overrides: self.overrides.clone(),
            hash: layout::hash(&self.file),
        }
    }
}

/// What every compile step shares.
pub(crate) struct Ctx<'a> {
    pub(crate) issues: Issues,
    pub(crate) reader: Reader,
    pub(crate) inventory: &'a dyn Inventory,
    pub(crate) names: Names,
    /// Each pack's composed packs, itself included (02.21, 02.44).
    pub(crate) composes: BTreeMap<PackId, BTreeSet<PackId>>,
    /// Project packs: they reference bundled code freely (03.54).
    pub(crate) project_packs: BTreeSet<PackId>,
    pub(crate) code: BTreeMap<(CodeKind, CodeName), CodeEntry>,
    /// Data names some consumer reads (02.38).
    pub(crate) data_consumed: BTreeSet<DataName>,
    /// The data `files_via` names: their `related` entries are checked once read (04.129).
    pub(crate) related_data: BTreeSet<DataName>,
    /// Every data name loaded, with its merged entries by key.
    pub(crate) data: BTreeMap<DataName, BTreeMap<String, serde_json::Value>>,
    pub(crate) tool_ids: BTreeSet<ToolId>,
    pub(crate) role_names: BTreeMap<RoleName, ()>,
    /// Code entries' raw `data`, `roles` and `tools`, checked once every name is known (02.45).
    pending_code: BTreeMap<(CodeKind, CodeName), PendingCode>,
    /// The ast-grep rules to compile (04.22), all at once once the items are read.
    pub(crate) ast_grep_checks: Vec<AstGrepCheck>,
    /// Whether bundled files skip the checks that only find load issues ([`BundledChecks::Trusted`]).
    trust_bundled: bool,
}

/// An ast-grep enforcement's rule object, to be compiled for its grammar (04.22).
pub(crate) struct AstGrepCheck {
    pub(crate) file: FileRef,
    pub(crate) pointer: String,
    pub(crate) grammar: String,
    pub(crate) rule: serde_json::Value,
}

/// Compiles every collected ast-grep rule on every core; one that does not compile is a load issue (04.22).
fn check_ast_grep(ctx: &mut Ctx<'_>) {
    let mut checks = std::mem::take(&mut ctx.ast_grep_checks);
    if ctx.trust_bundled {
        checks.retain(|c| c.file.origin() != Origin::Bundled);
    }
    let inventory = ctx.inventory;
    let results = forge_core::parallel::map(&checks, |c| inventory.check_ast_grep(&c.grammar, &c.rule));
    for (c, result) in checks.iter().zip(results) {
        if let Err(m) = result {
            ctx.issues.error(&c.file, c.pointer.clone(), format!("the ast-grep rule does not compile: {m} (04.22)"));
        }
    }
}

impl Ctx<'_> {
    /// Resolves a code reference of kind `K` from an item of `owner` (02.43, 02.44).
    pub(crate) fn code_ref<K: kind::Kind>(
        &mut self,
        name: &str,
        owner: &Owner,
        file: &FileRef,
        pointer: String,
    ) -> Option<CodeRef<K>> {
        let n = match CodeName::parse(name) {
            Ok(n) => n,
            Err(e) => {
                self.issues.error(file, pointer, e.to_string());
                return None;
            }
        };
        let Some(entry) = self.code.get(&(K::KIND, n.clone())) else {
            self.issues.error(file, pointer, format!("no {} code entry {n} is declared (02.43)", K::KIND));
            return None;
        };
        if let Owner::Pack(p) = owner {
            let free = self.project_packs.contains(p);
            if !free && !self.composes.get(p).is_some_and(|s| s.contains(&entry.pack)) {
                self.issues.error(
                    file,
                    pointer,
                    format!(
                        "the {} code {n} is declared by {}, which {p} does not compose (02.44)",
                        K::KIND,
                        entry.pack
                    ),
                );
                return None;
            }
        }
        Some(CodeRef::new(n, entry.pack.clone()))
    }

    pub(crate) fn tool(&mut self, s: &str, file: &FileRef, pointer: String) -> Option<ToolId> {
        match ToolId::parse(s) {
            Ok(t) if self.tool_ids.contains(&t) => Some(t),
            Ok(t) => {
                self.issues.error(file, pointer, format!("no tool {t} is loaded (02.54)"));
                None
            }
            Err(e) => {
                self.issues.error(file, pointer, e.to_string());
                None
            }
        }
    }

    pub(crate) fn data_name(&mut self, s: &str, file: &FileRef, pointer: String) -> Option<DataName> {
        match DataName::parse(s) {
            Ok(d) if self.data.contains_key(&d) => {
                self.data_consumed.insert(d.clone());
                Some(d)
            }
            Ok(d) => {
                self.issues.error(file, pointer, format!("no data {d} is loaded (02.54)"));
                None
            }
            Err(e) => {
                self.issues.error(file, pointer, e.to_string());
                None
            }
        }
    }

    /// A data entry named `<data>.<key>`: the data is loaded and has the key; it counts as read (02.38).
    pub(crate) fn data_entry(&mut self, s: &str, file: &FileRef, pointer: String) -> Option<(DataName, String)> {
        let Some((name, key)) = s.split_once('.') else {
            self.issues.error(file, pointer, format!("{s:?} is not <data>.<key>"));
            return None;
        };
        let name = self.data_name(name, file, pointer.clone())?;
        if !self.data.get(&name).is_some_and(|entries| entries.contains_key(key)) {
            self.issues.error(file, pointer, format!("the data {name} has no key {key} (02.54)"));
            return None;
        }
        Some((name, key.to_owned()))
    }

    pub(crate) fn at<'f>(&self, file: &'f FileRef, pointer: String, site: Site) -> At<'f> {
        At { file, pointer, site, default_file: None }
    }
}

pub(crate) fn load(inputs: &Inputs, inventory: &dyn Inventory) -> Result<Catalog, Issues> {
    let mut issues = Issues::default();
    let layout = Layout::read(inputs, &mut issues);
    // Every YAML file is parsed at once, on every core; the reads below take the parsed values.
    let mut reader = Reader::default();
    reader.trust_bundled = inputs.bundled_checks == BundledChecks::Trusted;
    let texts: Vec<_> = inputs.bundled.yaml_texts().chain(inputs.project.yaml_texts()).collect();
    reader.prepare(&texts);
    let mut ctx = Ctx {
        issues,
        reader,
        inventory,
        names: Names::default(),
        composes: BTreeMap::new(),
        project_packs: layout
            .packs
            .iter()
            .filter(|(_, d)| d.origin == Origin::Project)
            .map(|(id, _)| id.clone())
            .collect(),
        code: BTreeMap::new(),
        data_consumed: BTreeSet::new(),
        data: BTreeMap::new(),
        related_data: BTreeSet::new(),
        tool_ids: BTreeSet::new(),
        role_names: BTreeMap::new(),
        pending_code: BTreeMap::new(),
        ast_grep_checks: Vec::new(),
        trust_bundled: inputs.bundled_checks == BundledChecks::Trusted,
    };

    // pack.yaml files.
    let mut pack_wire: BTreeMap<PackId, wire::pack::PackFile> = BTreeMap::new();
    for (id, dir) in &layout.packs {
        if let Some(w) = ctx.reader.read::<wire::pack::PackFile>(
            Kind::Pack,
            &dir.pack.file,
            dir.pack.content.as_bytes(),
            &mut ctx.issues,
        ) {
            pack_wire.insert(id.clone(), w);
        }
    }
    ctx.names.packs = layout.packs.keys().cloned().collect();
    check_host_pairs(&layout, &mut ctx.issues);
    code_entries(&layout, &pack_wire, &mut ctx);
    ctx.composes = composes(&pack_wire);

    // Every other file, found and read.
    let mut gather_issues = Issues::default();
    let rules_found = gather(&layout, ItemKind::Rule, &mut gather_issues);
    let policies_found = gather(&layout, ItemKind::Policy, &mut gather_issues);
    let capabilities_found = gather(&layout, ItemKind::Capability, &mut gather_issues);
    let setups_found = gather_setups(&layout, &mut gather_issues);
    ctx.issues.extend(gather_issues);
    check_id_collisions(&layout, [&rules_found, &policies_found, &capabilities_found], &setups_found, &mut ctx.issues);

    // Names.
    let roles = support::gather_roles(&layout, &mut ctx);
    ctx.names.roles = roles.iter().map(|(n, _)| n.clone()).collect();
    ctx.role_names = ctx.names.roles.iter().map(|n| (n.clone(), ())).collect();
    for f in rules_found.iter().chain(&policies_found) {
        if let Ok(id) = crate::ids::RuleId::parse(&f.id) {
            ctx.names.rules.insert(id);
        }
    }
    let rule_ids: BTreeSet<&str> = rules_found.iter().map(|f| f.id.as_str()).collect();
    for f in &policies_found {
        if rule_ids.contains(f.id.as_str()) {
            ctx.issues.error(&f.file.file, "", format!("a rule and a policy are both named {} (02.5)", f.id));
        }
    }
    let eco_wire = eco::read(&layout, &mut ctx);
    eco::names(&eco_wire, &mut ctx);
    let tools_found = support::gather_tools(&layout, &mut ctx);
    ctx.tool_ids = tools_found.keys().cloned().collect();
    let (data, data_files) = read_data(&layout, &mut ctx);
    ctx.data.clone_from(&data);

    // Compile.
    let mut packs = compile_packs(&layout, pack_wire, &mut ctx);
    check_code_entries(&mut ctx);
    let ecosystems = eco::compile(eco_wire, &mut ctx);
    let roles = support::compile_roles(roles, &mut ctx);
    let tools = support::compile_tools(tools_found, &mut ctx);
    let commands = support::compile_commands(&layout, &mut ctx);
    let grammars = ecosystems.languages.iter().map(|(id, l)| (id.clone(), l.grammar.clone())).collect();
    let catalog_items = items::compile(
        items::Gathered {
            rules: rules_found,
            policies: policies_found,
            capabilities: capabilities_found,
            setups: setups_found,
        },
        &tools,
        &packs,
        grammars,
        &mut ctx,
    );
    check_ast_grep(&mut ctx);
    check_data(&data, &data_files, &mut ctx);
    for pack in packs.values_mut() {
        pack.children = Vec::new();
    }
    let ids: Vec<PackId> = packs.keys().cloned().collect();
    for id in ids {
        if let Some(parent) = id.parent()
            && let Some(p) = packs.get_mut(&parent)
        {
            p.children.push(id.clone());
        }
    }

    let mut issues = std::mem::take(&mut ctx.issues);
    issues.settle();
    if issues.has_errors() {
        return Err(issues);
    }
    let code = std::mem::take(&mut ctx.code);
    let data = data.into_iter().map(|(name, entries)| (name.clone(), Data { name, entries })).collect();
    Ok(Catalog {
        packs,
        rules: catalog_items.rules,
        policies: catalog_items.policies,
        capabilities: catalog_items.capabilities,
        setups: catalog_items.setups,
        roles,
        tools,
        commands,
        ecosystems,
        data,
        code,
        warnings: issues,
    })
}

/// 02.69: no pack id is also a rule, policy, capability or setup id (decision keys stay unambiguous).
fn check_id_collisions(layout: &Layout, items: [&Vec<Found>; 3], setups: &[FoundSetup], issues: &mut Issues) {
    let found = items.into_iter().flatten().chain(setups.iter().map(|s| &s.found));
    for f in found {
        if layout.packs.keys().any(|p| p.as_str() == f.id) {
            issues.error(&f.file.file, "", format!("{} is both a pack id and an item id (02.69)", f.id));
        }
    }
}

/// 02.15: no two packs nest the same two names in opposite orders.
fn check_host_pairs(layout: &Layout, issues: &mut Issues) {
    let mut pairs: BTreeMap<(String, String), PackId> = BTreeMap::new();
    for id in layout.packs.keys() {
        let segs: Vec<&str> = id.segments().collect();
        if let Some((last, earlier)) = segs.split_last() {
            for a in earlier {
                pairs.entry(((*a).to_owned(), (*last).to_owned())).or_insert_with(|| id.clone());
            }
        }
    }
    for ((a, b), id) in &pairs {
        if let Some(other) = pairs.get(&(b.clone(), a.clone()))
            && let Some(dir) = layout.packs.get(id)
        {
            issues.error(&dir.pack.file, "", format!("{id} and {other} nest {a} and {b} in opposite orders (02.15)"));
        }
    }
}

fn entry_kind(k: wire::pack::CodeKind, shape: Option<wire::pack::FormShape>) -> Result<EntryKind, &'static str> {
    use wire::pack::CodeKind as W;
    let shape = shape.map(|s| match s {
        wire::pack::FormShape::List => FormShape::List,
        wire::pack::FormShape::Table => FormShape::Table,
        wire::pack::FormShape::Text => FormShape::Text,
        wire::pack::FormShape::Pin => FormShape::Pin,
    });
    match (k, shape) {
        (W::Form, Some(s)) => Ok(EntryKind::Form(s)),
        (W::Form, None) => Err("a form entry gives its shape"),
        (_, Some(_)) => Err("only a form entry has a shape"),
        (W::Check, None) => Ok(EntryKind::Check),
        (W::LockReader, None) => Ok(EntryKind::LockReader),
        (W::Names, None) => Ok(EntryKind::Names),
        (W::Modules, None) => Ok(EntryKind::Modules),
        (W::Prepare, None) => Ok(EntryKind::Prepare),
        (W::TypeService, None) => Ok(EntryKind::TypeService),
        (W::SetupAction, None) => Ok(EntryKind::SetupAction),
        (W::SandboxValue, None) => Ok(EntryKind::SandboxValue),
        (W::WriteDeps, None) => Ok(EntryKind::WriteDeps),
    }
}

/// Code entries: 02.40–02.42 and 02.47 (02.45 once every name is known).
fn code_entries(layout: &Layout, packs: &BTreeMap<PackId, wire::pack::PackFile>, ctx: &mut Ctx<'_>) {
    let compiled: BTreeSet<(CodeKind, String)> = ctx.inventory.code().into_iter().collect();
    for (id, w) in packs {
        let Some(dir) = layout.packs.get(id) else {
            continue;
        };
        let file = &dir.pack.file;
        let Some(list) = &w.code else { continue };
        if dir.origin == Origin::Project {
            ctx.issues.error(file, "/code", "a project pack declares no code: it references bundled code (02.42)");
            continue;
        }
        for (i, e) in list.iter().enumerate() {
            let pointer = ptr("/code", i);
            let kind = match entry_kind(e.kind, e.shape) {
                Ok(k) => k,
                Err(m) => {
                    ctx.issues.error(file, pointer, m);
                    continue;
                }
            };
            let Ok(name) = CodeName::parse(&e.name) else {
                continue;
            };
            let key = (kind.code_kind(), name.clone());
            if let Some(prev) = ctx.code.get(&key) {
                ctx.issues.error(
                    file,
                    ptr(&pointer, "name"),
                    format!("the {} code {name} is already declared by {} (02.41)", key.0, prev.pack),
                );
                continue;
            }
            if !compiled.contains(&(key.0, name.as_str().to_owned())) {
                ctx.issues.error(
                    file,
                    ptr(&pointer, "name"),
                    format!("this Forge has no {} extension named {name} (02.40)", key.0),
                );
            }
            ctx.code.insert(
                key,
                CodeEntry {
                    pack: id.clone(),
                    name,
                    kind,
                    description: e.description.clone(),
                    data: Vec::new(),
                    roles: Vec::new(),
                    tools: Vec::new(),
                },
            );
        }
    }
    let packs_root = FileRef::new(Origin::Bundled, "packs");
    for (k, name) in compiled {
        let declared = CodeName::parse(&name).is_ok_and(|n| ctx.code.contains_key(&(k, n)));
        if !declared {
            ctx.issues.error(
                &packs_root,
                "",
                format!("the {k} extension {name} is compiled into Forge but no bundled pack declares it (02.47)"),
            );
        }
    }
}

/// 02.45: a code entry's data, roles and tools exist; resolved onto the entry.
fn check_code_entries(ctx: &mut Ctx<'_>) {
    let keys: Vec<(CodeKind, CodeName)> = ctx.code.keys().cloned().collect();
    for key in keys {
        let Some(raw) = ctx.pending_code.remove(&key) else {
            continue;
        };
        let (file, pointer, data, roles, tools) = raw;
        let mut d = Vec::new();
        for (i, s) in data.iter().enumerate() {
            if let Some(n) = ctx.data_name(s, &file, ptr(&ptr(&pointer, "data"), i)) {
                d.push(n);
            }
        }
        let mut r = Vec::new();
        for (i, s) in roles.iter().enumerate() {
            match RoleName::parse(s) {
                Ok(n) if ctx.role_names.contains_key(&n) => r.push(n),
                Ok(n) => {
                    ctx.issues.error(&file, ptr(&ptr(&pointer, "roles"), i), format!("no role {n} is loaded (02.45)"))
                }
                Err(e) => ctx.issues.error(&file, ptr(&ptr(&pointer, "roles"), i), e.to_string()),
            }
        }
        let mut t = Vec::new();
        for (i, s) in tools.iter().enumerate() {
            if let Some(id) = ctx.tool(s, &file, ptr(&ptr(&pointer, "tools"), i)) {
                t.push(id);
            }
        }
        if let Some(entry) = ctx.code.get_mut(&key) {
            entry.data = d;
            entry.roles = r;
            entry.tools = t;
        }
    }
}

type PendingCode = (FileRef, String, Vec<String>, Vec<String>, Vec<String>);

/// Each pack's composed packs: itself, its parent chain, and the packs its own `when` names positively.
fn composes(packs: &BTreeMap<PackId, wire::pack::PackFile>) -> BTreeMap<PackId, BTreeSet<PackId>> {
    let mut out = BTreeMap::new();
    for (id, w) in packs {
        let mut set: BTreeSet<PackId> = std::iter::once(id.clone()).chain(id.ancestors()).collect();
        if let Some(when) = &w.when {
            for p in cond::positive_packs(when) {
                if let Ok(p) = PackId::parse(&p) {
                    set.extend(p.ancestors());
                    set.insert(p);
                }
            }
        }
        out.insert(id.clone(), set);
    }
    out
}

/// Compiles every pack: level (02.17–02.19), condition, norms, settings shape, tool_off, and when-cycles (02.14).
fn compile_packs(
    layout: &Layout,
    wire: BTreeMap<PackId, wire::pack::PackFile>,
    ctx: &mut Ctx<'_>,
) -> BTreeMap<PackId, Pack> {
    // Code lists for 02.45, kept until every name is known.
    for (id, w) in &wire {
        let Some(dir) = layout.packs.get(id) else {
            continue;
        };
        for (i, e) in w.code.iter().flatten().enumerate() {
            let Ok(kind) = entry_kind(e.kind, e.shape) else {
                continue;
            };
            let Ok(name) = CodeName::parse(&e.name) else {
                continue;
            };
            let key = (kind.code_kind(), name);
            if ctx.code.get(&key).is_some_and(|c| &c.pack == id) {
                let raw = (
                    dir.pack.file.clone(),
                    ptr("/code", i),
                    e.data.clone().unwrap_or_default(),
                    e.roles.clone().unwrap_or_default(),
                    e.tools.clone().unwrap_or_default(),
                );
                ctx.pending_code.insert(key, raw);
            }
        }
    }
    let levels: BTreeMap<PackId, wire::pack::Level> = wire
        .iter()
        .filter(|(id, _)| id.is_root())
        .map(|(id, w)| (id.clone(), w.level.unwrap_or(wire::pack::Level::Project)))
        .collect();
    let mut out = BTreeMap::new();
    let mut edges: BTreeMap<PackId, Vec<PackId>> = BTreeMap::new();
    for (id, w) in wire {
        let Some(dir) = layout.packs.get(&id) else {
            continue;
        };
        let file = dir.pack.file.clone();
        let root = id.segments().next().and_then(|s| PackId::parse(s).ok());
        if !id.is_root() && w.level.is_some() {
            ctx.issues.error(&file, "/level", "a child pack takes its root pack's level (02.17)");
        }
        let level = root.as_ref().and_then(|r| levels.get(r)).copied().unwrap_or(wire::pack::Level::Project);
        if !id.is_root() && root.as_ref().is_some_and(|r| !layout.packs.contains_key(r)) {
            ctx.issues.error(&file, "", "a child pack's root pack is not loaded");
        }
        if let Some(parent) = id.parent()
            && !layout.packs.contains_key(&parent)
        {
            ctx.issues.error(&file, "", format!("the parent pack {parent} is not loaded (02.35)"));
        }
        let activation = match level {
            wire::pack::Level::User => {
                if w.when.is_some() {
                    ctx.issues.error(&file, "/when", "a user-level pack has no when (02.18)");
                }
                user_level_holds(dir, &w, &file, &mut ctx.issues);
                Activation::User
            }
            wire::pack::Level::Project => {
                let at = ctx.at(&file, "/when".into(), Site::Pack);
                Activation::When(cond::plan(w.when.as_ref(), &at, &ctx.names, &mut ctx.issues))
            }
        };
        if let Some(when) = &w.when {
            let named: Vec<PackId> = all_packs_named(when).into_iter().filter_map(|p| PackId::parse(&p).ok()).collect();
            for p in &named {
                if p.is_within(&id) {
                    ctx.issues.error(
                        &file,
                        "/when",
                        format!("a pack's when cannot name itself or a pack of its own subtree ({p}) (02.14)"),
                    );
                }
            }
            edges.insert(id.clone(), named);
        }
        let norms = w
            .norms
            .iter()
            .flatten()
            .enumerate()
            .map(|(i, n)| {
                let at = ctx.at(&file, ptr(&ptr("/norms", i), "when"), Site::Norm);
                Norm { text: n.text.clone(), when: cond::plan(n.when.as_ref(), &at, &ctx.names, &mut ctx.issues) }
            })
            .collect();
        let settings = w
            .settings
            .as_ref()
            .and_then(|s| check_shape(s, "/settings", &file, &mut ctx.issues).then(|| Shape::new(s.clone())));
        let mut tool_off = Vec::new();
        for (i, t) in w.tool_off.iter().flatten().enumerate() {
            if let Some(tool) = ctx.tool(&t.tool, &file, ptr(&ptr("/tool_off", i), "tool")) {
                tool_off.push(ToolOff { tool, code: t.code.clone(), reason: t.reason.clone() });
            }
        }
        let code = ctx.code.values().filter(|c| c.pack == id).cloned().collect();
        let provenance = Provenance {
            file: file.clone(),
            owner: Owner::Pack(id.clone()),
            overrides: None,
            hash: layout::hash(&dir.pack),
        };
        let composes =
            ctx.composes.get(&id).map(|s| s.iter().filter(|p| **p != id).cloned().collect()).unwrap_or_default();
        out.insert(
            id.clone(),
            Pack {
                parent: id.parent(),
                id,
                provenance,
                description: w.description,
                activation,
                norms,
                code,
                settings,
                tool_off,
                children: Vec::new(),
                composes,
            },
        );
    }
    // 02.14: no cycle among packs' whens.
    let mut state: BTreeMap<PackId, u8> = BTreeMap::new();
    let ids: Vec<PackId> = edges.keys().cloned().collect();
    for id in ids {
        if let Some(cycle) = find_cycle(&id, &edges, &mut state, &mut Vec::new())
            && let Some(dir) = layout.packs.get(&id)
        {
            let path: Vec<String> = cycle.iter().map(ToString::to_string).collect();
            ctx.issues.error(
                &dir.pack.file,
                "/when",
                format!("the packs' whens form a cycle: {} (02.14)", path.join(" → ")),
            );
        }
    }
    out
}

/// 02.19: what a user-level pack may not hold, one issue per kind: a field at its pointer, a directory or file at
/// the pack.
fn user_level_holds(dir: &PackDir, w: &wire::pack::PackFile, file: &FileRef, issues: &mut Issues) {
    let held = [
        ("", "rules/", dir.items.get(&ItemKind::Rule).is_some_and(|m| !m.is_empty())),
        ("", "setups/", !dir.setups.is_empty()),
        ("", "roles/", dir.items.get(&ItemKind::Role).is_some_and(|m| !m.is_empty())),
        ("", "ecosystem.yaml", dir.ecosystem.is_some()),
        ("/norms", "norms", w.norms.is_some()),
    ];
    for (pointer, what, _) in held.into_iter().filter(|(_, _, holds)| *holds) {
        issues.error(file, pointer, format!("a user-level pack holds no {what} (02.19)"));
    }
}

fn all_packs_named(c: &wire::condition::Condition) -> Vec<String> {
    let mut out: Vec<String> = c.packs.iter().flatten().cloned().collect();
    for child in c.all.iter().flatten().chain(c.any.iter().flatten()).chain(c.not.as_deref()) {
        out.extend(all_packs_named(child));
    }
    out
}

/// Depth-first search for a cycle through `id`: 0 unseen, 1 on the stack, 2 done.
pub(crate) fn find_cycle<T: Ord + Clone>(
    id: &T,
    edges: &BTreeMap<T, Vec<T>>,
    state: &mut BTreeMap<T, u8>,
    stack: &mut Vec<T>,
) -> Option<Vec<T>> {
    match state.get(id).copied().unwrap_or(0) {
        2 => return None,
        1 => {
            let start = stack.iter().position(|x| x == id).unwrap_or(0);
            let mut cycle = stack[start..].to_vec();
            cycle.push(id.clone());
            return Some(cycle);
        }
        _ => {}
    }
    state.insert(id.clone(), 1);
    stack.push(id.clone());
    for next in edges.get(id).into_iter().flatten() {
        if let Some(c) = find_cycle(next, edges, state, stack) {
            return Some(c);
        }
    }
    stack.pop();
    state.insert(id.clone(), 2);
    None
}

/// 02.56: a settings Shape uses only the subset of spec 02.
fn check_shape(s: &serde_json::Value, pointer: &str, file: &FileRef, issues: &mut Issues) -> bool {
    const KEYS: &[&str] = &["type", "description", "enum", "properties", "items", "minLength"];
    const TYPES: &[&str] = &["object", "array", "string", "boolean", "integer"];
    let Some(map) = s.as_object() else {
        issues.error(file, pointer, "a Shape is a mapping");
        return false;
    };
    let mut ok = true;
    for (k, v) in map {
        let p = ptr(pointer, k);
        if !KEYS.contains(&k.as_str()) {
            issues.error(file, p, format!("{k} is outside the Shape subset (02.56)"));
            ok = false;
            continue;
        }
        match k.as_str() {
            "type" if !v.as_str().is_some_and(|t| TYPES.contains(&t)) => {
                issues.error(file, p, "type is object, array, string, boolean or integer (02.56)");
                ok = false;
            }
            "properties" => match v.as_object() {
                Some(props) => {
                    for (name, sub) in props {
                        ok &= check_shape(sub, &ptr(&p, name), file, issues);
                    }
                }
                None => {
                    issues.error(file, p, "properties is a mapping");
                    ok = false;
                }
            },
            "items" => ok &= check_shape(v, &p, file, issues),
            _ => {}
        }
    }
    // `type` is implied: an object with properties may say `type: object`, and a description (resolution 189).
    if map.contains_key("properties") {
        let other = |k: &str, v: &serde_json::Value| match k {
            "properties" | "description" => false,
            "type" => v.as_str() != Some("object"),
            _ => true,
        };
        if map.iter().any(|(k, v)| other(k, v)) {
            issues.error(
                file,
                pointer,
                "an object with properties takes no other key than type: object and description (02.56)",
            );
            ok = false;
        }
    }
    ok
}

/// Rules, policies and capabilities: pack files and the project layer (02.3, 02.24–02.28).
fn gather(layout: &Layout, kind: ItemKind, issues: &mut Issues) -> Vec<Found> {
    let mut by_id: BTreeMap<String, Found> = BTreeMap::new();
    for (pack, dir) in &layout.packs {
        for (stem, file) in dir.items.get(&kind).into_iter().flatten() {
            let id = format!("{pack}/{stem}");
            by_id.insert(
                id.clone(),
                Found { id, owner: Owner::Pack(pack.clone()), file: file.clone(), overrides: None },
            );
        }
    }
    for (id, file) in layout.layer.items.get(&kind).into_iter().flatten() {
        let Some(owner) = layer_owner(id, layout, &file.file, issues) else {
            continue;
        };
        let overrides = by_id.get(id).map(|f| f.file.file.clone());
        by_id.insert(id.clone(), Found { id: id.clone(), owner, file: file.clone(), overrides });
    }
    by_id.into_values().collect()
}

/// The owner of a project-layer item from its id path (02.24, 02.25).
fn layer_owner(id: &str, layout: &Layout, file: &FileRef, issues: &mut Issues) -> Option<Owner> {
    match id.rsplit_once('/') {
        Some((pack, _)) => match PackId::parse(pack) {
            Ok(p) if layout.packs.contains_key(&p) => Some(Owner::Pack(p)),
            _ => {
                issues.error(file, "", format!("{pack} names no loaded pack (02.25)"));
                None
            }
        },
        None => {
            if PackId::parse(id).is_ok_and(|p| layout.packs.contains_key(&p)) {
                issues.error(file, "", format!("a project-owned item cannot be named after the pack {id} (02.25)"));
                return None;
            }
            Some(Owner::Project)
        }
    }
}

/// A setup found in the layout, with its templates.
#[derive(Debug, Clone)]
pub(crate) struct FoundSetup {
    pub(crate) found: Found,
    pub(crate) templates: BTreeMap<String, crate::source::Content>,
}

fn gather_setups(layout: &Layout, issues: &mut Issues) -> Vec<FoundSetup> {
    let mut by_id: BTreeMap<String, FoundSetup> = BTreeMap::new();
    let add = |id: String,
               owner: Owner,
               dir: &layout::SetupDir,
               by_id: &mut BTreeMap<String, FoundSetup>,
               issues: &mut Issues| {
        if !dir.file.file.shown().ends_with("/setup.yaml") {
            issues.error(&dir.file.file, "", "this setup directory holds no setup.yaml (02.36)");
            return;
        }
        let overrides = by_id.get(&id).map(|f| f.found.file.file.clone());
        by_id.insert(
            id.clone(),
            FoundSetup {
                found: Found { id, owner, file: dir.file.clone(), overrides },
                templates: dir.templates.clone(),
            },
        );
    };
    for (pack, dir) in &layout.packs {
        for (name, s) in &dir.setups {
            add(format!("{pack}/{name}"), Owner::Pack(pack.clone()), s, &mut by_id, issues);
        }
    }
    for (id, s) in &layout.layer.setups {
        if let Some(owner) = layer_owner(id, layout, &s.file.file, issues) {
            add(id.clone(), owner, s, &mut by_id, issues);
        }
    }
    by_id.into_values().collect()
}

type DataFiles = BTreeMap<DataName, Vec<(FileRef, serde_json::Value)>>;

/// 02.37, 02.31: data files merged by top-level key.
fn read_data(
    layout: &Layout,
    ctx: &mut Ctx<'_>,
) -> (BTreeMap<DataName, BTreeMap<String, serde_json::Value>>, DataFiles) {
    let mut merged: BTreeMap<DataName, BTreeMap<String, (serde_json::Value, FileRef)>> = BTreeMap::new();
    let mut files: DataFiles = BTreeMap::new();
    let mut read = |stem: &str,
                    file: &TreeFile,
                    ctx: &mut Ctx<'_>|
     -> Option<(DataName, serde_json::Map<String, serde_json::Value>)> {
        let name = DataName::parse(stem).map_err(|e| ctx.issues.error(&file.file, "", e.to_string())).ok()?;
        let value = ctx.reader.yaml_of(&file.file, file.content.as_bytes(), &mut ctx.issues)?;
        match value {
            serde_json::Value::Object(map) => {
                files
                    .entry(name.clone())
                    .or_default()
                    .push((file.file.clone(), serde_json::Value::Object(map.clone())));
                Some((name, map))
            }
            _ => {
                ctx.issues.error(&file.file, "", "a data file is a mapping of entries (02 data/<name>.yaml)");
                None
            }
        }
    };
    for dir in layout.packs.values() {
        for (stem, file) in dir.items.get(&ItemKind::Data).into_iter().flatten() {
            let Some((name, map)) = read(stem, file, ctx) else {
                continue;
            };
            let slot = merged.entry(name.clone()).or_default();
            for (k, v) in map {
                if let Some((_, prev)) = slot.get(&k) {
                    ctx.issues.error(
                        &file.file,
                        ptr("", &k),
                        format!("the data {name} key {k} is already defined in {prev} (02.37)"),
                    );
                    continue;
                }
                slot.insert(k, (v, file.file.clone()));
            }
        }
    }
    for (stem, file) in layout.layer.items.get(&ItemKind::Data).into_iter().flatten() {
        let Some((name, map)) = read(stem, file, ctx) else {
            continue;
        };
        let slot = merged.entry(name).or_default();
        for (k, v) in map {
            slot.insert(k, (v, file.file.clone()));
        }
    }
    let out = merged.into_iter().map(|(n, m)| (n, m.into_iter().map(|(k, (v, _))| (k, v)).collect())).collect();
    (out, files)
}

/// 02.38: every data name has a consumer, and each file matches the consumer's schema.
fn check_data(data: &BTreeMap<DataName, BTreeMap<String, serde_json::Value>>, files: &DataFiles, ctx: &mut Ctx<'_>) {
    // The engine data (03.56): read by the engine, each in its own type.
    let engine: BTreeMap<DataName, serde_json::Value> = wire::data::engine_data()
        .into_iter()
        .filter_map(|(n, schema)| Some((DataName::parse(n).ok()?, schema)))
        .collect();
    ctx.data_consumed.extend(engine.keys().cloned());
    for name in data.keys() {
        let list = files.get(name).map(Vec::as_slice).unwrap_or_default();
        if !ctx.data_consumed.contains(name) {
            for (file, _) in list {
                ctx.issues.error(
                    file,
                    "",
                    format!("no code entry, rule enforcement or tool reader reads the data {name} (02.38)"),
                );
            }
            continue;
        }
        if ctx.related_data.contains(name) {
            for (file, value) in list {
                let Some(rules) = value.get(items::RELATED_KEY) else {
                    continue;
                };
                if let Err(e) = serde_json::from_value::<Vec<wire::rule::RelatedRule>>(rules.clone()) {
                    ctx.issues.error(file, ptr("", items::RELATED_KEY), format!("{e} (04.129)"));
                }
            }
        }
        let Some(schema) = engine.get(name).cloned().or_else(|| ctx.inventory.data_schema(name)) else {
            continue;
        };
        let Ok(validator) = jsonschema::validator_for(&schema) else {
            continue;
        };
        for (file, value) in list {
            for (at, message) in wire::schema_errors(&validator, value) {
                ctx.issues.error(file, at, message);
            }
        }
    }
}
