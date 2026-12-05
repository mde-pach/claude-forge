//! `forge pack validate | test | dump` (02.58–02.67, 05.62–05.64, 11.38) and the published schemas.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use forge_capabilities::{
    Answers, DigestLimits, ModelSelector, Recording, SelectorConfig, SelectorHere, SelectorState, SelectorStore,
    run_cases,
};
use forge_capabilities::cases::CaseKind;
use forge_check::{AdviceLedger, ApprovedTests, Check, Disposition, Engine, Request, RuleRun, ToolBench};
use forge_core::ids::RuleId;
use forge_core::world::World;
use forge_core::world::git::Listed;
use forge_guard::{
    Act, Answer, BehaviourCounts, BehaviourState, CommandModels, Context as GuardContext, FileTool, Guard, Moment,
    Permissions, Surroundings, ToolCall, TurnChanges,
};
use forge_model::ports::WorkTree;
use forge_model::{Decisions, FactValue, Plan, ProjectFacts, RepoFiles};
use forge_packs::ids::{FactName, RoleName};
use forge_packs::model::items::{Capability, Level, Policy, Rule, RuleCase, ScopeFiles};
use forge_packs::model::values::FilePattern;
use forge_packs::{Catalog, FileTree, Inputs, Issue, IssueLevel, Origin, PersonalConfig, ProjectConfig};
use forge_sdk::Registry;
use forge_tools::provision::NetPolicy;
use serde_json::{Value, json};

use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::project::{PROJECT_FILE, inputs_with_dir, repository};
use crate::status::pretty;
use crate::wiring::{FactsUnits, ToolBase, machine};

/// The packs a pack command loads: the bundled ones, and the repository's when inside one.
fn inputs(world: &World, dir: Option<&Path>) -> Result<(Inputs, Option<PathBuf>), AppError> {
    if let Some(d) = dir {
        return Ok((inputs_with_dir(d)?, None));
    }
    match repository(world) {
        Ok(root) => Ok((Inputs::with_project(&root).map_err(|e| AppError::io(root.join(".forge"), e))?, Some(root))),
        Err(AppError::NotInRepository | AppError::NoGit) => Ok((Inputs::bundled_only(), None)),
        Err(e) => Err(e),
    }
}

fn issue_json(i: &Issue) -> Value {
    json!({"file": i.file, "pointer": i.pointer, "severity": i.level.as_str(), "message": i.message})
}

/// `forge pack validate [<dir>] [--json]`: every load issue and warning; exit 1 iff a load issue exists (02.58).
pub fn validate(ctx: &Context<'_>, dir: Option<&Path>, json: bool) -> Result<Exit, AppError> {
    let (inputs, _) = inputs(ctx.world, dir)?;
    let issues: Vec<Issue> = match Catalog::load(&inputs, &ctx.inventory()) {
        Ok(c) => c.warnings().iter().cloned().collect(),
        Err(issues) => issues.into_vec(),
    };
    let failed = issues.iter().any(|i| i.level == IssueLevel::Error);
    let mut out = String::new();
    for i in &issues {
        if json {
            out.push_str(&issue_json(i).to_string());
        } else {
            out.push_str(&format!("{}: {i}", i.level.as_str()));
        }
        out.push('\n');
    }
    ctx.out.print(&out)?;
    Ok(Exit::no_when(failed))
}

/// `forge pack schemas`: the published JSON Schemas, as `(path, schema)` (02 Formats).
pub fn schemas() -> Vec<(String, Value)> {
    forge_packs::schemas()
}

fn file_json(tree: &FileTree, root: Option<&Path>, p: &forge_packs::model::Provenance) -> Value {
    let shown = p.file.shown();
    let bytes = match p.file.origin() {
        forge_packs::Origin::Bundled => shown.strip_prefix("packs/").and_then(|s| tree.get(s)).map(|c| c.as_bytes().to_vec()),
        forge_packs::Origin::Project => root.and_then(|r| std::fs::read(r.join(shown)).ok()),
    };
    let text = bytes.map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let value = forge_core::yaml::parse_strict(&text).map(|p| p.value).unwrap_or(Value::Null);
    json!({"file": shown, "value": value})
}

/// `forge pack dump`: the loaded packs as one JSON object, each pack with its manifest and every item of every
/// kind (11.38).
pub fn dump(ctx: &Context<'_>) -> Result<Exit, AppError> {
    let (inputs, root) = inputs(ctx.world, None)?;
    let catalog = Catalog::load(&inputs, &ctx.inventory()).map_err(|i| AppError::Packs(i.into_vec()))?;
    let bundled = FileTree::bundled();
    let root = root.as_deref();
    let mut packs = serde_json::Map::new();
    for pack in catalog.packs() {
        let mine = |owner: &forge_packs::model::Owner| owner.pack() == Some(&pack.id);
        let of = |items: Vec<(&str, &forge_packs::model::Provenance)>| -> Value {
            Value::Object(
                items
                    .into_iter()
                    .filter(|(_, p)| mine(&p.owner))
                    .map(|(id, p)| (id.to_owned(), file_json(&bundled, root, p)))
                    .collect(),
            )
        };
        let entry = json!({
            "manifest": file_json(&bundled, root, &pack.provenance),
            "rules": of(catalog.rules().map(|r| (r.id.as_str(), &r.provenance)).collect()),
            "policies": of(catalog.policies().map(|r| (r.id.as_str(), &r.provenance)).collect()),
            "capabilities": of(catalog.capabilities().map(|r| (r.id.as_str(), &r.provenance)).collect()),
            "setups": of(catalog.setups().map(|r| (r.id.as_str(), &r.provenance)).collect()),
            "roles": of(catalog.roles().map(|r| (r.name.as_str(), &r.provenance)).collect()),
            "tools": of(catalog.tools().map(|r| (r.id.as_str(), &r.provenance)).collect()),
            "commands": of(catalog.commands().map(|r| (r.id.as_str(), &r.provenance)).collect()),
        });
        packs.insert(pack.id.to_string(), entry);
    }
    ctx.out.print(&format!("{}\n", pretty(&json!({ "packs": packs }))))?;
    Ok(Exit::Done)
}

// ---------------------------------------------------------------------------------------------------------------
// pack test

/// One case's result (02.67).
struct CaseLine {
    item: String,
    case: usize,
    expect: &'static str,
    passed: bool,
    detail: String,
}

impl CaseLine {
    fn json(&self) -> Value {
        json!({
            "item": self.item,
            "case": self.case,
            "expect": self.expect,
            "outcome": if self.passed { "pass" } else { "fail" },
            "detail": self.detail,
        })
    }
}

/// Whether the item `id` is named by `ids` (a pack names its subtree).
fn named(ids: &[String], id: &str) -> bool {
    ids.is_empty() || ids.iter().any(|n| id == n || id.starts_with(&format!("{n}/")))
}

/// Where `forge pack test`'s capability cases get their answers (05.62–05.64).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answering {
    /// From each capability's recording; no selector call.
    Replay,
    /// `--record`: only the named capabilities' cases, each asked of the configured selector and recorded.
    Record,
}

/// `forge pack test [--record] [<id>…] [--json]`: every case of every loaded rule, policy and capability (or of the
/// named packs and items); each failing case printed; exit 1 iff a case fails (02.62–02.67). With
/// [`Answering::Record`], only the named capabilities' cases run, and their answers are recorded.
pub fn test(ctx: &Context<'_>, ids: &[String], json: bool, answering: Answering) -> Result<Exit, AppError> {
    let world = ctx.world;
    let (inputs, root) = inputs(world, None)?;
    let catalog = Catalog::load(&inputs, &ctx.inventory()).map_err(|i| AppError::Packs(i.into_vec()))?;
    for id in ids {
        if catalog.decidable(id).ok().flatten().is_none() {
            return Err(AppError::UnknownId(id.clone()));
        }
    }
    let mut lines = Vec::new();
    if answering == Answering::Replay {
        let code = ctx.registry;
        let scratch = world.env.tmpdir().join(format!("forge-pack-test-{}", std::process::id()));
        let rules = RuleCases { ctx, catalog: &catalog, code, scratch: &scratch };
        for rule in catalog.rules().filter(|r| named(ids, r.id.as_str())) {
            lines.extend(rules.run(rule));
        }
        let _ = std::fs::remove_dir_all(&scratch);
        let models = CommandModels::from_catalog(&catalog).map_err(|e| AppError::Other(e.to_string()))?;
        for policy in catalog.policies().filter(|p| named(ids, p.id.as_str())) {
            lines.extend(policy_cases(&rules, &models, policy));
        }
        let _ = std::fs::remove_dir_all(&scratch);
    }
    let capabilities = CapabilityCases { ctx, inputs: &inputs, root: root.as_deref(), answering };
    lines.extend(capabilities.run(&catalog, ids));
    let failed = lines.iter().any(|l| !l.passed);
    let mut out = String::new();
    for l in &lines {
        if json {
            out.push_str(&l.json().to_string());
            out.push('\n');
        } else if !l.passed {
            out.push_str(&format!("FAIL {} {}[{}]: {}\n", l.item, l.expect, l.case, l.detail));
        }
    }
    if !json {
        let passed = lines.iter().filter(|l| l.passed).count();
        out.push_str(&format!("{passed} passed, {} failed\n", lines.len() - passed));
    }
    ctx.out.print(&out)?;
    Ok(Exit::no_when(failed))
}

/// The path a text case is written at: the rule's language's example path, else one its scope's first glob
/// matches (04.83).
pub(crate) fn case_path(catalog: &Catalog, rule: &Rule) -> String {
    let example = rule
        .scope
        .language
        .as_ref()
        .and_then(|l| catalog.ecosystems().languages.get(l))
        .and_then(|l| l.example.clone());
    let from_glob = match &rule.scope.files {
        ScopeFiles::Matching(p) => p.entries().iter().find_map(|e| match e {
            FilePattern::Glob { glob, .. } => Some(glob.as_str().to_owned()),
            FilePattern::Role { role, .. } => catalog.role(role).and_then(|r| r.files.patterns().next()),
        }),
        ScopeFiles::All => None,
    };
    let stem = example.as_deref().and_then(|e| Path::new(e).file_name()).map(|f| f.to_string_lossy().into_owned());
    match (from_glob, example) {
        (Some(g), example) => {
            let name = stem.unwrap_or_else(|| "example".to_owned());
            let g = g.trim_start_matches('/').replace("**/", "");
            if g.ends_with('/') {
                format!("{g}{name}")
            } else if g.contains('*') {
                let ext = Path::new(example.as_deref().unwrap_or("")).extension().map(|e| e.to_string_lossy().into_owned());
                let filled = g.replacen("**", "example", 1).replacen('*', "example", 1).replace('*', "");
                match ext {
                    Some(ext) if !filled.contains('.') => format!("{filled}.{ext}"),
                    _ => filled,
                }
            } else {
                g
            }
        }
        (None, Some(e)) => e,
        (None, None) => "example.txt".to_owned(),
    }
}

/// Writes `files` under `dir` (repository-relative paths).
fn write_files(dir: &Path, files: &BTreeMap<String, String>) -> std::io::Result<()> {
    for (rel, text) in files {
        let p = dir.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&p, text)?;
    }
    Ok(())
}

struct RuleCases<'a> {
    ctx: &'a Context<'a>,
    catalog: &'a Catalog,
    code: &'a Registry,
    scratch: &'a Path,
}

impl RuleCases<'_> {
    fn run(&self, rule: &Rule) -> Vec<CaseLine> {
        let cases = rule
            .tests
            .matching
            .iter()
            .enumerate()
            .map(|(i, c)| ("match", i, c))
            .chain(rule.tests.not_matching.iter().enumerate().map(|(i, c)| ("no_match", i, c)));
        cases
            .map(|(expect, i, case)| {
                let dir = self.scratch.join(format!("{}-{expect}-{i}", rule.id.as_str().replace('/', "-")));
                let (passed, detail) = match self.judge(rule, expect == "match", case, &dir) {
                    Ok(r) => r,
                    Err(e) => (false, e),
                };
                let _ = std::fs::remove_dir_all(&dir);
                CaseLine { item: rule.id.to_string(), case: i, expect, passed, detail }
            })
            .collect()
    }

    /// A turn-end run of the rule alone on a temporary repository (04.84).
    fn judge(&self, rule: &Rule, want: bool, case: &RuleCase, dir: &Path) -> Result<(bool, String), String> {
        let world = self.ctx.world;
        let (head, files) = match case {
            RuleCase::Text { text, .. } => {
                (BTreeMap::new(), BTreeMap::from([(case_path(self.catalog, rule), text.clone())]))
            }
            RuleCase::Fixture { head, files, .. } => (head.clone(), files.clone()),
        };
        let io = |e: std::io::Error| e.to_string();
        std::fs::create_dir_all(dir).map_err(io)?;
        let pack = rule.id.pack().map(|p| p.to_string()).unwrap_or_default();
        let config = format!("packs:\n  add: [{pack}]\ndecisions:\n  {}: project\n", rule.id);
        let mut committed = head;
        committed.insert(PROJECT_FILE.to_owned(), config.clone());
        write_files(dir, &committed).map_err(io)?;
        let git = world.git.repo(dir);
        let identity = ["-c", "user.name=forge", "-c", "user.email=forge@localhost"];
        git.run(&["init", "-q"]).map_err(|e| e.to_string())?;
        git.run(&["add", "-A"]).map_err(|e| e.to_string())?;
        let mut commit: Vec<&str> = identity.to_vec();
        commit.extend(["commit", "-q", "--no-verify", "-m", "head"]);
        git.run(&commit).map_err(|e| e.to_string())?;
        write_files(dir, &files).map_err(io)?;

        let parsed = ProjectConfig::parse(self.catalog, PROJECT_FILE, config.as_bytes())
            .map_err(|i| i.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "))?;
        let personal = PersonalConfig::default();
        let decisions = Decisions::new(&parsed, &personal).map_err(|e| e.to_string())?;
        let paths = git.ls_files(Listed::TrackedAndUntracked, &[]).map_err(|e| e.to_string())?;
        let repo_files = RepoFiles::new(paths, Box::new(WorkTree::new(dir)));
        let facts = ProjectFacts::gather(self.catalog, &parsed, self.code, repo_files).map_err(|e| e.to_string())?;
        let plan = Plan::build(&facts, &decisions, Level::Project);
        let repo = forge_core::world::home::RepoId::of_root(dir).map_err(io)?;
        let tools = ToolBase::new(world, self.catalog, repo.clone());
        let resolver = tools.resolver(NetPolicy::Allowed);
        let here = machine(world, dir);
        let units = FactsUnits::of(&plan, dir, &here);
        let bench = ToolBench::new(&resolver, &units, dir);
        let only = BTreeSet::from([rule.id.clone()]);
        let approved = ApprovedTests::new();
        let functions = Engine::new(self.catalog, self.code, &only, &approved);
        let repo_state = world.home.repo_state_dir(&repo);
        let ledger = AdviceLedger::new();
        let check = Check {
            plan: &plan,
            decisions: &decisions,
            settings: &parsed.settings,
            tools: &bench,
            registry: self.ctx.registry,
            functions: &functions,
            code: self.code,
            world,
            machine: &here,
            git: &git,
            repo_state: &repo_state,
            only: Some(&only),
            ledger: &ledger,
        };
        let result = check.run(&Request::TurnEnd { turn: None }).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_dir_all(&repo_state);
        if let Some(skip) = result.rule_runs.iter().find_map(|r| match &r.run {
            RuleRun::Skipped(s) if r.rule == rule.id => Some(format!("{s:?}")),
            _ => None,
        }) {
            return Ok((false, format!("skipped: {skip}")));
        }
        let mine = result.settlement.settled.iter().filter(|s| s.finding.rule == rule.id);
        let found: Vec<String> = mine
            .clone()
            .filter(|s| matches!(s.disposition, Disposition::Blocks | Disposition::Advice))
            .map(|s| s.finding.person_text())
            .collect();
        let errors = mine.filter(|s| s.disposition == Disposition::Blocks).count();
        let notes: Vec<String> = result.output.notes.iter().map(ToString::to_string).collect();
        Ok(if want {
            (!found.is_empty(), if found.is_empty() { format!("no finding; notes: {}", notes.join("; ")) } else { found.join("; ") })
        } else {
            (errors == 0, if errors == 0 { "no error".to_owned() } else { found.join("; ") })
        })
    }
}

/// A temporary repository's facts, as a guard reads its surroundings.
struct CaseSurroundings<'a, 'c> {
    facts: &'a ProjectFacts<'c>,
    root: &'a Path,
}

impl Surroundings for CaseSurroundings<'_, '_> {
    fn fact(&self, name: &FactName) -> Option<String> {
        match self.facts.repo_fact(name, self.facts.units().root().id()) {
            FactValue::Known { value, .. } => Some(value),
            FactValue::Unknown => None,
        }
    }

    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn is_executable(&self, path: &Path) -> bool {
        path.is_file()
    }

    fn turn_changes(&self) -> TurnChanges {
        TurnChanges::Unknown
    }

    fn has_role(&self, path: &str, role: &RoleName) -> bool {
        self.facts.roles().get(role).is_some_and(|r| r.matches(self.facts.files(), self.facts.units(), path))
    }

    fn role_is_empty(&self, role: &RoleName) -> bool {
        let files = self.facts.files().paths();
        !files.iter().any(|p| self.has_role(p, role))
            || !self.root.exists()
    }
}

struct NoCounts<'a>(&'a BTreeMap<String, BehaviourState>);

impl BehaviourCounts for NoCounts<'_> {
    fn state(&self, policy: &RuleId) -> BehaviourState {
        self.0.get(policy.as_str()).cloned().unwrap_or_default()
    }
}

/// One call of a policy case: the tool, its command text or its path.
struct CaseCall {
    tool: String,
    text: Option<String>,
    path: Option<String>,
    after: u64,
}

/// The calls of a case (04.126): `Tool(specifier)`, a command string, `{command, files}`, or a list of calls.
fn calls_of(v: &Value) -> (Vec<CaseCall>, BTreeMap<String, String>) {
    let bash = |t: &str| CaseCall { tool: ToolCall::SHELL.to_owned(), text: Some(t.to_owned()), path: None, after: 0 };
    match v {
        Value::String(t) => {
            let call = match t.split_once('(') {
                Some((tool, rest)) if t.ends_with(')') && tool.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') => {
                    let arg = rest[..rest.len() - 1].to_owned();
                    if tool == ToolCall::SHELL {
                        bash(&arg)
                    } else {
                        CaseCall { tool: tool.to_owned(), text: None, path: Some(arg), after: 0 }
                    }
                }
                _ => bash(t),
            };
            (vec![call], BTreeMap::new())
        }
        Value::Object(o) => {
            let files = o
                .get("files")
                .and_then(Value::as_object)
                .map(|f| f.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_owned())).collect())
                .unwrap_or_default();
            (vec![bash(ToolCall::command(v).unwrap_or_default())], files)
        }
        Value::Array(list) => {
            let calls = list
                .iter()
                .filter_map(|c| {
                    let after = c.get("after").and_then(Value::as_u64).unwrap_or(0);
                    if let Some(cmd) = ToolCall::command(c) {
                        return Some(CaseCall { after, ..bash(cmd) });
                    }
                    let tool = c.get("tool").and_then(Value::as_str)?;
                    let path = c.get("input").and_then(|i| ToolCall::paths(i).first().copied());
                    Some(CaseCall { tool: tool.to_owned(), text: None, path: path.map(str::to_owned), after })
                })
                .collect();
            (calls, BTreeMap::new())
        }
        _ => (Vec::new(), BTreeMap::new()),
    }
}

/// A policy's cases: its decider alone, run from a directory holding the case's files (04.126); `match` means
/// the policy decides the (last) call.
fn policy_cases(rc: &RuleCases<'_>, models: &CommandModels, policy: &Policy) -> Vec<CaseLine> {
    let (ctx, catalog, code, scratch) = (rc.ctx, rc.catalog, rc.code, rc.scratch);
    let guard = match Guard::new(models.clone(), [policy], Permissions::All) {
        Ok(g) => g,
        Err(e) => {
            return vec![CaseLine { item: policy.id.to_string(), case: 0, expect: "match", passed: false, detail: e.to_string() }];
        }
    };
    let cases = policy
        .tests
        .matching
        .iter()
        .enumerate()
        .map(|(i, c)| ("match", i, c))
        .chain(policy.tests.not_matching.iter().enumerate().map(|(i, c)| ("no_match", i, c)));
    let home = ctx.world.env.home_dir();
    cases
        .map(|(expect, i, case)| {
            let value = case.0.value();
            let (calls, files) = calls_of(value);
            let dir = scratch.join(format!("{}-{expect}-{i}", policy.id.as_str().replace('/', "-")));
            let result = (|| -> Result<bool, String> {
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                write_files(&dir, &files).map_err(|e| e.to_string())?;
                let config = ProjectConfig::default();
                let paths: Vec<String> = files.keys().cloned().collect();
                let facts = ProjectFacts::gather(catalog, &config, code, RepoFiles::new(paths, Box::new(WorkTree::new(&dir))))
                    .map_err(|e| e.to_string())?;
                let world = CaseSurroundings { facts: &facts, root: &dir };
                let gctx = GuardContext { root: &dir, cwd: &dir, home: home.as_deref(), world: &world };
                let mut states = BTreeMap::new();
                let mut now = Moment(1_000_000);
                let mut decided = false;
                for call in &calls {
                    now = now.after(call.after);
                    let line = call.text.as_ref().map(|t| guard.parse(t, &dir, home.as_deref()));
                    let act = match (&line, &call.path, FileTool::from_name(&call.tool)) {
                        (Some(l), _, _) => Act::Command(l),
                        (None, Some(p), Some(ft)) => Act::Files(ft, vec![p.as_str()]),
                        _ => Act::Other,
                    };
                    let d = guard.decide(&ToolCall { tool: &call.tool, act }, &gctx, &NoCounts(&states), now);
                    for e in d.effects {
                        states.insert(e.policy.to_string(), e.state);
                    }
                    decided = d.answer != Answer::NoOpinion;
                    now = now.after(1);
                }
                Ok(decided)
            })();
            let _ = std::fs::remove_dir_all(&dir);
            let want = expect == "match";
            let (passed, detail) = match result {
                Ok(decided) => (decided == want, format!("{value}: {}", if decided { "decided" } else { "not decided" })),
                Err(e) => (false, e),
            };
            CaseLine { item: policy.id.to_string(), case: i, expect, passed, detail }
        })
        .collect()
}

/// The capability cases of one `forge pack test` (05.62–05.64).
struct CapabilityCases<'a> {
    ctx: &'a Context<'a>,
    inputs: &'a Inputs,
    root: Option<&'a Path>,
    answering: Answering,
}

impl CapabilityCases<'_> {
    /// Every named capability's cases: replayed from its recording, or asked of the selector and recorded.
    fn run(&self, catalog: &Catalog, ids: &[String]) -> Vec<CaseLine> {
        let world = self.ctx.world;
        let caps: Vec<&Capability> = catalog.capabilities().filter(|c| named(ids, c.id.as_str())).collect();
        let fail_all = |detail: String| -> Vec<CaseLine> {
            caps.iter()
                .map(|c| CaseLine { item: c.id.to_string(), case: 0, expect: "selected", passed: false, detail: detail.clone() })
                .collect()
        };
        let config = match SelectorConfig::load(world.home.selector_configuration().as_deref()) {
            Ok(c) => c,
            Err(e) => return fail_all(e.to_string()),
        };
        let limits = DigestLimits::STANDARD;
        let state = match self.answering {
            Answering::Replay => None,
            Answering::Record => Some(SelectorStore::new(&world.home).state(&config.disclosure())),
        };
        let selector = match &state {
            Some(Ok(SelectorState::On(key))) => Some(ModelSelector::new(&config, key.clone(), &world.http)),
            _ => None,
        };
        let here = match (&selector, state) {
            (Some(s), _) => SelectorHere::On(s),
            (None, Some(Ok(SelectorState::Off(why)))) => SelectorHere::Off(why),
            (None, _) => SelectorHere::Off(forge_capabilities::OffReason::NoConsent),
        };
        let mut out = Vec::new();
        for cap in caps.iter().filter(|c| !c.selected.is_empty() || !c.not_selected.is_empty()) {
            let file = answers_file(cap);
            let replayed = match self.answering {
                Answering::Replay => self.recording(cap, &file),
                Answering::Record => None,
            };
            let answers = match (self.answering, &replayed) {
                (Answering::Record, _) => Answers::Record(here),
                (Answering::Replay, None) => Answers::Replay(None),
                (Answering::Replay, Some(Ok(r))) => Answers::Replay(Some(Ok(r))),
                (Answering::Replay, Some(Err(why))) => Answers::Replay(Some(Err(why.as_str()))),
            };
            let run = run_cases(cap, answers, &config, &limits);
            let written = match &run.recorded {
                Some(r) if !r.is_empty() => self.write(cap, &file, r),
                _ => Ok(()),
            };
            let mut counters: BTreeMap<&'static str, usize> = BTreeMap::new();
            for r in run.results {
                let expect = match r.kind {
                    CaseKind::Selected => "selected",
                    CaseKind::NotSelected => "not_selected",
                };
                let n = counters.entry(expect).or_default();
                let (passed, detail) = match &written {
                    Ok(()) => (r.passed(), r.to_string()),
                    Err(e) => (false, format!("{r}; the recording was not written: {e}")),
                };
                out.push(CaseLine { item: r.capability.to_string(), case: *n, expect, passed, detail });
                *n += 1;
            }
        }
        out
    }

    /// The capability's recording as loaded with its pack (`None` when it has none), or why it does not parse.
    fn recording(&self, cap: &Capability, file: &str) -> Option<Result<Recording, String>> {
        let (tree, rel) = match cap.provenance.file.origin() {
            Origin::Bundled => (&self.inputs.bundled, file.strip_prefix("packs/")?),
            Origin::Project => (&self.inputs.project, file.strip_prefix(".forge/")?),
        };
        let bytes = tree.get(rel)?;
        Some(Recording::parse(bytes.as_bytes()).map_err(|e| format!("{file} does not parse: {e}")))
    }

    /// Writes `recording` at `file` in the repository: a project capability's beside its file, a bundled one's in
    /// a Forge checkout's `packs/` (the next build embeds it).
    fn write(&self, cap: &Capability, file: &str, recording: &Recording) -> Result<(), String> {
        let root = self.root.ok_or("forge pack test --record runs in a repository")?;
        if cap.provenance.file.origin() == Origin::Bundled && !root.join(cap.provenance.file.shown()).is_file() {
            return Err(format!(
                "{} is a bundled capability: its answers are recorded in a Forge checkout, where {} is",
                cap.id,
                cap.provenance.file.shown()
            ));
        }
        let path = root.join(file);
        forge_core::fs::write_atomic(&path, &recording.to_bytes()).map_err(|e| e.to_string())
    }
}

/// A capability's recording beside its file, as shown: `<…>/capabilities/<name>.answers.json` (05.64).
fn answers_file(cap: &Capability) -> String {
    let shown = cap.provenance.file.shown();
    format!("{}.answers.json", shown.strip_suffix(".yaml").unwrap_or(shown))
}
