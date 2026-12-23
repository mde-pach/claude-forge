//! The loader: inputs → [`Catalog`], in one pass that collects every issue (02.51).
//!
//! Order: layout (which file is which) → `pack.yaml`s → code entries → every other file parsed → the names
//! conditions may reference → packs compiled → ecosystems → roles, tools, commands → data → rules, policies,
//! capabilities, setups → cross-item checks (replaces, cycles, data consumers) → content lints (warnings).

mod checks;
mod code;
pub(crate) mod cond;
mod data;
mod eco;
mod found;
pub(crate) mod globs;
mod items;
mod layout;
mod migrations;
mod packs;
mod project;
mod support;

use std::collections::{BTreeMap, BTreeSet};

use rayon::prelude::*;

use crate::catalog::Catalog;
use crate::ids::{CodeName, DataName, PackId, RoleName, RuleId, ToolId};
use crate::issues::{FileRef, Issues, Origin};
use crate::model::code::{Builtin, BuiltinRef, CodeEntry, CodeKind, CodeRef, Inventory, kind};
use crate::model::condition::{Condition, Plan, Run, Site};
use crate::model::data::EngineData;
use crate::model::support::Data;
use crate::model::values::DataEntry;
use crate::model::{Owner, Provenance};
use crate::source::{BundledChecks, Inputs, TreeFile};
use crate::wire::{self, Kind, Reader};

use cond::{At, Names};
use found::gather;
use layout::{ItemKind, Layout};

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
    pending_code: BTreeMap<(CodeKind, CodeName), code::PendingCode>,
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
    pub(crate) fn data_entry(&mut self, s: &str, file: &FileRef, pointer: String) -> Option<DataEntry> {
        let Some((name, key)) = s.split_once('.') else {
            self.issues.error(file, pointer, format!("{s:?} is not <data>.<key>"));
            return None;
        };
        let name = self.data_name(name, file, pointer.clone())?;
        if !self.names.data.get(&name).is_some_and(|entries| entries.contains_key(key)) {
            self.issues.error(file, pointer, format!("the data {name} has no key {key} (02.54)"));
            return None;
        }
        Some(DataEntry::new(name, key.to_owned()))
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

impl Catalog {
    /// Loads the bundled packs and the project tree, collecting every load issue of every file (02.51). On
    /// success the warnings (content lints, missing tests) are in [`Catalog::warnings`]; on failure the
    /// [`Issues`] hold the errors and the warnings, sorted by file then pointer.
    pub fn load(inputs: &Inputs, inventory: &dyn Inventory) -> Result<Catalog, Issues> {
        load(inputs, inventory)
    }
}

fn load(inputs: &Inputs, inventory: &dyn Inventory) -> Result<Catalog, Issues> {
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
    let pack_wire: BTreeMap<PackId, wire::pack::PackFile> = (layout.packs.iter())
        .filter_map(|(id, dir)| {
            let w = ctx.reader.read(Kind::Pack, &dir.pack.file, dir.pack.content.as_bytes(), &mut ctx.issues)?;
            Some((id.clone(), w))
        })
        .collect();
    ctx.names.packs = layout.packs.keys().cloned().collect();
    check_host_pairs(&layout, &mut ctx.issues);
    code::code_entries(&layout, &pack_wire, &mut ctx);
    ctx.composes = packs::composes(&pack_wire);

    // Every other file, found.
    let mut found = |kind| gather(&layout, kind, &mut ctx.issues);
    let (rules_found, policies_found) = (found(ItemKind::Rule), found(ItemKind::Policy));
    let (capabilities_found, catalogues_found, setups_found) =
        (found(ItemKind::Capability), found(ItemKind::Catalogue), found(ItemKind::Setup));
    let (roles_found, tools_found, commands_found) =
        (found(ItemKind::Role), found(ItemKind::Tool), found(ItemKind::Command));
    let items = [&rules_found, &policies_found, &capabilities_found, &catalogues_found, &setups_found];
    found::check_id_collisions(&layout, items, &mut ctx.issues);
    found::check_norms_files(&layout, &mut ctx.issues);

    // Names.
    ctx.names.roles = roles_found.iter().filter_map(|f| RoleName::parse(&f.id).ok()).collect();
    ctx.names.tools = tools_found.iter().filter_map(|f| ToolId::parse(&f.id).ok()).collect();
    ctx.names.rules = rules_found.iter().chain(&policies_found).filter_map(|f| RuleId::parse(&f.id).ok()).collect();
    let eco_wire = eco::read(&layout, &mut ctx);
    eco::names(&eco_wire, &mut ctx);
    let (data, data_files) = data::read_data(&layout, &mut ctx);
    ctx.names.data.clone_from(&data);
    ctx.engine = EngineData::read(&data);

    // Compile.
    let mut packs = packs::compile_packs(&layout, pack_wire, &mut ctx);
    code::check_code_entries(&mut ctx);
    let ecosystems = eco::compile(eco_wire, &mut ctx);
    let roles = support::compile_roles(roles_found, &mut ctx);
    let tools = support::compile_tools(tools_found, &ecosystems.environments, &mut ctx);
    for pack in packs.values() {
        for (i, norm) in pack.norms.iter().enumerate() {
            let named: Vec<&ToolId> = norm.tools.iter().collect();
            let missing = checks::unnamed_tools(&norm.text, &named, Some(&pack.id), &tools);
            if !missing.is_empty() {
                let at = crate::issues::ptr(&crate::issues::ptr("/norms", i), "tools");
                ctx.issues.error(&pack.provenance.file, at, checks::unnamed_issue(&missing));
            }
        }
    }
    let commands = support::compile_commands(commands_found, &mut ctx);
    let grammars = ecosystems.languages.iter().map(|(id, l)| (id.clone(), l.grammar.clone())).collect();
    let catalog_items = items::compile(
        items::Gathered {
            rules: rules_found,
            policies: policies_found,
            capabilities: capabilities_found,
            catalogues: catalogues_found,
            setups: setups_found,
        },
        &tools,
        grammars,
        packs.values().filter_map(|p| Some((p.id.clone(), p.settings.clone()?))).collect(),
        &mut ctx,
    );
    let mut catalog_items = catalog_items;
    migrations::desugar(&mut packs, &tools, &mut catalog_items.capabilities, &mut ctx.issues);
    check_ast_grep(&mut ctx);
    data::check_data(&data, &data_files, &mut ctx);
    packs::link_children(&mut packs);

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
        catalogues: catalog_items.catalogues,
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
