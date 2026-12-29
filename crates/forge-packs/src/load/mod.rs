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
pub(crate) mod file_test;
mod found;
pub(crate) mod globs;
mod items;
mod layout;
mod migrations;
mod packs;
mod project;
mod support;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use rayon::prelude::*;

use crate::catalog::Catalog;
use crate::ids::{CodeName, DataName, EcosystemId, OpName, PackId, RoleName, RuleId, ToolId};
use crate::issues::{FileRef, Issues, Origin, ptr};
use crate::model::ast::AstRule;
use crate::model::code::{Builtin, BuiltinRef, CodeEntry, CodeKind, CodeRef, Inventory, kind};
use crate::model::condition::{Condition, Plan, Run, Site};
use crate::model::data::EngineData;
use crate::model::package::PackageOf;
use crate::model::support::{Operation, OperationOf, Tool};
use crate::model::tool_findings::{Findings, WrittenFindings};
use crate::model::values::{DataEntry, DataFormat};
use crate::model::{Owner, Provenance};
use crate::source::{BundledChecks, Inputs, TreeFile};
use crate::wire::{self, Kind, Reader};

use cond::{At, Names};
use found::gather;
use layout::Layout;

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
    pub(crate) templates: BTreeMap<String, TreeFile>,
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
    /// The data `files_via` names: their `related` entries are checked once read (04.129).
    pub(crate) related_data: BTreeSet<DataName>,
    /// The data that hold a reader of findings (`findings.data`, 06.169).
    pub(crate) readers: BTreeSet<DataName>,
    /// Code entries' raw `data`, `roles` and `tools`, checked once every name is known (02.45).
    pending_code: BTreeMap<(CodeKind, CodeName), code::PendingCode>,
    /// The operations asked with no argument, checked once the tools are read.
    asked: Vec<(OperationOf, FileRef, String)>,
    /// The ast-grep rules to compile (04.22), all at once once the items are read.
    ast_grep_checks: Vec<AstGrepCheck>,
}

/// An ast-grep rule to be compiled for its grammar (04.22), and where it is written.
struct AstGrepCheck {
    file: FileRef,
    pointer: String,
    rule: AstRule,
}

/// Compiles every collected ast-grep rule on every core; one that does not compile is a load issue (04.22).
fn check_ast_grep(ctx: &mut Ctx<'_>) {
    let mut checks = std::mem::take(&mut ctx.ast_grep_checks);
    checks.retain(|c| !ctx.reader.trusts(&c.file));
    let inventory = ctx.inventory;
    let results: Vec<_> = checks.par_iter().map(|c| inventory.check_ast_grep(&c.rule)).collect();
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
            if !free && !self.composes(p, &entry.pack) {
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

    /// Whether the pack `p` composes `q` (itself included).
    pub(crate) fn composes(&self, p: &PackId, q: &PackId) -> bool {
        self.composes.get(p).is_some_and(|s| s.contains(q))
    }

    /// Has `rule`, written at `pointer`, compiled with the others once the items are read (04.22).
    pub(crate) fn check_ast_rule(&mut self, file: &FileRef, pointer: String, rule: &AstRule) {
        self.ast_grep_checks.push(AstGrepCheck { file: file.clone(), pointer, rule: rule.clone() });
    }

    /// The code entry `code` names.
    pub(crate) fn code_entry<K: kind::Kind>(&self, code: &CodeRef<K>) -> Option<&CodeEntry> {
        self.code.get(&(K::KIND, code.name().clone()))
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

    /// The operation `asked` at `pointer`: of a loaded tool, and one it has ([`check_asked`]).
    pub(crate) fn asks(&mut self, asked: &OperationOf, file: &FileRef, pointer: String) {
        if self.resolve::<ToolId>(asked.tool.as_str(), file, pointer.clone()).is_some() {
            self.asked.push((asked.clone(), file.clone(), pointer));
        }
    }

    /// The packages at `pointer` that a test's project declares: of ecosystems loaded, each at one version.
    pub(crate) fn test_packages(&mut self, packages: &[PackageOf], pointer: &str, file: &FileRef) {
        for (i, package) in packages.iter().enumerate() {
            let at = ptr(pointer, i);
            if package.version().is_none() {
                let why = format!("{package}: a test's package is of one version, `npm:typescript 5.9.3`");
                self.issues.error(file, at.clone(), why);
            }
            self.resolve::<EcosystemId>(package.ecosystem.as_str(), file, at);
        }
    }

    /// The format of the file `path` (a glob: of its name), written at `pointer`: a file without one is refused.
    pub(crate) fn format(&mut self, path: &str, file: &FileRef, pointer: String) -> Option<DataFormat> {
        self.names.engine.format_of(path).map_err(|why| self.issues.error(file, pointer, why)).ok()
    }

    /// [`Names::data_name`], its issue recorded.
    pub(crate) fn data_name(&mut self, s: &str, file: &FileRef, pointer: String) -> Option<DataName> {
        self.names.data_name(s, file, pointer, &mut self.issues)
    }

    /// [`Names::data_entry`], its issue recorded.
    pub(crate) fn data_entry(&mut self, s: &str, file: &FileRef, pointer: String) -> Option<DataEntry> {
        self.names.data_entry(s, file, pointer, &mut self.issues)
    }

    /// The findings `written` at `pointer`, over the reader a data file keeps when they name one, their mistakes said.
    pub(crate) fn findings(&mut self, written: &WrittenFindings, file: &FileRef, pointer: &str) -> Findings {
        let mut findings = written.own.clone();
        if let Some(data) = &findings.data {
            let Some(name) = self.data_name(data, file, ptr(pointer, "data")) else { return findings };
            let read = self.names.data.get(&name).and_then(|reader| written.over(reader));
            if read.is_none() && EngineData::schemas().iter().any(|(engine, _)| *engine == name.as_str()) {
                self.issues.error(
                    file,
                    ptr(pointer, "data"),
                    format!("the data {name} is no reader of findings (06.169)"),
                );
            }
            self.readers.insert(name);
            // a data file that does not read says why itself
            let Some(read) = read else { return findings };
            findings = read;
        }
        for (at, why) in findings.wrong() {
            self.issues.error(file, format!("{pointer}{at}"), why);
        }
        findings
    }

    /// A plan-time site's condition, written at `pointer` (absent: always).
    pub(crate) fn plan(
        &mut self,
        c: Option<&wire::condition::Condition>,
        file: &FileRef,
        pointer: String,
        site: Site,
    ) -> Condition<Plan> {
        cond::compile(c, &At { file, pointer, site }, &mut self.names, &mut self.issues)
    }

    /// A run-time site's condition, written at `pointer` (absent: always).
    pub(crate) fn run(
        &mut self,
        c: Option<&wire::condition::Condition>,
        file: &FileRef,
        pointer: String,
        site: Site,
    ) -> Condition<Run> {
        cond::compile(c, &At { file, pointer, site }, &mut self.names, &mut self.issues)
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
    let used = checks::used_names(&reader, &layout.templates());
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
        related_data: BTreeSet::new(),
        readers: BTreeSet::new(),
        pending_code: BTreeMap::new(),
        asked: Vec::new(),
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
    let (rules_found, policies_found) = (found(Kind::Rule), found(Kind::Policy));
    let (capabilities_found, catalogues_found, setups_found) =
        (found(Kind::Capability), found(Kind::Catalogue), found(Kind::Setup));
    let (roles_found, tools_found, commands_found) = (found(Kind::Role), found(Kind::Tool), found(Kind::Command));
    let items = [&rules_found, &policies_found, &capabilities_found, &catalogues_found, &setups_found];
    found::check_id_collisions(&layout, items, &mut ctx.issues);
    found::check_norms_files(&layout, &mut ctx.issues);
    let mut usable: BTreeSet<String> = BTreeSet::new();
    if !used.is_empty() {
        usable.extend(capabilities_found.iter().chain(&catalogues_found).map(|f| f.id.clone()));
    }

    // Names.
    ctx.names.roles = roles_found.iter().filter_map(|f| RoleName::parse(&f.id).ok()).collect();
    ctx.names.tools = tools_found.iter().filter_map(|f| ToolId::parse(&f.id).ok()).collect();
    ctx.names.rules = rules_found.iter().chain(&policies_found).filter_map(|f| RuleId::parse(&f.id).ok()).collect();
    let eco_wire = eco::read(&layout, &mut ctx);
    eco::declared::names(&eco_wire, &mut ctx);
    let (data, data_files) = data::read_data(&layout, &mut ctx);
    ctx.names.data.clone_from(&data);
    ctx.names.engine = EngineData::read(&data);

    // Compile.
    let mut packs = packs::compile_packs(&layout, pack_wire, &mut ctx);
    code::check_code_entries(&mut ctx);
    let commands = support::compile_commands(commands_found, &mut ctx);
    let ecosystems = eco::compile(eco_wire, &commands, &mut ctx);
    let roles = support::compile_roles(roles_found, &ecosystems.locks, &mut ctx);
    let tools = support::compile_tools(tools_found, &ecosystems, &mut ctx);
    check_asked(&tools, &mut ctx);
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
    if !used.is_empty() {
        usable.extend(catalog_items.capabilities.keys().map(ToString::to_string));
        checks::check_used(&used, &usable, &mut ctx.issues);
    }
    data::check_data(&data, &data_files, &mut ctx);
    data::check_test_blocks(&data_files, &ecosystems.languages, &mut ctx);
    check_ast_grep(&mut ctx);

    let mut issues = std::mem::take(&mut ctx.issues);
    issues.settle();
    if issues.has_errors() {
        return Err(issues);
    }
    let code = std::mem::take(&mut ctx.code);
    Ok(Catalog {
        packs,
        rules: catalog_items.rules,
        policies: catalog_items.policies,
        capabilities: catalog_items.capabilities,
        catalogues: catalog_items.catalogues,
        setups: catalog_items.setups,
        roles,
        tools: tools.into_iter().map(|(id, t)| (id, Arc::new(t))).collect(),
        commands,
        ecosystems,
        data,
        code,
        engine: std::mem::take(&mut ctx.names.engine),
        configured: std::mem::take(&mut ctx.names.configured),
        warnings: issues,
    })
}

/// 06.40, 06.41: an operation asked by its name alone is one of its tool's, and needs no argument.
fn check_asked(tools: &BTreeMap<ToolId, Tool>, ctx: &mut Ctx<'_>) {
    for (OperationOf { tool, op }, file, at) in std::mem::take(&mut ctx.asked) {
        let Some(operations) = tools.get(&tool).map(|t| &t.operations) else { continue };
        let why = match operations.get(&op).map(Operation::params) {
            Some(0) => continue,
            Some(n) => format!("{tool} {op} takes {n} argument(s), and nothing gives it any here"),
            None => {
                let named: Vec<&str> = operations.keys().map(OpName::as_str).collect();
                format!("{tool} has no operation {op}: it has {}", named.join(", "))
            }
        };
        ctx.issues.error(&file, at, why);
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

/// The cycles of `edges`, each once: the nodes of one in order, its first again at the end.
pub(crate) fn cycles<T: Ord + Clone>(edges: &BTreeMap<T, Vec<T>>) -> Vec<Vec<T>> {
    fn visit<T: Ord + Clone>(
        id: &T,
        edges: &BTreeMap<T, Vec<T>>,
        path: &mut Vec<T>,
        done: &mut BTreeSet<T>,
        found: &mut Vec<Vec<T>>,
    ) {
        if let Some(start) = path.iter().position(|on| on == id) {
            found.push(path[start..].iter().chain([id]).cloned().collect());
        } else if !done.contains(id) {
            path.push(id.clone());
            for next in edges.get(id).into_iter().flatten() {
                visit(next, edges, path, done, found);
            }
            path.pop();
            done.insert(id.clone());
        }
    }
    let (mut done, mut found) = (BTreeSet::new(), Vec::new());
    for id in edges.keys() {
        visit(id, edges, &mut Vec::new(), &mut done, &mut found);
    }
    found
}

/// A cycle as an issue says it.
pub(crate) fn said_cycle<T: ToString>(cycle: &[T]) -> String {
    cycle.iter().map(ToString::to_string).collect::<Vec<_>>().join(" → ")
}
