//! Prints the plan of a directory: `cargo run -p forge-model --example plan -- <repo> [--all]`.
//!
//! A sanity check of forge-model against the bundled packs, not a Forge command: the inventory accepts every code
//! entry the packs declare (no pack code is compiled in here), and the ecosystem code below is a stand-in that
//! reads tables, lists and pins naively and no lock.

use std::collections::BTreeSet;
use std::path::PathBuf;

use forge_core::version::{Version, VersionRange};
use forge_core::world::World;
use forge_core::world::git::Listed;
use forge_model::ports::{CodeFailure, Declared, FormEntry, FormInput, Locked, WorkTree};
use forge_model::{
    Cause, Decisions, EcosystemCode, Gate, Inactive, PackState, Placement, Plan, ProjectFacts,
    Reason, RepoFiles, Verdict, Where,
};
use forge_packs::ids::DataName;
use forge_packs::model::code::kind;
use forge_packs::model::items::Level;
use forge_packs::{Catalog, CodeKind, CodeRef, Inputs, Inventory, PersonalConfig, ProjectConfig};
use serde_json::Value;

/// Every code entry and grammar the packs on disk declare.
struct Declared_ {
    code: Vec<(CodeKind, String)>,
    grammars: Vec<String>,
}

impl Inventory for Declared_ {
    fn code(&self) -> Vec<(CodeKind, String)> {
        self.code.clone()
    }

    fn grammars(&self) -> Vec<String> {
        self.grammars.clone()
    }

    fn data_schema(&self, _: &DataName) -> Option<Value> {
        Some(serde_json::json!({}))
    }

    fn check_ast_grep(&self, _: &str, _: &Value) -> Result<(), String> {
        Ok(())
    }
}

fn walk(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else {
            out.push(p);
        }
    }
}

fn inventory(packs: &std::path::Path) -> Declared_ {
    let mut files = Vec::new();
    walk(packs, &mut files);
    let mut code = Vec::new();
    let mut grammars = BTreeSet::new();
    for f in files {
        let name = f.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        let Ok(text) = std::fs::read_to_string(&f) else {
            continue;
        };
        let Ok(parsed) = forge_core::yaml::parse_strict(&text) else {
            continue;
        };
        if name == "pack.yaml" {
            for entry in parsed
                .value
                .get("code")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let kind = entry
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let Some(kind) = CodeKind::ALL.into_iter().find(|k| k.as_str() == kind) else {
                    continue;
                };
                if let Some(n) = entry.get("name").and_then(Value::as_str) {
                    code.push((kind, n.to_owned()));
                }
            }
        } else if name == "ecosystem.yaml" {
            for lang in parsed
                .value
                .get("languages")
                .and_then(Value::as_object)
                .into_iter()
                .flat_map(|m| m.values())
            {
                if let Some(g) = lang.get("grammar").and_then(Value::as_str) {
                    grammars.insert(g.to_owned());
                }
            }
        }
    }
    Declared_ {
        code,
        grammars: grammars.into_iter().collect(),
    }
}

/// A stand-in for the ecosystems' code: tables of ranges, lists of requirement strings, `name@version` pins.
struct Naive;

fn declared(spec: &str) -> Declared {
    let spec = spec.trim().trim_start_matches(['^', '~', '=']);
    match Version::parse(spec) {
        Ok(v) => Declared::Exact(v),
        Err(_) => VersionRange::parse(&spec.replace(',', " "))
            .map_or(Declared::Unreadable, Declared::Range),
    }
}

fn requirement(line: &str) -> Option<FormEntry> {
    let line = line.split('#').next()?.trim();
    let end = line
        .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')))
        .unwrap_or(line.len());
    let name = &line[..end];
    if name.is_empty() {
        return None;
    }
    let rest = line[end..].trim_start_matches(|c: char| c == '[' || c.is_whitespace());
    let rest = rest.split(';').next().unwrap_or_default();
    Some(FormEntry::Dependency {
        name: name.to_lowercase(),
        version: declared(rest),
    })
}

impl EcosystemCode for Naive {
    fn read_form(
        &self,
        _: &CodeRef<kind::Form>,
        input: FormInput<'_>,
    ) -> Result<Vec<FormEntry>, CodeFailure> {
        Ok(match input {
            FormInput::Value(Value::Object(m)) => m
                .iter()
                .map(|(k, v)| FormEntry::Dependency {
                    name: k.to_lowercase(),
                    version: v.as_str().map_or(Declared::Unreadable, declared),
                })
                .collect(),
            FormInput::Value(Value::Array(a)) => a
                .iter()
                .filter_map(Value::as_str)
                .filter_map(requirement)
                .collect(),
            FormInput::Value(Value::String(s)) => match s.split_once('@') {
                Some((m, v)) => vec![FormEntry::Pin {
                    manager: m.to_owned(),
                    version: declared(v.split('+').next().unwrap_or(v)),
                }],
                None => Vec::new(),
            },
            FormInput::Text(t) => t.lines().filter_map(requirement).collect(),
            FormInput::Value(_) => Vec::new(),
        })
    }

    fn read_lock(
        &self,
        reader: &CodeRef<kind::LockReader>,
        _: &str,
    ) -> Result<Vec<Locked>, CodeFailure> {
        Err(CodeFailure {
            message: format!("the example reads no lock ({})", reader.name()),
        })
    }

    fn normalise(&self, _: &CodeRef<kind::Names>, name: &str) -> String {
        name.to_lowercase().replace('_', "-")
    }
}

fn where_(at: &Where, plan: &Plan<'_, '_>) -> String {
    match at {
        Where::Everywhere => "everywhere".to_owned(),
        Where::Units(_) => at
            .dirs(plan.facts().units())
            .iter()
            .map(|d| if d.is_empty() { "." } else { d })
            .collect::<Vec<_>>()
            .join(", "),
    }
}

fn line(v: &Verdict<'_>, plan: &Plan<'_, '_>) -> String {
    v.deciding()
        .iter()
        .filter_map(|d| match &d.reason {
            Reason::Atom { atom, unit, seen } => {
                let u = plan.facts().units().get(*unit);
                Some(format!("{} at {u}: {seen}", atom.kind().as_str()))
            }
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let root = PathBuf::from(args.next().unwrap_or_else(|| ".".to_owned())).canonicalize()?;
    let all = args.any(|a| a == "--all");
    let world = World::from_process()?;
    let packs_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let catalog = match Catalog::load(&Inputs::with_project(&root)?, &inventory(&packs_dir)) {
        Ok(c) => c,
        Err(issues) => {
            for i in issues.errors().take(30) {
                eprintln!("{i}");
            }
            eprintln!("({} errors)", issues.errors().count());
            return Err("the packs do not load".into());
        }
    };
    let config = match std::fs::read(root.join("forge.yaml")) {
        Ok(bytes) => {
            ProjectConfig::parse(&catalog, "forge.yaml", &bytes).map_err(|i| format!("{i:?}"))?
        }
        Err(_) => ProjectConfig::default(),
    };
    let personal = PersonalConfig::default();
    let decisions = Decisions::new(&config, &personal)?;

    let paths = world
        .git
        .repo(&root)
        .ls_files(Listed::TrackedAndUntracked, &[])?;
    let files = RepoFiles::new(paths, Box::new(WorkTree::new(&root)));
    let code = Naive;
    let facts = ProjectFacts::gather(&catalog, &config, &code, files)?;
    let plan = Plan::build(&facts, &decisions, Level::Project);

    println!(
        "{} files, {} vendored directories",
        facts.files().paths().len(),
        facts.files().vendored().len()
    );
    for unit in facts.units().all() {
        let deps: usize = facts.deps(unit.id()).all().map(|(_, d)| d.len()).sum();
        println!(
            "unit {unit} ({:?}): {} files, {deps} dependencies",
            unit.kind(),
            unit.files().len()
        );
        for (name, value) in facts.facts_of(unit.id()) {
            if let forge_model::FactValue::Known {
                value,
                cause: forge_model::FactCause::Signal { rank, .. },
            } = value
            {
                println!("  fact {name} = {value} (signal {rank})");
            }
        }
    }
    for note in facts.notes() {
        println!("note {}: {}", note.file, note.message);
    }
    println!("\nactive packs:");
    for (id, state) in plan.activation().states() {
        match state {
            PackState::Active { at, cause } => {
                let why = match cause {
                    Cause::Condition(per_unit) => per_unit
                        .verdicts()
                        .iter()
                        .find(|(_, v)| v.holds())
                        .map(|(_, v)| line(v, &plan))
                        .unwrap_or_default(),
                    other => format!("{other:?}"),
                };
                println!("  {id} [{}] {why}", where_(at, &plan));
            }
            PackState::Inactive(Inactive::Condition(per_unit)) if all => {
                println!(
                    "  - {id}: {}",
                    per_unit.first().map(|v| line(v, &plan)).unwrap_or_default()
                );
            }
            PackState::Inactive(_) => {}
        }
    }
    let active = |p: &Placement<'_>| p.at().is_some();
    let rules: Vec<_> = plan.rules().filter(|r| active(&r.placement)).collect();
    println!(
        "\n{} rules active of {}:",
        rules.len(),
        plan.rules().count()
    );
    for r in &rules {
        let deferred = r
            .units
            .iter()
            .filter(|u| matches!(u.gate, Gate::Deferred(_)))
            .count();
        let at = r
            .placement
            .at()
            .map(|w| where_(w, &plan))
            .unwrap_or_default();
        let gate = if deferred > 0 {
            format!(" (gate judged when it runs in {deferred} units)")
        } else {
            String::new()
        };
        println!("  {} [{at}] {:?}{gate}", r.rule.id, r.binding.audience());
    }
    println!(
        "\n{} policies, {} norms, {} capabilities, {} setups active; {} tool_off entries",
        plan.policies().filter(|p| active(&p.placement)).count(),
        plan.norms().iter().filter(|n| active(&n.placement)).count(),
        plan.capabilities().filter(|c| active(&c.placement)).count(),
        plan.setups().filter(|s| active(&s.placement)).count(),
        plan.tool_off().len(),
    );
    Ok(())
}
