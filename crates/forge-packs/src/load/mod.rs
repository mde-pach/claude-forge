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

use rayon::prelude::*;

use crate::catalog::Catalog;
use crate::ids::{CodeName, DataName, PackId, RoleName, ToolId};
use crate::issues::{FileRef, Issues, Origin, ptr};
use crate::model::code::{Builtin, BuiltinRef, CodeEntry, CodeKind, CodeRef, Inventory, kind};
use crate::model::condition::{Condition, Plan, Run, Site};
use crate::model::data::EngineData;
use crate::model::items::{Activation, Level, Norm, Pack, Shape, ToolOff};
use crate::model::support::Data;
use crate::model::{Owner, Provenance};
use crate::source::{BundledChecks, Inputs, TreeFile};
use crate::wire::{self, Kind, Reader};

use cond::{At, Names};
use layout::{ItemKind, Layout, PackDir};

/// An item file found in the layout, before it is read.
#[derive(Debug, Clone)]
pub(crate) struct Found {
    /// The id as a path (`python/no-raw-sql`, `my-rule`), or the stem of a kind with one namespace (`ruff`).
    pub(crate) id: String,
    pub(crate) owner: Owner,
    pub(crate) file: TreeFile,
    /// The file of the same id this one replaced whole (02.24, 02.29, 06.3, 06.8).
    pub(crate) replaced: Option<TreeFile>,
    /// A setup's templates, by path in its directory.
    pub(crate) templates: BTreeMap<String, crate::source::Content>,
}

impl Found {
    pub(crate) fn provenance(&self) -> Provenance {
        Provenance {
            file: self.file.file.clone(),
            owner: self.owner.clone(),
            overrides: self.replaced.as_ref().map(|f| f.file.clone()),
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
    /// The engine data, read into its types (03.56).
    pub(crate) engine: EngineData,
    /// Code entries' raw `data`, `roles` and `tools`, checked once every name is known (02.45).
    pending_code: BTreeMap<(CodeKind, CodeName), PendingCode>,
    /// The ast-grep rules to compile (04.22), all at once once the items are read.
    pub(crate) ast_grep_checks: Vec<AstGrepCheck>,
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
    if ctx.reader.trusts_bundled() {
        checks.retain(|c| c.file.origin() != Origin::Bundled);
    }
    let inventory = ctx.inventory;
    let results: Vec<_> = checks.par_iter().map(|c| inventory.check_ast_grep(&c.grammar, &c.rule)).collect();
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

    /// The built-in `name` that is a function (`function`) or a decider; `None`: no such built-in is registered.
    pub(crate) fn builtin(&self, name: &str, function: bool) -> Option<BuiltinRef> {
        self.inventory
            .builtins()
            .into_iter()
            .find(|(n, b)| n == name && matches!(b, Builtin::Function { .. }) == function)
            .map(|(n, b)| BuiltinRef::new(&n, b))
    }

    /// The name `s` written at `pointer`, when it names something loaded (02.54).
    pub(crate) fn resolve<T: cond::Named>(&mut self, s: &str, file: &FileRef, pointer: String) -> Option<T> {
        self.names.resolve(s, file, pointer, &mut self.issues)
    }

    /// A data name some item reads: it is loaded, and counts as read (02.38).
    pub(crate) fn data_name(&mut self, s: &str, file: &FileRef, pointer: String) -> Option<DataName> {
        let d: DataName = self.resolve(s, file, pointer)?;
        self.data_consumed.insert(d.clone());
        Some(d)
    }

    /// A data entry named `<data>.<key>`: the data is loaded and has the key; it counts as read (02.38).
    pub(crate) fn data_entry(&mut self, s: &str, file: &FileRef, pointer: String) -> Option<(DataName, String)> {
        let Some((name, key)) = s.split_once('.') else {
            self.issues.error(file, pointer, format!("{s:?} is not <data>.<key>"));
            return None;
        };
        let name = self.data_name(name, file, pointer.clone())?;
        if !self.names.data.get(&name).is_some_and(|entries| entries.contains_key(key)) {
            self.issues.error(file, pointer, format!("the data {name} has no key {key} (02.54)"));
            return None;
        }
        Some((name, key.to_owned()))
    }

    /// A plan-time site's condition, written at `pointer` (absent: always).
    pub(crate) fn plan(
        &mut self,
        c: Option<&wire::condition::Condition>,
        file: &FileRef,
        pointer: String,
        site: Site,
    ) -> Condition<Plan> {
        cond::plan(c, &At { file, pointer, site, default_file: None }, &self.names, &mut self.issues)
    }

    /// A run-time site's condition, written at `pointer` (absent: always).
    pub(crate) fn run(
        &mut self,
        c: Option<&wire::condition::Condition>,
        file: &FileRef,
        pointer: String,
        site: Site,
    ) -> Condition<Run> {
        cond::run(c, &At { file, pointer, site, default_file: None }, &self.names, &mut self.issues)
    }
}

pub(crate) fn load(inputs: &Inputs, inventory: &dyn Inventory) -> Result<Catalog, Issues> {
    let mut issues = Issues::default();
    let layout = Layout::read(inputs, &mut issues);
    // Every YAML file is parsed at once, on every core; the reads below take the parsed values.
    let mut reader = Reader::new(inputs.bundled_checks == BundledChecks::Trusted);
    reader.prepare(inputs.bundled.yaml_files().chain(inputs.project.yaml_files()).collect());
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
        related_data: BTreeSet::new(),
        engine: EngineData::default(),
        pending_code: BTreeMap::new(),
        ast_grep_checks: Vec::new(),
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

    // Every other file, found.
    let mut found = |kind| gather(&layout, kind, &mut ctx.issues);
    let (rules_found, policies_found) = (found(ItemKind::Rule), found(ItemKind::Policy));
    let (capabilities_found, setups_found) = (found(ItemKind::Capability), found(ItemKind::Setup));
    let (roles_found, tools_found, commands_found) =
        (found(ItemKind::Role), found(ItemKind::Tool), found(ItemKind::Command));
    check_id_collisions(&layout, [&rules_found, &policies_found, &capabilities_found, &setups_found], &mut ctx.issues);

    // Names.
    ctx.names.roles = roles_found.iter().filter_map(|f| RoleName::parse(&f.id).ok()).collect();
    ctx.names.tools = tools_found.iter().filter_map(|f| ToolId::parse(&f.id).ok()).collect();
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
    let (data, data_files) = read_data(&layout, &mut ctx);
    ctx.names.data.clone_from(&data);
    ctx.engine = EngineData::read(&data);

    // Compile.
    let mut packs = compile_packs(&layout, pack_wire, &mut ctx);
    check_code_entries(&mut ctx);
    let ecosystems = eco::compile(eco_wire, &mut ctx);
    let roles = support::compile_roles(roles_found, &mut ctx);
    let tools = support::compile_tools(tools_found, &mut ctx);
    let commands = support::compile_commands(commands_found, &mut ctx);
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
        engine: std::mem::take(&mut ctx.engine),
        warnings: issues,
    })
}

/// 02.69: no pack id is also a rule, policy, capability or setup id (decision keys stay unambiguous).
fn check_id_collisions(layout: &Layout, items: [&Vec<Found>; 4], issues: &mut Issues) {
    for f in items.into_iter().flatten() {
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

/// 02.42: a form entry gives its shape, and only a form entry has one; only a check entry has `runs`.
fn shape_error(e: &wire::pack::CodeEntry) -> Option<&'static str> {
    if e.runs.is_some() && e.kind != CodeKind::Check {
        return Some("only a check entry has runs");
    }
    match (e.kind, e.shape) {
        (CodeKind::Form, None) => Some("a form entry gives its shape"),
        (CodeKind::Form, Some(_)) | (_, None) => None,
        (_, Some(_)) => Some("only a form entry has a shape"),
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
            if let Some(m) = shape_error(e) {
                ctx.issues.error(file, pointer, m);
                continue;
            }
            let Ok(name) = CodeName::parse(&e.name) else {
                continue;
            };
            let key = (e.kind, name.clone());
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
            // Its data, roles and tools are checked once every name is known (02.45).
            let raw = (
                file.clone(),
                pointer,
                e.data.clone().unwrap_or_default(),
                e.roles.clone().unwrap_or_default(),
                e.tools.clone().unwrap_or_default(),
            );
            ctx.pending_code.insert(key.clone(), raw);
            ctx.code.insert(
                key,
                CodeEntry {
                    pack: id.clone(),
                    name,
                    kind: e.kind,
                    shape: e.shape,
                    runs: e.runs.clone(),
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
            if let Some(n) = ctx.resolve(s, &file, ptr(&ptr(&pointer, "roles"), i)) {
                r.push(n);
            }
        }
        let mut t = Vec::new();
        for (i, s) in tools.iter().enumerate() {
            if let Some(id) = ctx.resolve::<ToolId>(s, &file, ptr(&ptr(&pointer, "tools"), i)) {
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
            for p in when.packs_named(true) {
                if let Ok(p) = PackId::parse(p) {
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
    let levels: BTreeMap<PackId, Level> = wire
        .iter()
        .filter(|(id, _)| id.is_root())
        .map(|(id, w)| (id.clone(), w.level.unwrap_or(Level::Project)))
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
        let level = root.as_ref().and_then(|r| levels.get(r)).copied().unwrap_or(Level::Project);
        if !id.is_root() && root.as_ref().is_some_and(|r| !layout.packs.contains_key(r)) {
            ctx.issues.error(&file, "", "a child pack's root pack is not loaded");
        }
        if let Some(parent) = id.parent()
            && !layout.packs.contains_key(&parent)
        {
            ctx.issues.error(&file, "", format!("the parent pack {parent} is not loaded (02.35)"));
        }
        let activation = match level {
            Level::User => {
                if w.when.is_some() {
                    ctx.issues.error(&file, "/when", "a user-level pack has no when (02.18)");
                }
                user_level_holds(dir, &w, &file, &mut ctx.issues);
                Activation::User
            }
            Level::Project => Activation::When(ctx.plan(w.when.as_ref(), &file, "/when".into(), Site::Pack)),
        };
        if let Some(when) = &w.when {
            let named: Vec<PackId> =
                when.packs_named(false).into_iter().filter_map(|p| PackId::parse(p).ok()).collect();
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
            .map(|(i, n)| Norm {
                text: n.text.clone(),
                when: ctx.plan(n.when.as_ref(), &file, ptr(&ptr("/norms", i), "when"), Site::Norm),
            })
            .collect();
        let settings = w
            .settings
            .as_ref()
            .and_then(|s| check_shape(s, "/settings", &file, &mut ctx.issues).then(|| Shape::new(s.clone())));
        let mut tool_off = Vec::new();
        for (i, t) in w.tool_off.iter().flatten().enumerate() {
            if let Some(tool) = ctx.resolve::<ToolId>(&t.tool, &file, ptr(&ptr("/tool_off", i), "tool")) {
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

/// Every file of `kind`: its id and owner, and of two files with one id the one that wins ([`ItemKind::gathering`]).
fn gather(layout: &Layout, kind: ItemKind, issues: &mut Issues) -> Vec<Found> {
    let rule = kind.gathering();
    let mut by_id: BTreeMap<String, Found> = BTreeMap::new();
    for origin in [Origin::Bundled, Origin::Project] {
        for (pack, dir) in layout.packs.iter().filter(|(_, d)| d.origin == origin) {
            for (stem, file, templates) in dir.files(kind) {
                let id = if rule.scoped { format!("{pack}/{stem}") } else { stem.clone() };
                let found = Found {
                    id: id.clone(),
                    owner: Owner::Pack(pack.clone()),
                    file: file.clone(),
                    replaced: None,
                    templates: templates.cloned().unwrap_or_default(),
                };
                let winner = match by_id.remove(&id) {
                    None => found,
                    Some(prev) if rule.project_pack_replaces && prev.file.file.origin() < origin => {
                        Found { replaced: Some(prev.file), ..found }
                    }
                    Some(prev) => {
                        issues.error(
                            &file.file,
                            "",
                            format!("the {kind} {id} is already defined in {} (02.4)", prev.file.file),
                        );
                        prev
                    }
                };
                by_id.insert(id, winner);
            }
        }
    }
    for (id, file, templates) in layout.layer.files(kind) {
        let owner = if rule.scoped { layer_owner(id, layout, &file.file, issues) } else { Some(Owner::Project) };
        let Some(owner) = owner else {
            continue;
        };
        let replaced = by_id.remove(id).map(|f| f.file);
        let templates = templates.cloned().unwrap_or_default();
        by_id.insert(id.clone(), Found { id: id.clone(), owner, file: file.clone(), replaced, templates });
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
    // The engine data (03.56): the engine reads it, each name in its type.
    let engine: BTreeMap<DataName, serde_json::Value> =
        EngineData::schemas().into_iter().filter_map(|(n, schema)| Some((DataName::parse(n).ok()?, schema))).collect();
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
                if let Err(e) = serde_json::from_value::<Vec<crate::model::files::RelatedRule>>(rules.clone()) {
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
            let mut errors = wire::schema_errors(&validator, value);
            if errors.is_empty() {
                // What the schema cannot say (a glob that does not compile), the engine data's type says.
                errors = value
                    .as_object()
                    .into_iter()
                    .flatten()
                    .filter_map(|(k, v)| Some((ptr("", k), EngineData::entry_error(name.as_str(), v)?)))
                    .collect();
            }
            for (at, message) in errors {
                ctx.issues.error(file, at, message);
            }
        }
    }
}
