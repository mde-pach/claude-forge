//! Applies the bundled packs to a temporary copy of a fixture project, twice, then removes what it wrote:
//! `cargo run -p forge-apply --example roundtrip -- [fixture dir]` (default `fixtures/samples/fastapi-app`).
//!
//! A sanity check of forge-apply, not a Forge command: every proposal is accepted, the inventory accepts every
//! code entry the packs declare, the ecosystem code is a naive stand-in, and Claude Code's directory and Forge's
//! home are temporary directories. It prints each change set and checks that the second apply has nothing to do
//! and that remove leaves every file as it was.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use forge_apply::desired::{
    HooksDir, Inputs as ApplyInputs, Reviewer, SandboxValues, SettingsTarget,
};
use forge_apply::{Actual, Bases, ChangeSet, Desired, Force, Record, build, diff, write};
use forge_core::version::{Version, VersionRange};
use forge_core::world::World;
use forge_core::world::env::Env;
use forge_core::world::home::RepoId;
use forge_model::ports::{CodeFailure, Declared, FormEntry, FormInput, Locked, WorkTree};
use forge_model::{Decisions, EcosystemCode, Plan, ProjectFacts, RepoFiles};
use forge_packs::ids::DataName;
use forge_packs::model::code::kind;
use forge_packs::model::items::{Level, Os};
use forge_packs::{Catalog, CodeKind, CodeRef, Inputs, Inventory, PersonalConfig, ProjectConfig};
use forge_tools::format::Unformatted;
use forge_tools::{ToolSpec, ToolSpecs};
use serde_json::Value;

type Error = Box<dyn std::error::Error>;

fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, base, out);
        } else if let Ok(rel) = p.strip_prefix(base) {
            out.push(rel.to_string_lossy().into_owned());
        }
    }
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let target = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir(&e.path(), &target)?;
        } else {
            std::fs::copy(e.path(), target)?;
        }
    }
    Ok(())
}

fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = Vec::new();
    walk(root, root, &mut files);
    files
        .into_iter()
        .filter_map(|f| std::fs::read(root.join(&f)).ok().map(|b| (f, b)))
        .collect()
}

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

fn inventory(packs: &Path) -> Declared_ {
    let mut files = Vec::new();
    walk(packs, packs, &mut files);
    let mut code = Vec::new();
    let mut grammars = BTreeSet::new();
    for f in files {
        let Ok(text) = std::fs::read_to_string(packs.join(&f)) else {
            continue;
        };
        let Ok(parsed) = forge_core::yaml::parse_strict(&text) else {
            continue;
        };
        if f.ends_with("pack.yaml") {
            for entry in parsed
                .value
                .get("code")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let k = entry
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if let (Some(kind), Some(n)) = (
                    CodeKind::ALL.into_iter().find(|x| x.as_str() == k),
                    entry.get("name").and_then(Value::as_str),
                ) {
                    code.push((kind, n.to_owned()));
                }
            }
        } else if f.ends_with("ecosystem.yaml") {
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

/// A stand-in for the ecosystems' code: tables of ranges, lists of requirement strings, no lock.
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
    Some(FormEntry::Dependency {
        name: name.to_lowercase(),
        version: declared(rest.split(';').next().unwrap_or_default()),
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

struct NoSandboxValues;

impl SandboxValues for NoSandboxValues {
    fn find(&self, code: &CodeRef<kind::SandboxValue>) -> Result<Vec<String>, String> {
        Err(format!("the example finds no {}", code.name()))
    }
}

fn print(title: &str, cs: &ChangeSet) {
    println!(
        "\n== {title}: {} change(s), {} drift",
        cs.changes().len(),
        cs.drift().len()
    );
    for c in cs.changes() {
        let edits: Vec<String> = c.edits.iter().map(|e| format!("{e:?}")).collect();
        let shown: String = edits.join("; ").chars().take(140).collect();
        println!(
            "  {} [{:?}, {:?}, {:?}] {shown}",
            c.path, c.ownership, c.audience, c.consent
        );
    }
    for d in cs.drift() {
        println!("  drift: {d}");
    }
    for n in cs.notices() {
        println!("  notice: {n:?}");
    }
    if cs.is_up_to_date() {
        println!("  forge: up to date");
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "an example: its own process's environment is its World"
)]
fn main() -> Result<(), Error> {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let fixture = std::env::args()
        .skip(1)
        .find(|a| !a.starts_with("--"))
        .map_or_else(
            || manifest.join("../../fixtures/samples/fastapi-app"),
            PathBuf::from,
        )
        .canonicalize()?;
    let tmp = std::env::temp_dir().join(format!("forge-apply-roundtrip-{}", std::process::id()));
    let root = tmp.join("project");
    let claude = tmp.join("claude");
    copy_dir(&fixture, &root)?;
    std::fs::create_dir_all(&claude)?;
    let before = snapshot(&root);

    let mut vars: Vec<_> = std::env::vars_os().collect();
    vars.push(("FORGE_HOME".into(), tmp.join("home").into_os_string()));
    let world = World::new(Env::from_vars(vars, Some(root.clone())))?;
    let catalog = Catalog::load(
        &Inputs::with_project(&root)?,
        &inventory(&manifest.join("../../packs")),
    )
    .map_err(|i| format!("the packs do not load: {} issues", i.len()))?;
    let config = ProjectConfig::default();
    let personal = PersonalConfig::default();
    let decisions = Decisions::new(&config, &personal)?;
    let mut paths = Vec::new();
    walk(&root, &root, &mut paths);
    let files = RepoFiles::new(paths, Box::new(WorkTree::new(&root)));
    let facts = ProjectFacts::gather(&catalog, &config, &Naive, files)?;
    let plan = Plan::build(&facts, &decisions, Level::Project);
    let tools: Vec<_> = catalog
        .tools()
        .filter(|t| ToolSpec::from_tool(t).is_ok())
        .collect();
    let specs =
        ToolSpecs::from_tools(tools).map_err(|e| format!("{} tool specs refused", e.len()))?;

    let bases = Bases::project(
        root.clone(),
        claude.clone(),
        world.home.machine_record(&RepoId::of_root(&root)?),
    );
    let plugins = BTreeSet::new();
    let versions = std::collections::BTreeMap::new();
    let inputs = ApplyInputs {
        tools: &specs,
        versions: &versions,
        settings: SettingsTarget::Shared,
        servers: &[],
        triggers: &[],
        os: if cfg!(target_os = "macos") {
            Os::Macos
        } else {
            Os::Linux
        },
        sandbox: &NoSandboxValues,
        user_plugins: &plugins,
        home: None,
        reviewer: Reviewer {
            model: "inherit".to_owned(),
            effort: "medium".to_owned(),
        },
        hooks_dir: HooksDir::Inside(".git/hooks".to_owned()),
    };
    let run = |title: &str| -> Result<ChangeSet, Error> {
        let actual = Actual::new(bases.clone());
        let built = build(&plan, &actual, &inputs)?;
        for w in &built.warnings {
            println!("  warning: {w}");
        }
        let (record, _) = Record::read(&bases)?;
        let cs = diff(&built.desired, &actual, &record, &Unformatted)?;
        print(title, &cs);
        write(&cs, &bases, Force::No)?;
        Ok(cs)
    };
    run("first apply")?;
    if let Ok(lock) = std::fs::read_to_string(bases.shared_record()) {
        println!("\n== forge.lock\n{lock}");
    }
    if std::env::args().any(|a| a == "--show") {
        for f in [".claude/settings.json", ".claude/rules/forge-python.md"] {
            if let Ok(t) = std::fs::read_to_string(root.join(f)) {
                println!("\n== {f}\n{t}");
            }
        }
    }
    let second = run("second apply")?;

    let actual = Actual::new(bases.clone());
    let (record, _) = Record::read(&bases)?;
    let cs = diff(
        &Desired::empty(Level::Project),
        &actual,
        &record,
        &Unformatted,
    )?;
    print("remove", &cs);
    write(&cs, &bases, Force::No)?;

    let after = snapshot(&root);
    let same = before == after;
    println!("\nsecond apply up to date: {}", second.is_up_to_date());
    println!("remove restored every file: {same}");
    if !same {
        for (f, b) in &after {
            if before.get(f) != Some(b) {
                println!("  differs: {f}");
                println!(
                    "--- before\n{}",
                    String::from_utf8_lossy(before.get(f).map_or(&[][..], Vec::as_slice))
                );
                println!("--- after\n{}", String::from_utf8_lossy(b));
            }
        }
        for f in before.keys().filter(|f| !after.contains_key(*f)) {
            println!("  missing: {f}");
        }
    }
    let left = snapshot(&claude);
    println!("Claude Code's directory left with {} file(s)", left.len());
    let _ = std::fs::remove_dir_all(&tmp);
    if second.is_up_to_date() && same && left.is_empty() {
        Ok(())
    } else {
        Err("the round trip is not clean".into())
    }
}
