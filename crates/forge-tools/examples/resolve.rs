//! Loads the bundled packs and resolves a few of their tools for real: pinned releases are downloaded and
//! checksum-verified, installer packages installed, each into a throwaway Forge home.
//!
//! `cargo run -p forge-tools --example resolve -- <forge-home> [tool …]` (default tools: ruff, actionlint,
//! gitleaks, biome). The project is an empty directory under the Forge home.

#![allow(missing_docs, clippy::disallowed_methods, clippy::print_stdout, clippy::print_stderr)]

use std::path::{Path, PathBuf};

use forge_core::ids::ToolId;
use forge_core::platform::Platform;
use forge_core::version::Version;
use forge_core::world::World;
use forge_core::world::env::Env;
use forge_packs::ids::DataName;
use forge_packs::model::condition::{Condition, Run};
use forge_packs::{Catalog, CodeKind, FileTree, Inputs, Inventory};
use forge_tools::provision::{NetPolicy, ProvisionPolicy, ProvisionWorld, Provisioner};
use forge_tools::resolve::{ResolvePolicy, ResolverParts};
use forge_tools::runner::{SearchPath, ToolRunner};
use forge_tools::versions::{VersionCache, VersionCachePolicy};
use forge_tools::{ToolResolver, ToolSpec, ToolSpecs, ToolTable, UnitView};
use serde_json::Value;

/// Claims every code entry the packs declare, every grammar, every ast-grep rule.
struct Everything {
    code: Vec<(CodeKind, String)>,
    grammars: Vec<String>,
}

impl Inventory for Everything {
    fn code(&self) -> Vec<(CodeKind, String)> {
        self.code.clone()
    }
    fn grammars(&self) -> Vec<String> {
        self.grammars.clone()
    }
    fn data_schema(&self, _: &DataName) -> Option<Value> {
        Some(Value::Bool(true))
    }
    fn check_ast_grep(&self, _: &str, _: &Value) -> Result<(), String> {
        Ok(())
    }
}

fn code_entries(dir: &Path, out: &mut Vec<(CodeKind, String)>, grammars: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            code_entries(&path, out, grammars);
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        for line in text.lines() {
            if let Some(g) = line.trim_start().strip_prefix("grammar:") {
                let g = g.trim().trim_matches(['"', '\'']).to_owned();
                if !g.is_empty() && !grammars.contains(&g) {
                    grammars.push(g);
                }
            }
        }
        if path.file_name().is_some_and(|n| n == "pack.yaml") {
            let mut kind = None;
            for line in text.lines() {
                let l = line.trim_start().trim_start_matches("- ");
                if let Some(k) = l.strip_prefix("kind:") {
                    kind = CodeKind::ALL.iter().copied().find(|c| c.to_string() == k.trim());
                } else if let (Some(n), Some(k)) = (l.strip_prefix("name:"), kind.take()) {
                    out.push((k, n.trim().trim_matches('"').to_owned()));
                }
            }
        }
    }
}

/// Data the bundled packs ship for extensions not ported yet (02.38 refuses data nothing reads): a project rule
/// per name reads it, so the load succeeds without them.
const UNREAD_DATA: &[&str] = &["related", "test-blocks", "squawk"];

fn stand_in_readers() -> FileTree {
    FileTree::project_from_files(UNREAD_DATA.iter().map(|d| {
        let rule = format!(
            "description: reads {d} until its extension is ported\nscope: {{files: [\"**\"]}}\nseverity: advice\nenforce:\n  - grep:\n      records: {d}\n      pattern: 'forge-tools-example-never-matches'\n      says: never\n"
        );
        (format!("rules/read-{d}.yaml"), rule.into_bytes())
    }))
}

/// An empty project at the root.
struct EmptyUnit(PathBuf);

impl UnitView for EmptyUnit {
    fn root(&self) -> &Path {
        &self.0
    }
    fn dir(&self) -> &str {
        ""
    }
    fn environment_bins(&self) -> Vec<PathBuf> {
        Vec::new()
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

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(home_dir) = args.next().map(PathBuf::from) else {
        eprintln!("usage: resolve <forge-home> [tool …]");
        std::process::exit(2);
    };
    let mut names: Vec<String> = args.collect();
    if names.is_empty() {
        names = ["ruff", "actionlint", "gitleaks", "biome"].map(str::to_owned).to_vec();
    }
    let project = home_dir.join("project");
    std::fs::create_dir_all(&project).expect("project dir");

    let mut code = Vec::new();
    let mut grammars = Vec::new();
    code_entries(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs"), &mut code, &mut grammars);
    let inputs = Inputs { bundled: FileTree::bundled(), project: stand_in_readers() };
    let catalog = match Catalog::load(&inputs, &Everything { code, grammars }) {
        Ok(c) => c,
        Err(issues) => {
            eprintln!("the bundled packs do not load ({} issues); first errors:", issues.len());
            for i in issues.errors().take(10) {
                eprintln!("  {i}");
            }
            std::process::exit(1);
        }
    };
    // A tool file the spec refuses is reported and left out, so the others still resolve.
    let tools: Vec<_> = catalog
        .tools()
        .filter(|t| match ToolSpec::from_tool(t) {
            Ok(_) => true,
            Err(e) => {
                eprintln!("left out: {e}");
                false
            }
        })
        .collect();
    let specs = match ToolSpecs::from_tools(tools) {
        Ok(s) => s,
        Err(errors) => {
            for e in &errors {
                eprintln!("spec: {e}");
            }
            std::process::exit(1);
        }
    };

    let mut vars: Vec<_> = std::env::vars_os().collect();
    vars.push(("FORGE_HOME".into(), home_dir.clone().into_os_string()));
    let world = World::new(Env::from_vars(vars, Some(project.clone()))).expect("world");
    let platform = Platform::current();
    let net = NetPolicy::decide(world.env.downloads(), NetPolicy::Allowed);
    let provisioner = Provisioner::new(
        ProvisionWorld { home: &world.home, http: &world.http, proc: &world.proc, specs: &specs, platform },
        net,
        ProvisionPolicy::default(),
    );
    let exposed = provisioner.path_dirs(specs.iter().map(|s| s.id()));
    let search = SearchPath::new(exposed, world.env.path_dirs());
    let versions = VersionCache::new(&world.home, VersionCachePolicy::default());
    let resolver = ToolResolver::new(
        ResolverParts { specs: &specs, provisioner, runner: ToolRunner::new(&world.proc, &search), versions: &versions, platform },
        ResolvePolicy::default(),
    );
    let unit = EmptyUnit(project);
    let mut table = ToolTable::new();
    for n in &names {
        let Ok(id) = ToolId::parse(n) else {
            eprintln!("{n}: not a tool id");
            continue;
        };
        match table.resolve(&resolver, &unit, &id) {
            Ok(r) => println!("{id}: {} {} ({}) {}", r.tool, r.version, r.provenance.as_str(), r.argv.join(" ")),
            Err(u) => println!("{id}: unavailable: {u}"),
        }
    }
    resolver.finish();
    for line in table.version_lines(&specs) {
        println!("  {line}");
    }
}
