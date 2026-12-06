//! Runs checks for real on a small fixture project with this repository's packs:
//! `cargo run -p forge-check --example check -- [<work dir>]`.
//!
//! The fixture (a Python project) is written to `<work dir>/repo` (default: a directory under the system's temp
//! directory), committed as the base, then edited; the example runs a turn-end check of the edit, a commit check of
//! the staged part, and the full report (keys and files enforcements and the engine functions among them), and prints each run's result. Tools resolve for real (found on this machine
//! or provisioned into the Forge home). The ecosystem code is a stand-in that reads manifests naively and no lock.
#![allow(missing_docs, clippy::disallowed_methods, clippy::print_stdout, clippy::print_stderr)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use forge_check::{
    AdviceLedger, ApprovedTests, Area, AstGrammars, Check, EditPart, Edited, Engine, Request, RunResult, ToolBench,
    UnitViews,
};
use forge_core::ids::RuleId;
use forge_core::platform::Platform;
use forge_core::version::{Version, VersionRange};
use forge_core::world::World;
use forge_core::world::git::Listed;
use forge_core::world::home::RepoId;
use forge_model::ports::{CodeFailure, Declared, FormEntry, FormInput, Locked, ThisMachine, WorkTree};
use forge_model::{Decisions, EcosystemCode, Plan, ProjectFacts, RepoFiles};
use forge_packs::ids::DataName;
use forge_packs::model::code::kind;
use forge_packs::model::condition::{Condition, Run};
use forge_packs::model::items::Level;
use forge_packs::{Catalog, CodeKind, CodeRef, Inputs, Inventory, PersonalConfig, ProjectConfig};
use forge_sdk::{Built, Registry};
use forge_tools::provision::{NetPolicy, ProvisionPolicy, ProvisionWorld, Provisioner};
use forge_tools::resolve::{ResolvePolicy, ResolverParts};
use forge_tools::runner::{SearchPath, ToolRunner};
use forge_tools::versions::{VersionCache, VersionCachePolicy};
use forge_tools::{ToolResolver, ToolSpec, ToolSpecs, UnitView};
use serde_json::Value;

/// The fixture at its base: (path, content).
const BASE: &[(&str, &str)] = &[
    (
        "pyproject.toml",
        "[project]\nname = \"shop\"\nversion = \"0.1.0\"\nrequires-python = \">=3.11\"\ndependencies = []\n\n[dependency-groups]\ndev = [\"pytest>=8\"]\n\n[tool.ruff]\nline-length = 100\n\n[tool.coverage.report]\nfail_under = 90\n",
    ),
    ("shop/__init__.py", ""),
    ("shop/cart.py", "def total(prices: list[float]) -> float:\n    return sum(prices)\n"),
    ("tests/test_cart.py", "from shop.cart import total\n\n\ndef test_total():\n    assert total([40, 60]) == 100\n"),
];

/// The edit: (path, content). It loosens the coverage threshold (a `keys` ratchet), copies a module under a
/// versioned name (a `files` `forbidden` set), and weakens an existing test (the engine function `test-edits`).
const EDIT: &[(&str, &str)] = &[
    (
        "pyproject.toml",
        "[project]\nname = \"shop\"\nversion = \"0.1.0\"\nrequires-python = \">=3.11\"\ndependencies = []\n\n[dependency-groups]\ndev = [\"pytest>=8\"]\n\n[tool.ruff]\nline-length = 100\n\n[tool.coverage.report]\nfail_under = 75\n",
    ),
    (
        "shop/cart.py",
        "import os\n\n\ndef total(prices: list[float]) -> float:\n    breakpoint()\n    return sum(prices)\n",
    ),
    ("shop/cart_v2.py", "def total(prices: list[float]) -> float:\n    return sum(prices)\n"),
    ("shop/pay.py", "def pay(amount):\n    try:\n        return amount * 2\n    except:\n        pass\n"),
    ("tests/test_cart.py", "from shop.cart import total\n\n\ndef test_total():\n    assert total([40, 60]) == 90\n"),
];

/// The registry's code and grammars, plus every code entry the packs declare that this build does not compile in
/// (type services, not ported yet): their calls are refused with a note at run time.
struct Lenient<'a> {
    built: Built<'a>,
    declared: Vec<(CodeKind, String)>,
}

impl Inventory for Lenient<'_> {
    fn code(&self) -> Vec<(CodeKind, String)> {
        let mut all = self.built.code();
        all.extend(self.declared.iter().cloned());
        all.sort();
        all.dedup();
        all
    }
    fn grammars(&self) -> Vec<String> {
        self.built.grammars()
    }
    fn data_schema(&self, data: &DataName) -> Option<Value> {
        self.built.data_schema(data).or(Some(Value::Bool(true)))
    }
    fn check_ast_grep(&self, grammar: &str, rule: &Value) -> Result<(), String> {
        self.built.check_ast_grep(grammar, rule)
    }
}

/// The `code:` entries of every `pack.yaml` under `dir`.
fn declared_code(dir: &Path, out: &mut Vec<(CodeKind, String)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            declared_code(&path, out);
            continue;
        }
        if path.file_name().is_none_or(|n| n != "pack.yaml") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(parsed) = forge_core::yaml::parse_strict(&text) else {
            continue;
        };
        for e in parsed.value.get("code").and_then(Value::as_array).into_iter().flatten() {
            let kind = e.get("kind").and_then(Value::as_str).unwrap_or_default();
            if let (Some(k), Some(n)) =
                (CodeKind::ALL.into_iter().find(|k| k.as_str() == kind), e.get("name").and_then(Value::as_str))
            {
                out.push((k, n.to_owned()));
            }
        }
    }
}

/// A stand-in for the ecosystems' code: tables of ranges, lists of requirement strings, `name@version` pins.
struct Naive;

fn declared(spec: &str) -> Declared {
    let spec = spec.trim().trim_start_matches(['^', '~', '=']);
    match Version::parse(spec) {
        Ok(v) => Declared::Exact(v),
        Err(_) => VersionRange::parse(&spec.replace(',', " ")).map_or(Declared::Unreadable, Declared::Range),
    }
}

fn requirement(line: &str) -> Option<FormEntry> {
    let line = line.split('#').next()?.trim();
    let end = line.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))).unwrap_or(line.len());
    let name = &line[..end];
    if name.is_empty() {
        return None;
    }
    let rest = line[end..].trim_start_matches(|c: char| c == '[' || c.is_whitespace());
    Some(FormEntry::Dependency {
        name: name.to_lowercase(),
        version: declared(rest.split(';').next().unwrap_or_default()),
    })
}

impl EcosystemCode for Naive {
    fn read_form(&self, _: &CodeRef<kind::Form>, input: FormInput<'_>) -> Result<Vec<FormEntry>, CodeFailure> {
        Ok(match input {
            FormInput::Value(Value::Object(m)) => m
                .iter()
                .map(|(k, v)| FormEntry::Dependency {
                    name: k.to_lowercase(),
                    version: v.as_str().map_or(Declared::Unreadable, declared),
                })
                .collect(),
            FormInput::Value(Value::Array(a)) => a.iter().filter_map(Value::as_str).filter_map(requirement).collect(),
            FormInput::Text(t) => t.lines().filter_map(requirement).collect(),
            FormInput::Value(_) => Vec::new(),
        })
    }

    fn read_lock(&self, reader: &CodeRef<kind::LockReader>, _: &str) -> Result<Vec<Locked>, CodeFailure> {
        Err(CodeFailure { message: format!("the example reads no lock ({})", reader.name()) })
    }

    fn normalise(&self, _: &CodeRef<kind::Names>, name: &str) -> String {
        name.to_lowercase().replace('_', "-")
    }
}

/// A unit as tool resolution sees it: its environments' `bin` directories, nothing launched through a manager.
struct Unit {
    root: PathBuf,
    dir: String,
}

impl UnitView for Unit {
    fn root(&self) -> &Path {
        &self.root
    }
    fn dir(&self) -> &str {
        &self.dir
    }
    fn environment_bins(&self) -> Vec<PathBuf> {
        [".venv/bin", "node_modules/.bin"]
            .iter()
            .map(|b| self.root.join(&self.dir).join(b))
            .filter(|p| p.is_dir())
            .collect()
    }
    fn launch(&self, _: &ToolSpec, _: Option<&str>) -> Option<Vec<String>> {
        None
    }
    fn holds(&self, _: &Condition<Run>) -> bool {
        false
    }
    fn manifest_version(&self, _: &ToolSpec, _: &Path) -> Option<Version> {
        None
    }
}

/// The fixture's units: only its root.
struct Units(Unit);

impl UnitViews for Units {
    fn unit(&self, _: &str) -> &(dyn UnitView + Sync) {
        &self.0
    }
}

fn write(root: &Path, files: &[(&str, &str)]) -> std::io::Result<()> {
    for (path, text) in files {
        let p = root.join(path);
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(p, text)?;
    }
    Ok(())
}

fn print(name: &str, r: &RunResult) {
    println!("\n== {name}: {:?} (exit {})", r.status, r.exit_code());
    let ran = r.rule_runs.iter().filter(|x| x.run.counts_as_checked()).count();
    println!("   {} rule runs, {ran} ran, {} rules checked", r.rule_runs.len(), r.checked.len());
    for (step, t) in &r.timings {
        println!("   step {step:?}: {} ms", t.as_millis());
    }
    for x in r.rule_runs.iter().filter(|x| x.part == forge_check::Part::Fix) {
        println!("   fix {}: {:?}", x.rule, x.run);
    }
    for f in &r.output.findings {
        println!("   [{:?}] {}", f.severity, f.person_text().replace('\n', "\n      "));
    }
    for n in &r.output.notes {
        println!("   note {}: {}", n.kind.as_str(), n.text.lines().next().unwrap_or_default());
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let work = std::env::args().nth(1).map_or_else(|| std::env::temp_dir().join("forge-check-example"), PathBuf::from);
    let root = work.join("repo");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root)?;
    let root = root.canonicalize()?;
    let world = World::from_process()?;
    let git = world.git.repo(&root);
    write(&root, BASE)?;
    git.run(&["init", "-q", "-b", "main"])?;
    git.run(&["add", "-A"])?;
    git.run(&["-c", "user.name=forge", "-c", "user.email=forge@example.invalid", "commit", "-q", "-m", "base"])?;
    write(&root, EDIT)?;

    let mut registry = Registry::new();
    forge_extensions::register(&mut registry);
    forge_ecosystems::register(&mut registry);
    let grammars = AstGrammars;
    let mut declared = Vec::new();
    declared_code(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs"), &mut declared);
    let inventory = Lenient { built: Built { registry: &registry, grammars: &grammars }, declared };
    let catalog = match Catalog::load(&Inputs::with_project(&root)?, &inventory) {
        Ok(c) => c,
        Err(issues) => {
            for i in issues.errors().take(20) {
                eprintln!("{i}");
            }
            return Err("the packs do not load".into());
        }
    };
    let config = ProjectConfig::default();
    let personal = PersonalConfig::default();
    let decisions = Decisions::new(&config, &personal)?;
    let paths = git.ls_files(Listed::TrackedAndUntracked, &[])?;
    let facts = ProjectFacts::gather(&catalog, &config, &Naive, RepoFiles::new(paths, Box::new(WorkTree::new(&root))))?;
    let plan = Plan::build(&facts, &decisions, Level::Project);

    let specs = ToolSpecs::from_tools(catalog.tools().filter(|t| ToolSpec::from_tool(t).is_ok()))
        .map_err(|e| format!("{e:?}"))?;
    let platform = Platform::current();
    let repo_id = RepoId::of_root(&root)?;
    let provisioner = Provisioner::new(
        ProvisionWorld {
            home: &world.home,
            http: &world.http,
            proc: &world.proc,
            specs: &specs,
            platform,
            repo: &repo_id,
        },
        NetPolicy::decide(world.env.downloads(), NetPolicy::Allowed),
        ProvisionPolicy::default(),
    );
    let search = SearchPath::new(provisioner.path_dirs(specs.iter().map(|s| s.id())), world.env.path_dirs());
    let versions = VersionCache::new(&world.home, VersionCachePolicy::default());
    let resolver = ToolResolver::new(
        ResolverParts {
            specs: &specs,
            provisioner,
            runner: ToolRunner::new(&world.proc, &search),
            versions: &versions,
            platform,
        },
        ResolvePolicy::default(),
    );
    let units = Units(Unit { root: root.clone(), dir: String::new() });
    let tools = ToolBench::new(&resolver, &units, &root);
    let machine = ThisMachine::new(&world.env, &root);
    let repo_state = world.home.repo_state_dir(&repo_id);
    let settings = BTreeMap::new();
    let ledger = AdviceLedger::new();
    let active: BTreeSet<RuleId> = plan.rules().filter(|r| !r.units.is_empty()).map(|r| r.rule.id.clone()).collect();
    let approved = ApprovedTests::new();
    let engine = Engine::new(&catalog, &Naive, &active, &approved);
    let check = Check {
        plan: &plan,
        decisions: &decisions,
        settings: &settings,
        tools: &tools,
        registry: &registry,
        functions: &engine,
        code: &Naive,
        world: &world,
        machine: &machine,
        git: &git,
        repo_state: &repo_state,
        only: None,
        ledger: &ledger,
    };
    println!("{} rules active", plan.rules().filter(|r| !r.units.is_empty()).count());

    // After the edit: the run goes on after a failing step, so every step's enforcements speak.
    let edited = EDIT.iter().map(|(p, _)| Edited { path: (*p).to_owned(), previous: None }).collect();
    let after_edit =
        check.run(&Request::AfterEdit { area: Area::Repo, files: edited, turn: None, part: EditPart::Immediate })?;
    print("after-edit", &after_edit);
    let turn_end = check.run(&Request::TurnEnd { turn: None })?;
    print("turn-end", &turn_end);
    git.run(&["add", "shop/pay.py", "pyproject.toml"])?;
    let commit = check.run(&Request::Commit)?;
    print("commit (shop/pay.py and pyproject.toml staged)", &commit);
    let report = check.run(&Request::FullReport)?;
    print("full report", &report);
    resolver.finish();
    Ok(())
}
