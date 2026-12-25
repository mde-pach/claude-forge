//! What pack code is given and what its answer becomes (08.56–08.65), with code of the test's own: no bundled
//! extension reads what it does not declare, and none breaks.

mod common;

use std::collections::BTreeMap;
use std::path::Path;

use common::Repo;
use forge_check::{AdviceLedger, ApprovedTests, Check, PackCode as _, Request, RunResult, ToolBench, UnitViews};
use forge_core::output::{Note, NoteKind};
use forge_core::version::Version;
use forge_model::EcosystemCode as _;
use forge_model::ports::ThisMachine;
use forge_packs::model::condition::{Condition, Run};
use forge_packs::model::items::{SandboxValue, SetupStep};
use forge_packs::model::package::PackageOf;
use forge_packs::model::support::Tool;
use forge_project::{SetupGround, Stages};
use forge_sdk::action::{
    ActionRequest, ActionResponse, Attribution, BaseRun, Candidate, CheckFn, Location, SameAs, Severity,
};
use forge_sdk::ecosystem::{PrepareInput, WriteDepsInput};
use forge_sdk::kind;
use forge_sdk::setup::SetupResponse;
use forge_sdk::types::{LanguageClients, LanguageConnection, ServerError, ServerLaunch, TypeServiceCode, Wire};
use forge_sdk::{Ports, Registry};
use forge_services::types::service::LanguageCode as _;
use forge_tools::UnitView;
use forge_tools::unit::EnvironmentRecord;
use serde_json::{Value, json};

/// The repository's root unit, without an environment.
struct Root(std::path::PathBuf);

impl UnitView for Root {
    fn root(&self) -> &Path {
        &self.0
    }
    fn dir(&self) -> &str {
        ""
    }
    fn environments(&self) -> &[EnvironmentRecord] {
        &[]
    }
    fn declares(&self, _: &Tool) -> bool {
        false
    }
    fn lacks(&self, _: &PackageOf) -> bool {
        true
    }
    fn holds(&self, _: &Condition<Run>) -> bool {
        false
    }
    fn manifest_version(&self, _: &Tool, _: &Path) -> Option<Version> {
        None
    }
}

impl UnitViews for Root {
    fn unit(&self, _: &str) -> &(dyn UnitView + Sync) {
        self
    }
    fn environments(&self) -> Vec<EnvironmentRecord> {
        Vec::new()
    }
}

/// One run on `request` of the pack's rules, and what the host says broke.
fn run(repo: &Repo, request: &Request) -> (RunResult, Vec<Note>) {
    repo.project().with(|stages| {
        let project = stages.project();
        let (plan, tools) = (stages.plan().expect("a plan"), stages.tools().expect("tools"));
        let units = Root(repo.root());
        let git = repo.world.git.repo(&units.0);
        let result = Check {
            plan,
            decisions: stages.decisions().expect("decisions"),
            settings: &project.config().expect("forge.yaml").settings,
            tools: &ToolBench::new(tools, tools.runner(), &units),
            servers: None,
            host: project.host(),
            approved: &ApprovedTests::new(),
            world: &repo.world,
            machine: &ThisMachine::new(&repo.world.env, &units.0),
            git: &git,
            repo: project.repository().map(|r| &r.id),
            only: None,
            ledger: &AdviceLedger::new(),
        }
        .run(request)
        .expect("a run");
        (result, project.host().failures())
    })
}

/// A pack with the `code` entries, an ecosystem reading `deps.json`, and `rules` over `*.txt`.
fn pack(code: Value, ecosystem: Option<Value>, rules: &[(&str, &str)]) -> Vec<(String, Value)> {
    let mut files = vec![("pack.yaml".to_owned(), json!({"description": "The pack under test.", "code": code}))];
    files.extend(ecosystem.map(|e| ("ecosystem.yaml".to_owned(), e)));
    files.extend(rules.iter().map(|(name, code)| {
        let rule = json!({
            "description": "The rule under test.",
            "scope": {"files": ["*.txt"]},
            "enforce": [{"run": code, "phase": "lint"}],
            "tests": {"match": [{"files": {"a.txt": "a"}}], "no_match": [{"files": {"a.md": "a"}}]},
        });
        (format!("rules/{name}.yaml"), rule)
    }));
    files
}

/// The data by which a `.json` file is read as JSON (03.59).
fn json_files() -> (String, Value) {
    ("data/config-formats.yaml".to_owned(), json!({"*.json": "json"}))
}

fn repo(files: &[(String, Value)], registry: Registry) -> Repo {
    let files: Vec<(&str, Value)> = files.iter().map(|(p, v)| (p.as_str(), v.clone())).collect();
    Repo::new(&files, registry)
}

/// Says what its request holds, as its one finding.
fn says(request: &ActionRequest, _: &Ports<'_>) -> ActionResponse {
    let undeclared = [
        request.role("undeclared").map(|_| ()).map_err(|e| e.to_string()),
        request.data.get::<Value>("undeclared").map(|_| ()).map_err(|e| e.to_string()),
        request.tool("undeclared").map(|_| ()).map_err(|e| e.to_string()),
    ];
    let held = json!({
        "roles": request.roles,
        "data": request.data.get::<Value>("declared").ok(),
        "undeclared": undeclared.map(|r| r.is_err()),
        "listing": request.listing,
        "dependencies": request.dependencies,
        "settings": request.settings,
    });
    let candidate = Candidate {
        location: Location::Nowhere(forge_sdk::action::Nowhere::Nowhere),
        message: held.to_string(),
        code: None,
        severity: Severity::Error,
        unread: false,
        same: None,
    };
    ActionResponse::ran(vec![candidate], Attribution::SelfAttributed)
}

/// 02.41: a rule names both `forge/<name>`, so a check does not take an engine function's name.
#[test]
#[should_panic(expected = "forge/lock-sync is a function of the engine")]
fn s02_41_a_check_does_not_take_the_name_of_an_engine_function() {
    let mut registry = Registry::new();
    forge_check::register(&mut registry);
    registry.add::<kind::Check>("lock-sync", CheckFn::Tree(says));
    let code = json!([{"kind": "check", "name": "lock-sync", "description": "Says what it is given."}]);
    repo(&pack(code, None, &[]), registry);
}

/// 08.57: the declared roles and data, and an error for another; 08.65: the listing without the excluded files, the
/// dependencies the facts read, and the pack's settings.
#[test]
fn s08_57_an_extension_is_given_what_its_entry_declares() {
    let mut registry = Registry::new();
    registry.add::<kind::Check>("says", CheckFn::Tree(says)).data::<BTreeMap<String, Value>>("declared");
    registry.add::<kind::Form>("names", |entry| {
        let names = entry.as_object().into_iter().flatten();
        names
            .map(|(name, _)| forge_sdk::ecosystem::Declared {
                name: name.clone(),
                version: forge_core::version::DepVersion::read("1"),
                range: None,
            })
            .collect()
    });
    let mut files = pack(
        json!([
            {"kind": "check", "name": "says", "description": "Says what it is given.", "roles": ["declared"], "data": ["declared"]},
            {"kind": "form", "name": "names", "description": "Names.", "shape": "table"},
        ]),
        Some(json!({
            "ecosystems": {"x": {}},
            "dependencies": [{"rank": 1, "ecosystem": "x", "files": "deps.json", "read": [{"key": "deps", "read_by": "names"}]}],
        })),
        &[("says", "forge/says")],
    );
    let role = |f: &str| json!({"description": "Files.", "files": [f]});
    files[0].1["settings"] = json!({"type": "object", "properties": {"word": {"type": "string"}}});
    files.push(("roles/declared.yaml".to_owned(), role("a.txt")));
    files.push(("roles/undeclared.yaml".to_owned(), role("b.txt")));
    let excluded = json!({"description": "Outputs.", "files": ["out/**"], "marks": ["excluded"]});
    files.push(("roles/outputs.yaml".to_owned(), excluded));
    files.push(("data/declared.yaml".to_owned(), json!({"entry": 1})));
    files.push(json_files());
    let repo = repo(&files, registry);
    repo.write("a.txt", "a\n");
    repo.write("b.txt", "b\n");
    repo.write("out/c.txt", "c\n");
    repo.write("deps.json", r#"{"deps": {"left": "1"}}"#);
    repo.write("forge.yaml", "settings:\n  packs: {word: here}\n");
    let (result, _) = run(&repo, &Request::FullReport);
    let message = &result.output.findings.first().unwrap_or_else(|| panic!("a finding: {:?}", result.output)).message;
    let held: Value = serde_json::from_str(message).expect("what it was given");
    assert_eq!(
        held,
        json!({
            "roles": {"declared": ["a.txt"]},
            "data": {"entry": 1},
            "undeclared": [true, true, true],
            "listing": ["a.txt", "b.txt", "deps.json", "forge.yaml"],
            "dependencies": {"x": {"left": "1.0.0"}},
            "settings": {"word": "here"},
        })
    );
}

/// An error in `b.txt`, attributed `by`.
fn in_b(by: Attribution) -> ActionResponse {
    let location = Location::Line { file: "b.txt".to_owned(), line: 1, column: None };
    let candidate = Candidate {
        location,
        message: "wrong".to_owned(),
        code: None,
        severity: Severity::Error,
        unread: false,
        same: None,
    };
    ActionResponse::ran(vec![candidate], by)
}

/// A commit's run on a change to `a.txt`, which leaves `b.txt` as it was.
fn changed(repo: &Repo) -> RunResult {
    repo.write("a.txt", "one\n");
    repo.write("b.txt", "one\n");
    repo.git(&["add", "."]);
    repo.git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "one"]);
    repo.write("a.txt", "two\n");
    repo.git(&["add", "."]);
    run(repo, &Request::Commit).0
}

/// 08.59: `attribution: self` is taken as it is; a `by-file` candidate in a file the change left as it was goes when the
/// base has it too, whatever other file it names (08.42).
#[test]
fn s08_59_a_response_is_attributed_as_it_says() {
    let mut registry = Registry::new();
    registry.add::<kind::Check>("own", CheckFn::Tree(|_, _| in_b(Attribution::SelfAttributed)));
    registry.add::<kind::Check>("by-file", CheckFn::Tree(|_, _| in_b(Attribution::ByFile)));
    registry.add::<kind::Check>(
        "both",
        CheckFn::Tree(|_, _| {
            let mut found = in_b(Attribution::ByFile);
            let files = vec!["b.txt".to_owned(), "a.txt".to_owned()];
            found.candidates.iter_mut().for_each(|c| c.location = Location::Files { files: files.clone() });
            found
        }),
    );
    let code =
        ["own", "by-file", "both"].map(|n| json!({"kind": "check", "name": n, "description": "An error in b.txt."}));
    let rules = [("own", "forge/own"), ("by-file", "forge/by-file"), ("both", "forge/both")];
    let result = changed(&repo(&pack(json!(code), None, &rules), registry));
    let rules: Vec<&str> = result.output.findings.iter().map(|f| f.rule.as_str()).collect();
    assert_eq!(rules, ["packs/own"], "{:?}", result.output);
}

/// 08.71: a by-key run whose run at the base breaks could not be compared; it does not say the base had nothing.
#[test]
fn s08_71_a_run_at_the_base_that_breaks_is_not_an_empty_one() {
    let mut registry = Registry::new();
    registry.add::<kind::Check>(
        "breaks-at-base",
        CheckFn::Tree(|request, _| {
            assert_ne!(std::fs::read_to_string(request.root.join("a.txt")).ok().as_deref(), Some("one\n"), "the base");
            let mut answer = in_b(Attribution::ByKey(BaseRun::OnTree));
            answer.candidates[0].same = Some(SameAs { key: "wrong".to_owned(), about: Vec::new() });
            answer
        }),
    );
    let code = json!([{"kind": "check", "name": "breaks-at-base", "description": "An error in b.txt."}]);
    let result = changed(&repo(&pack(code, None, &[("old", "forge/breaks-at-base")]), registry));
    assert!(result.output.findings.is_empty(), "{:?}", result.output);
    let notes: Vec<&str> = result.output.notes.iter().map(|n| n.text.as_str()).collect();
    assert!(
        matches!(notes[..], [n] if n.starts_with("could not be compared with HEAD")
            && n.ends_with("the check breaks-at-base broke; only what is about the changed files counts")),
        "{notes:?}"
    );
}

/// 08.60: pack code of each kind that breaks: its caller goes on, and a `forge-failure` note says which broke.
#[test]
fn s08_60_pack_code_that_breaks_is_a_note() {
    let mut registry = Registry::new();
    registry.add::<kind::Check>("breaks-check", CheckFn::Tree(|_, _| panic!("check")));
    registry.add::<kind::Form>("breaks-form", |_| panic!("form"));
    registry.add::<kind::LockReader>("breaks-lock", |_| panic!("lock"));
    registry.add::<kind::Names>("breaks-ecosystem", |_| panic!("names"));
    registry.add::<kind::Modules>("breaks-ecosystem", |_| panic!("modules"));
    registry.add::<kind::Probe>("breaks-ecosystem", |_, _| panic!("probe"));
    registry.add::<kind::Prepare>("breaks-ecosystem", |_, _| panic!("prepare"));
    registry.add::<kind::WriteDeps>("breaks-ecosystem", |_| panic!("write"));
    registry.add::<kind::SetupAction>("breaks-setup", |_, _| panic!("setup"));
    registry.add::<kind::SandboxValue>("breaks-sandbox", |_, _| panic!("sandbox"));
    registry.add::<kind::TypeService>("breaks-types", TypeServiceCode { start: |_, _, _| panic!("types") });
    let entry = |kind: &str, name: &str| json!({"kind": kind, "name": name, "description": "Breaks."});
    let mut code = [
        ("check", "breaks-check"),
        ("lock-reader", "breaks-lock"),
        ("names", "breaks-ecosystem"),
        ("modules", "breaks-ecosystem"),
        ("probe", "breaks-ecosystem"),
        ("prepare", "breaks-ecosystem"),
        ("write-deps", "breaks-ecosystem"),
        ("type-service", "breaks-types"),
        ("setup-action", "breaks-setup"),
        ("sandbox-value", "breaks-sandbox"),
    ]
    .map(|(k, n)| entry(k, n))
    .to_vec();
    code.push(json!({"kind": "form", "name": "breaks-form", "description": "Breaks.", "shape": "table"}));
    let ecosystem = json!({
        "ecosystems": {"x": {
            "code": "breaks-ecosystem",
            "manager": "x.pm",
            "environment": {"holds": ["mark"], "find": [{"dir": "*"}], "bin": "bin"},
        }},
        "dependencies": [{"rank": 1, "ecosystem": "x", "files": "deps.json", "read": [{"key": "deps", "read_by": "breaks-form"}]}],
        "facts": {"x.pm": "x"},
        "managers": {"x": {
            "ecosystem": "x", "says": "Use x.", "manifest": "deps.json",
            "locks": [{"file": "x.lock", "read_by": "breaks-lock"}],
        }},
    });
    let mut files = pack(json!(code), Some(ecosystem), &[("breaks", "forge/breaks-check")]);
    let extension = json!({"run": "forge/breaks-setup", "with": 1, "what": "break"});
    let setup = json!({"title": "Breaks", "order": 1, "when": {"files": ["a.txt"]}, "actions": [extension]});
    files.push(("setups/breaks/setup.yaml".to_owned(), setup));
    let policy = json!({"description": "Breaks.", "sandbox": [{"key": "network.allowUnixSockets", "value": "{breaks-sandbox}"}]});
    files.push(("policies/sandbox.yaml".to_owned(), policy));
    files.push(json_files());
    let repo = repo(&files, registry);
    repo.write("a.txt", "a\n");
    repo.write("deps.json", r#"{"deps": {"left": "1"}}"#);
    repo.write("x.lock", "");
    let (result, failures) = run(&repo, &Request::FullReport);
    let failed: Vec<&str> = result.output.notes.iter().map(|n| n.text.as_str()).collect();
    assert_eq!(failed, ["the check breaks-check broke"], "{:?}", result.output);
    assert!(failures.iter().all(|n| n.kind == NoteKind::ForgeFailure));
    let broke: Vec<&str> = failures.iter().map(|n| n.text.as_str()).collect();
    let facts = ["the form breaks-form broke", "the lock-reader breaks-lock broke"];
    assert_eq!(broke, facts);
    repo.project().with(|stages| asked(&repo, stages));
}

/// The kinds the facts and a run do not call, asked of the host.
fn asked(repo: &Repo, stages: &Stages<'_, '_>) {
    let host = stages.project().host();
    let eco = repo.catalog.ecosystems().ecosystems.values().next().expect("the ecosystem");
    let root = repo.root();
    assert!(host.probe(eco.probe.as_ref().expect("a probe"), &root).is_none());
    assert!(host.holding(eco.modules.as_ref().expect("modules"), &[]).names.is_empty());
    assert_eq!(host.normalise(eco.names.as_ref().expect("names"), "Left"), "Left");
    let broke: Vec<String> = host.failures().into_iter().map(|n| n.text).collect();
    assert_eq!(
        broke,
        ["the modules breaks-ecosystem broke", "the names breaks-ecosystem broke", "the probe breaks-ecosystem broke"]
    );
    let write = WriteDepsInput { deps: &[], files: &BTreeMap::new() };
    let written = host.write_deps(eco.write_deps.as_ref().expect("write-deps"), &write);
    assert_eq!(written, Err("the write-deps breaks-ecosystem broke".to_owned()));
    let copy = PrepareInput { root: &root, copy: &root, environments: &[] };
    let ready = host.prepare(eco.prepare.as_ref().expect("a prepare"), &copy);
    assert_eq!(ready, Err("the prepare breaks-ecosystem broke".to_owned()));
    let policy = repo.catalog.policies().next().expect("the policy");
    let SandboxValue::Found(value) = &policy.sandbox[0].value else { panic!("a sandbox value") };
    assert_eq!(host.sandbox_value(&repo.catalog, value), Err("the sandbox-value breaks-sandbox broke".to_owned()));
    let setup = repo.catalog.setups().next().expect("a setup");
    let SetupStep::Extension { code, value } = &setup.actions[0].step else { panic!("a setup action") };
    let (tools, units) = (stages.tools().expect("tools"), Root(root.clone()));
    let ground = SetupGround {
        plan: stages.plan().expect("a plan"),
        settings: &BTreeMap::new(),
        machine: &ThisMachine::new(&repo.world.env, &units.0),
        tools: &ToolBench::new(tools, tools.runner(), &units),
        repository: (&root, stages.project().repository().map(|r| &r.id)),
    };
    let proposed = host.setup(&ground, setup, code, ("", value));
    assert_eq!(proposed, SetupResponse::Failed("the setup-action breaks-setup broke".to_owned()));
    let server = json!({"name": "s", "language_ids": {}});
    let launch = ServerLaunch {
        root: root.clone(),
        folder: root.clone(),
        unit: String::new(),
        command: Vec::new(),
        env: BTreeMap::new(),
        server: serde_json::from_value(server).expect("a server"),
        settings: Value::Null,
        initialization: Value::Null,
        uninstalled: None,
        log: root.join("log"),
        files: Vec::new(),
    };
    let started = host.start("breaks-types", &launch, &NoClients).map(|_| ()).map_err(|e| e.to_string());
    assert!(started.as_ref().is_err_and(|e| e.contains("the type-service breaks-types broke")), "{started:?}");
}

/// Opens no language server.
struct NoClients;

impl LanguageClients for NoClients {
    fn start(&self, _: &ServerLaunch, _: Box<dyn Wire>) -> Result<Box<dyn LanguageConnection>, ServerError> {
        Err(ServerError::Failed("no server here".to_owned()))
    }
}
