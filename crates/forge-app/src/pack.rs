//! `forge pack validate | test | dump` (02.58–02.67, 05.62–05.64, 11.38) and the published schemas.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use forge_capabilities::cases::CaseKind;
use forge_capabilities::{
    Answers, DigestLimits, ModelSelector, Recording, SelectorConfig, SelectorHere, SelectorState,
    SelectorStore, run_cases,
};
use forge_check::{
    AdviceLedger, ApprovedTests, Check, Disposition, Engine, Request, RuleRun, ToolBench, TurnStart,
};
use forge_core::hash::Sha256Hex;
use forge_core::ids::RuleId;
use forge_core::ids::{PathComponent, ToolId};
use forge_core::world::World;
use forge_core::world::git::Listed;
use forge_guard::{
    Act, Answer, BehaviourCounts, BehaviourState, CommandModels, Context as GuardContext, FileTool,
    Guard, Moment, Permissions, Surroundings, ToolCall, TurnChanges,
};
use forge_model::ports::WorkTree;
use forge_model::{
    Decisions, Effect, FactValue, Inactivity, Placement, Plan, ProjectFacts, RepoFiles,
};
use forge_packs::ids::EcosystemId;
use forge_packs::ids::{FactName, RoleName};
use forge_packs::model::condition::Atom;
use forge_packs::model::ecosystem::Ecosystem;
use forge_packs::model::items::{
    Capability, Enforcement, Level, Phase, Policy, Rule, RuleCase, ScopeFiles,
};
use forge_packs::model::values::{FilePattern, Polarity};
use forge_packs::{
    Catalog, FileTree, Inputs, Issue, IssueLevel, Origin, PersonalConfig, ProjectConfig,
};
use forge_sdk::Registry;
use forge_sdk::ecosystem::{TestPackage, WriteDepsInput, WrittenFile};
use forge_services::policy::WAITS;
use forge_services::server::{Place, ServerName};
use forge_services::types::client::TypesClient;
use forge_tools::provision::NetPolicy;
use forge_tools::resolve::ToolResolver;
use serde_json::{Value, json};

use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::project::{PROJECT_FILE, inputs_with_dir, repository};
use crate::servers::ProjectServers;
use crate::status::pretty;
use crate::wiring::{FactsUnits, ToolBase, ToolsConfigured, machine};

/// The packs a pack command loads: the bundled ones, and the repository's when inside one.
fn inputs(world: &World, dir: Option<&Path>) -> Result<(Inputs, Option<PathBuf>), AppError> {
    if let Some(d) = dir {
        return Ok((inputs_with_dir(d)?, None));
    }
    match repository(world) {
        Ok(root) => Ok((
            Inputs::with_project(&root).map_err(|e| AppError::io(root.join(".forge"), e))?,
            Some(root),
        )),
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
        forge_packs::Origin::Bundled => shown
            .strip_prefix("packs/")
            .and_then(|s| tree.get(s))
            .map(|c| c.as_bytes().to_vec()),
        forge_packs::Origin::Project => root.and_then(|r| std::fs::read(r.join(shown)).ok()),
    };
    let text = bytes
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let value = forge_core::yaml::parse_strict(&text)
        .map(|p| p.value)
        .unwrap_or(Value::Null);
    json!({"file": shown, "value": value})
}

/// `forge pack dump`: the loaded packs as one JSON object, each pack with its manifest and every item of every
/// kind (11.38).
pub fn dump(ctx: &Context<'_>) -> Result<Exit, AppError> {
    let (inputs, root) = inputs(ctx.world, None)?;
    let catalog =
        Catalog::load(&inputs, &ctx.inventory()).map_err(|i| AppError::Packs(i.into_vec()))?;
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
    ctx.out
        .print(&format!("{}\n", pretty(&json!({ "packs": packs }))))?;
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
    /// How long the case ran (0 for a case that did not get to run).
    ms: u64,
}

impl CaseLine {
    fn json(&self) -> Value {
        json!({
            "item": self.item,
            "case": self.case,
            "expect": self.expect,
            "outcome": if self.passed { "pass" } else { "fail" },
            "detail": self.detail,
            "ms": self.ms,
        })
    }
}

/// Whether the item `id` is named by `ids` (a pack names its subtree).
fn named(ids: &[String], id: &str) -> bool {
    ids.is_empty()
        || ids
            .iter()
            .any(|n| id == n || id.starts_with(&format!("{n}/")))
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
pub fn test(
    ctx: &Context<'_>,
    ids: &[String],
    json: bool,
    answering: Answering,
) -> Result<Exit, AppError> {
    let world = ctx.world;
    let (inputs, root) = inputs(world, None)?;
    let catalog =
        Catalog::load(&inputs, &ctx.inventory()).map_err(|i| AppError::Packs(i.into_vec()))?;
    for id in ids {
        if catalog.decidable(id).ok().flatten().is_none() {
            return Err(AppError::UnknownId(id.clone()));
        }
    }
    let began = std::time::Instant::now();
    let mut tally = Tally {
        json,
        passed: 0,
        failed: 0,
        closed: false,
    };
    if answering == Answering::Replay {
        let code = ctx.registry;
        let scratch = world
            .env
            .tmpdir()
            .join(format!("forge-pack-test-{}", std::process::id()));
        std::fs::create_dir_all(&scratch).map_err(|e| AppError::io(scratch.clone(), e))?;
        // The type service finds its repository through its working directory, resolved (`/var` → `/private/var`
        // on macOS): the case repositories are named as resolved, or the paths in its fingerprint never agree.
        let scratch =
            std::fs::canonicalize(&scratch).map_err(|e| AppError::io(scratch.clone(), e))?;
        let rules = RuleCases {
            world,
            catalog: &catalog,
            code,
            exe: ctx.exe,
            scratch: &scratch,
            installs: Mutex::default(),
        };
        let named_rules: Vec<&Rule> = catalog
            .rules()
            .filter(|r| named(ids, r.id.as_str()))
            .collect();
        rules.run(&named_rules, &mut |l| tally.emit(ctx, &l));
        let models =
            CommandModels::from_catalog(&catalog).map_err(|e| AppError::Other(e.to_string()))?;
        for policy in catalog.policies().filter(|p| named(ids, p.id.as_str())) {
            for l in policy_cases(ctx, &rules, &models, policy) {
                tally.emit(ctx, &l);
            }
        }
        let _ = std::fs::remove_dir_all(&scratch);
    }
    let capabilities = CapabilityCases {
        ctx,
        inputs: &inputs,
        root: root.as_deref(),
        answering,
    };
    for l in capabilities.run(&catalog, ids) {
        tally.emit(ctx, &l);
    }
    if tally.closed {
        return Err(AppError::StdoutClosed);
    }
    let summary = format!(
        "{} passed, {} failed in {} s",
        tally.passed,
        tally.failed,
        began.elapsed().as_secs()
    );
    if json {
        ctx.out.tell(&summary);
    } else {
        ctx.out.print(&format!("{summary}\n"))?;
    }
    Ok(Exit::no_when(tally.failed > 0))
}

/// The cases reported so far: each printed as it ends (02.66, 02.67), and counted for the summary.
struct Tally {
    json: bool,
    passed: usize,
    failed: usize,
    closed: bool,
}

impl Tally {
    fn emit(&mut self, ctx: &Context<'_>, l: &CaseLine) {
        if l.passed {
            self.passed += 1;
        } else {
            self.failed += 1;
        }
        let text = if self.json {
            format!("{}\n", l.json())
        } else if !l.passed {
            format!("FAIL {} {}[{}]: {}\n", l.item, l.expect, l.case, l.detail)
        } else {
            return;
        };
        if !self.closed && ctx.out.print(&text).is_err() {
            self.closed = true;
        }
    }
}

/// The path a text case is written at (04.83): a path the rule's scope holds, with the language's test extension.
/// Each positive scope entry (a glob, or a role's patterns) is filled to a concrete path: its first brace
/// alternative, `**/` dropped, `*` and `?` filled; with a language and no extension, its example extension added.
/// The first such path the scope holds wins; with no scope entry, `example.<ext>`.
pub(crate) fn case_path(catalog: &Catalog, rule: &Rule) -> Result<String, String> {
    let language = rule
        .scope
        .language
        .as_ref()
        .and_then(|l| catalog.ecosystems().languages.get(l));
    let ext = language.and_then(|l| l.example.clone());
    let positive: Vec<String> = match &rule.scope.files {
        ScopeFiles::Matching(p) => p
            .entries()
            .iter()
            .flat_map(|e| match e {
                FilePattern::Glob {
                    polarity: Polarity::Include,
                    glob,
                    ..
                } => vec![glob.as_str().to_owned()],
                FilePattern::Role {
                    polarity: Polarity::Include,
                    role,
                } => catalog
                    .role(role)
                    .map(|r| r.files.patterns().filter(|g| !g.starts_with('!')).collect())
                    .unwrap_or_default(),
                FilePattern::Glob { .. } | FilePattern::Role { .. } => Vec::new(),
            })
            .collect(),
        ScopeFiles::All => Vec::new(),
    };
    let named = |name: &str| match &ext {
        Some(e) => format!("{name}.{e}"),
        None => name.to_owned(),
    };
    if positive.is_empty() {
        return Ok(named("example"));
    }
    let in_language = |path: &str| {
        language.is_none_or(|l| {
            let file = path.rsplit('/').next().unwrap_or(path);
            l.files.is_match(path) || l.files.is_match(file)
        })
    };
    let in_scope = |path: &str| match &rule.scope.files {
        ScopeFiles::Matching(p) => p.entries().iter().all(|e| match e {
            FilePattern::Glob {
                polarity: Polarity::Exclude,
                glob,
                ..
            } => !glob.is_match(path),
            _ => true,
        }),
        ScopeFiles::All => true,
    };
    let mut candidates: Vec<String> = positive
        .iter()
        .flat_map(|g| alternatives(g))
        .map(|g| fill(&g, ext.as_deref()))
        .collect();
    candidates.dedup();
    candidates
        .iter()
        .find(|c| in_scope(c) && in_language(c))
        .cloned()
        .ok_or_else(|| {
            format!(
                "no path in the rule's scope for a text case (tried {}); give the case a path or files",
                candidates.join(", ")
            )
        })
}

/// A glob filled to one concrete path: braces to their first alternative, `**/` dropped, `*` to `example`, `?` to
/// `x`, a class to its first character; a trailing `/` or `**` gets `example`; a last segment without an extension
/// gets `ext`.
fn fill(glob: &str, ext: Option<&str>) -> String {
    let mut out = String::new();
    let mut chars = glob.trim_start_matches('/').chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' => {
                let mut depth = 1;
                let mut body = String::new();
                for d in chars.by_ref() {
                    depth += match d {
                        '{' => 1,
                        '}' => -1,
                        _ => 0,
                    };
                    if depth == 0 {
                        break;
                    }
                    body.push(d);
                }
                out.push_str(&first_alternative(&body));
            }
            '[' => {
                let mut class = String::new();
                for d in chars.by_ref() {
                    if d == ']' && !class.is_empty() {
                        break;
                    }
                    class.push(d);
                }
                out.push(
                    class
                        .trim_start_matches(['!', '^'])
                        .chars()
                        .next()
                        .unwrap_or('x'),
                );
            }
            _ => out.push(c),
        }
    }
    let mut path = fill_inner(&out);
    if path.is_empty() || path.ends_with('/') {
        path.push_str("example");
    }
    let last = path.rsplit('/').next().unwrap_or(&path);
    if let Some(e) = ext {
        if !last.contains('.') {
            path.push('.');
            path.push_str(e);
        } else if let Some(stem) = path.strip_suffix(".example") {
            path = format!("{stem}.{e}");
        }
    }
    path
}

/// Every brace-free glob a glob's brace sets stand for, in order (at most 64).
fn alternatives(glob: &str) -> Vec<String> {
    let Some(open) = glob.find('{') else {
        return vec![glob.to_owned()];
    };
    let mut depth = 0;
    let mut close = None;
    let mut cuts = Vec::new();
    for (i, c) in glob[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(open + i);
                    break;
                }
            }
            ',' if depth == 1 => cuts.push(open + i),
            _ => {}
        }
    }
    let Some(close) = close else {
        return vec![glob.to_owned()];
    };
    let mut bounds = vec![open];
    bounds.extend(cuts);
    bounds.push(close);
    let (before, after) = (&glob[..open], &glob[close + 1..]);
    let mut out = Vec::new();
    for w in bounds.windows(2) {
        let alt = &glob[w[0] + 1..w[1]];
        for rest in alternatives(&format!("{before}{alt}{after}")) {
            if out.len() < 64 {
                out.push(rest);
            }
        }
    }
    out
}

/// A brace set's first top-level alternative, its own braces resolved the same way.
fn first_alternative(body: &str) -> String {
    let mut depth = 0;
    let mut first = String::new();
    for c in body.chars() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            ',' if depth == 0 => break,
            _ => {}
        }
        first.push(c);
    }
    if first.contains('{') {
        let open = first.find('{').unwrap_or(0);
        let close = first.rfind('}').unwrap_or(first.len() - 1);
        format!(
            "{}{}{}",
            &first[..open],
            first_alternative(&first[open + 1..close]),
            &first[close + 1..]
        )
    } else {
        first
    }
}

/// `**` and `*`/`?` of a brace-free glob filled.
fn fill_inner(glob: &str) -> String {
    let mut g = glob.replace("**/", "");
    if g.ends_with("/**") {
        g.truncate(g.len() - 2);
    }
    if g == "**" {
        g.clear();
    }
    g.replace("**", "example")
        .replace('*', "example")
        .replace('?', "x")
}

/// The case project's `forge.yaml`: the case's own (when it has one), with the rule's pack and the packs its
/// conditions name added (04.84) and the rule decided `project`. Written as JSON, which is YAML.
fn case_config(rule: &Rule, own: Option<&str>) -> Result<String, String> {
    let mut config = match own {
        Some(text) => {
            forge_core::yaml::parse_strict(text)
                .map_err(|e| format!("{PROJECT_FILE}: {e}"))?
                .value
        }
        None => json!({}),
    };
    let obj = config
        .as_object_mut()
        .ok_or_else(|| format!("{PROJECT_FILE}: not a mapping"))?;
    let mut packs: Vec<String> = rule.id.pack().map(|p| p.to_string()).into_iter().collect();
    let conditions =
        std::iter::once(&rule.when).chain(rule.enforce.iter().filter_map(enforcement_when));
    for when in conditions {
        for atom in when.atoms() {
            if let Atom::Packs(named) = atom {
                packs.extend(named.iter().map(ToString::to_string));
            }
        }
    }
    let section = obj.entry("packs").or_insert_with(|| json!({}));
    let section = section
        .as_object_mut()
        .ok_or_else(|| format!("{PROJECT_FILE}: packs is not a mapping"))?;
    let add = section.entry("add").or_insert_with(|| json!([]));
    let list = add
        .as_array_mut()
        .ok_or_else(|| format!("{PROJECT_FILE}: packs.add is not a list"))?;
    for p in packs {
        if !list.iter().any(|v| v.as_str() == Some(&p)) {
            list.push(Value::String(p));
        }
    }
    let decisions = obj.entry("decisions").or_insert_with(|| json!({}));
    let decisions = decisions
        .as_object_mut()
        .ok_or_else(|| format!("{PROJECT_FILE}: decisions is not a mapping"))?;
    decisions
        .entry(rule.id.to_string())
        .or_insert_with(|| json!("project"));
    Ok(format!("{config}\n"))
}

/// An enforcement's own run-time condition.
fn enforcement_when(
    e: &forge_packs::model::items::Enforcement,
) -> Option<&forge_packs::model::condition::Condition<forge_packs::model::condition::Run>> {
    match e {
        forge_packs::model::items::Enforcement::Run(r) => Some(&r.when),
        _ => None,
    }
}

/// Why the rule `id` is active nowhere in `plan`; `None` when it is active.
fn inactive(plan: &Plan<'_, '_>, id: &RuleId) -> Option<String> {
    let Some(r) = plan.rules().find(|r| &r.rule.id == id) else {
        return Some("it is not in the plan".to_owned());
    };
    match &r.placement {
        Placement::Active { .. } => None,
        Placement::Inactive(Inactivity::PackInactive(p)) => {
            Some(format!("its pack {p} is not active"))
        }
        Placement::Inactive(Inactivity::Condition(_)) => {
            Some("its pack's condition holds in no unit".to_owned())
        }
        Placement::Inactive(Inactivity::Replaced(_)) => {
            Some("items replacing it cover every unit".to_owned())
        }
    }
}

/// The values a type-service tool's test project files are filled with.
struct Fill {
    dependencies: serde_json::Map<String, Value>,
    types: Vec<Value>,
    requirements: String,
}

impl Fill {
    fn text(&self, t: &str) -> String {
        t.replace("{requirements}", &self.requirements)
    }

    fn json(&self, v: &Value) -> Value {
        match v {
            Value::String(s) if s == "{dependencies}" => Value::Object(self.dependencies.clone()),
            Value::String(s) if s == "{types}" => Value::Array(self.types.clone()),
            Value::String(s) => Value::String(self.text(s)),
            Value::Array(a) => Value::Array(a.iter().map(|x| self.json(x)).collect()),
            Value::Object(o) => {
                Value::Object(o.iter().map(|(k, x)| (k.clone(), self.json(x))).collect())
            }
            other => other.clone(),
        }
    }
}

/// How long installing a case project's packages may take.
const INSTALL_TIMEOUT: Duration = Duration::from_secs(600);

/// The hex digits of a test project's hash in its directory name.
const TEST_PROJECT_HASH_LEN: usize = 16;

/// Written last into a test project: it holds the install's key, and its presence means the install completed.
const INSTALLED_MARKER: &str = ".forge-installed";

/// An installed environment of a case's packages: its directory name in a project, and where it is.
struct Installed {
    dir: String,
    at: PathBuf,
}

/// Links each installed environment into the case repository (a case that writes that directory itself keeps
/// its own), left out of git's listing through `.git/info/exclude`.
fn link_environments(dir: &Path, installed: &[Installed]) -> std::io::Result<()> {
    let mut exclude = String::new();
    for i in installed {
        let link = dir.join(&i.dir);
        if link.symlink_metadata().is_err() {
            std::os::unix::fs::symlink(&i.at, &link)?;
            exclude.push_str(&format!("/{}\n", i.dir));
        }
    }
    if !exclude.is_empty() {
        let info = dir.join(".git").join("info");
        std::fs::create_dir_all(&info)?;
        let file = info.join("exclude");
        let mut text = std::fs::read_to_string(&file).unwrap_or_default();
        text.push_str(&exclude);
        std::fs::write(file, text)?;
    }
    Ok(())
}

/// Writes `files` under `dir` (repository-relative paths).
fn write_files(dir: &Path, files: &BTreeMap<String, String>) -> std::io::Result<()> {
    for (rel, text) in files {
        let p = dir.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // a file already holding the text is left as it is (a type service watching it sees no change)
        if std::fs::read(&p).is_ok_and(|b| b == text.as_bytes()) {
            continue;
        }
        std::fs::write(&p, text)?;
    }
    Ok(())
}

/// Removes what `dir` (at `rel` in the repository) holds but `next` does not write with the same text, and the
/// directories left empty; the top-level names `keep` names stay. Whether `dir` is left empty.
fn prune(
    dir: &Path,
    rel: &str,
    next: &BTreeMap<String, String>,
    keep: &dyn Fn(&str) -> bool,
) -> std::io::Result<bool> {
    let mut empty = true;
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        if rel.is_empty() && keep(&name) {
            empty = false;
            continue;
        }
        let p = entry.path();
        let meta = p.symlink_metadata()?;
        if meta.is_dir() {
            if prune(&p, &path, next, keep)? {
                std::fs::remove_dir(&p)?;
            } else {
                empty = false;
            }
        } else if meta.is_file()
            && next
                .get(&path)
                .is_some_and(|t| std::fs::read(&p).is_ok_and(|b| b == t.as_bytes()))
        {
            empty = false;
        } else {
            std::fs::remove_file(&p)?;
        }
    }
    Ok(empty)
}

/// A rule case made ready to run: its committed head, its change, its installed environments, and the repository it
/// shares with the cases of its language and declared packages (R194).
struct Prepared<'r> {
    rule: &'r Rule,
    expect: &'static str,
    index: usize,
    code: Option<String>,
    head: BTreeMap<String, String>,
    files: BTreeMap<String, String>,
    installed: Vec<Installed>,
    /// The repository it runs in: its language, declared packages and installs; `None`: a fresh one of its own
    /// (the case has its own `forge.yaml` or packs).
    shared: Option<String>,
}

/// The rule cases of one `forge pack test` (04.83, 04.84).
struct RuleCases<'a> {
    world: &'a World,
    catalog: &'a Catalog,
    code: &'a Registry,
    exe: &'a Path,
    scratch: &'a Path,
    /// One lock per test project being installed: two cases with the same packages install them once.
    installs: Mutex<BTreeMap<String, Arc<Mutex<()>>>>,
}

/// The most cases one case repository runs: a larger group is split over several repositories (each with its own
/// type services) so that the workers share it.
const CASES_PER_REPOSITORY: usize = 32;

/// What a pool's worker does with one item: the lines it sends go to the pool's `emit`.
type Work<'w, T> = dyn Fn(T, &dyn Fn(CaseLine)) + Sync + 'w;

/// Runs `work` on each of `items` on `workers` threads, the next item to the first free worker; each line a worker
/// sends is handed to `emit` on this thread as it comes.
fn pool<T: Send>(
    items: Vec<T>,
    workers: usize,
    work: &Work<'_, T>,
    emit: &mut dyn FnMut(CaseLine),
) {
    let queue = Mutex::new(std::collections::VecDeque::from(items));
    let (tx, rx) = std::sync::mpsc::channel::<CaseLine>();
    std::thread::scope(|s| {
        for _ in 0..workers {
            let (tx, queue) = (tx.clone(), &queue);
            s.spawn(move || {
                let send = |l: CaseLine| {
                    let _ = tx.send(l);
                };
                loop {
                    let next = queue.lock().ok().and_then(|mut q| q.pop_front());
                    match next {
                        Some(item) => work(item, &send),
                        None => break,
                    }
                }
            });
        }
        drop(tx);
        for line in rx {
            emit(line);
        }
    });
}

impl RuleCases<'_> {
    /// The cases of `rules`, each line handed to `emit` as its case ends (in no set order). The cases of one
    /// language and set of declared packages share a repository, run in sequence there with one type service per
    /// unit; a large group is split over several repositories; the repositories run on a pool of workers, one per
    /// core (R194).
    fn run(&self, rules: &[&Rule], emit: &mut dyn FnMut(CaseLine)) {
        let workers = std::thread::available_parallelism().map_or(4, std::num::NonZeroUsize::get);
        let mut all: Vec<(&Rule, &'static str, usize, &RuleCase)> = Vec::new();
        for rule in rules {
            let matching = rule
                .tests
                .matching
                .iter()
                .enumerate()
                .map(|(i, c)| (*rule, "match", i, c));
            let not = rule
                .tests
                .not_matching
                .iter()
                .enumerate()
                .map(|(i, c)| (*rule, "no_match", i, c));
            all.extend(matching.chain(not));
        }
        // Prepared on the pool too: a case's installs may take a while.
        let prepared: Mutex<Vec<Prepared<'_>>> = Mutex::default();
        let chunks: Vec<Vec<_>> = all.chunks(16).map(<[_]>::to_vec).collect();
        pool(
            chunks,
            workers,
            &|chunk, send| {
                for (rule, expect, index, case) in chunk {
                    match self.prepare(rule, expect, index, case) {
                        Ok(p) => {
                            if let Ok(mut v) = prepared.lock() {
                                v.push(p);
                            }
                        }
                        Err(detail) => send(CaseLine {
                            item: rule.id.to_string(),
                            case: index,
                            expect,
                            passed: false,
                            detail,
                            ms: 0,
                        }),
                    }
                }
            },
            emit,
        );
        let mut groups: BTreeMap<String, Vec<Prepared<'_>>> = BTreeMap::new();
        let mut shards: Vec<Vec<Prepared<'_>>> = Vec::new();
        for p in prepared.into_inner().unwrap_or_default() {
            match p.shared.clone() {
                Some(key) => groups.entry(key).or_default().push(p),
                None => shards.push(vec![p]),
            }
        }
        for mut group in groups.into_values() {
            group.sort_by(|a, b| {
                (a.rule.id.as_str(), a.expect, a.index).cmp(&(
                    b.rule.id.as_str(),
                    b.expect,
                    b.index,
                ))
            });
            let parts = group.len().div_ceil(CASES_PER_REPOSITORY);
            let size = group.len().div_ceil(parts);
            while !group.is_empty() {
                let rest = group.split_off(size.min(group.len()));
                shards.push(std::mem::replace(&mut group, rest));
            }
        }
        // The longest first, so that no worker starts a long one last.
        shards.sort_by_key(|s| std::cmp::Reverse(s.len()));
        let numbered: Vec<(usize, Vec<Prepared<'_>>)> = shards.into_iter().enumerate().collect();
        pool(
            numbered,
            workers,
            &|(n, shard), send| {
                self.run_group(&self.scratch.join(format!("repo-{n}")), shard, send)
            },
            emit,
        );
    }

    /// One case's head, change and installs (04.83), and the repository it may share.
    fn prepare<'r>(
        &self,
        rule: &'r Rule,
        expect: &'static str,
        index: usize,
        case: &RuleCase,
    ) -> Result<Prepared<'r>, String> {
        let (mut head, mut files, code) = match case {
            RuleCase::Text { path, text, code } => (
                BTreeMap::new(),
                BTreeMap::from([(path.clone(), text.clone())]),
                code.clone(),
            ),
            RuleCase::Fixture { head, files, code } => (head.clone(), files.clone(), code.clone()),
        };
        let own = |m: &BTreeMap<String, String>| {
            m.keys()
                .any(|k| k == PROJECT_FILE || k.starts_with(".forge/"))
        };
        let fresh = own(&head) || own(&files);
        let mut packages: Vec<(EcosystemId, TestPackage)> = rule
            .tests
            .deps
            .iter()
            .map(|d| {
                (
                    d.ecosystem.clone(),
                    TestPackage {
                        name: d.name.clone(),
                        version: d.version.clone(),
                    },
                )
            })
            .collect();
        let typed = self.type_project(rule, &mut packages, &mut head, &files)?;
        let reads = self.read_ecosystems(rule, typed.as_ref());
        let installed = self.declare_deps(&packages, &reads, &mut head, &mut files)?;
        let language = rule
            .scope
            .language
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_default();
        let mut key: Vec<String> = packages
            .iter()
            .map(|(e, p)| format!("{e}:{}@{}", p.name, p.version))
            .collect();
        key.sort();
        key.extend(installed.iter().map(|i| i.at.display().to_string()));
        let shared = (!fresh).then(|| format!("{language}\0{}", key.join("\0")));
        Ok(Prepared {
            rule,
            expect,
            index,
            code,
            head,
            files,
            installed,
            shared,
        })
    }

    /// The ecosystems whose packages a case's tools or type service read (R196): a tool sourced only from the
    /// project reads its packages' ecosystems, the type service its own. Only these are installed.
    fn read_ecosystems(&self, rule: &Rule, typed: Option<&EcosystemId>) -> BTreeSet<EcosystemId> {
        let mut out: BTreeSet<EcosystemId> = typed.into_iter().cloned().collect();
        let mut tools: Vec<&ToolId> = Vec::new();
        let mut named: Vec<ToolId> = Vec::new();
        for e in &rule.enforce {
            match e {
                Enforcement::Tool(t) => tools.push(&t.tool),
                Enforcement::Run(r) => {
                    for a in std::iter::once(&r.whole)
                        .chain(&r.files)
                        .chain(&r.format_stdin)
                    {
                        match a {
                            forge_packs::model::items::Action::Tool { tool, .. } => {
                                tools.push(tool)
                            }
                            // an extension runs the tools its code entry declares
                            forge_packs::model::items::Action::Extension { code, .. } => {
                                if let Some(entry) =
                                    self.catalog.code_entry(code.kind(), code.name())
                                {
                                    tools.extend(&entry.tools);
                                }
                            }
                            // a shell command runs its declared tools and those its `{op:<tool>/<op>}` name
                            forge_packs::model::items::Action::Shell {
                                script, tools: t, ..
                            } => {
                                tools.extend(t);
                                named.extend(script.split("{op:").skip(1).filter_map(|s| {
                                    s.split_once('/').and_then(|(t, _)| ToolId::parse(t).ok())
                                }));
                            }
                            forge_packs::model::items::Action::Function { .. } => {}
                        }
                    }
                }
                _ => {}
            }
        }
        for id in tools.into_iter().chain(&named) {
            let Some(tool) = self.catalog.tool(id) else {
                continue;
            };
            let project_only = !tool.sources.is_empty()
                && tool
                    .sources
                    .iter()
                    .all(|s| matches!(s, forge_packs::model::support::SourceSpec::Project { .. }));
            if project_only {
                out.extend(tool.packages.keys().cloned());
            }
        }
        out
    }

    /// The case project's declared packages (`tests.deps`, 04.83, resolution 190): each ecosystem's `write-deps`
    /// code declares them in the case's manifest (the head's, and the change's when the case changes it; a manifest
    /// only the code writes goes in the head); those of the ecosystems in `reads` are installed (R196).
    fn declare_deps(
        &self,
        packages: &[(EcosystemId, TestPackage)],
        reads: &BTreeSet<EcosystemId>,
        head: &mut BTreeMap<String, String>,
        files: &mut BTreeMap<String, String>,
    ) -> Result<Vec<Installed>, String> {
        let base = ToolBase::new(
            self.world,
            self.catalog,
            forge_core::world::home::RepoId::of_root(self.scratch).map_err(|e| e.to_string())?,
        );
        let resolver = &base.resolver(NetPolicy::Allowed);
        let mut by_ecosystem: Vec<(&EcosystemId, Vec<TestPackage>)> = Vec::new();
        for (ecosystem, package) in packages {
            match by_ecosystem.iter_mut().find(|(e, _)| *e == ecosystem) {
                Some((_, list)) => list.push(package.clone()),
                None => by_ecosystem.push((ecosystem, vec![package.clone()])),
            }
        }
        let mut out = Vec::new();
        for (id, deps) in by_ecosystem {
            let eco = self
                .catalog
                .ecosystems()
                .ecosystems
                .get(id)
                .ok_or_else(|| format!("no ecosystem {id}"))?;
            let code = eco
                .write_deps
                .as_ref()
                .ok_or_else(|| format!("the ecosystem {id} has no write_deps: the case's tests.deps cannot be declared (04.83)"))?;
            let write = self.code.get(code).map_err(|e| e.to_string())?;
            let call = |given: &BTreeMap<String, String>| {
                write(&WriteDepsInput {
                    deps: &deps,
                    files: given,
                })
                .map_err(|e| e.to_string())
            };
            let mut merged = head.clone();
            merged.extend(files.iter().map(|(k, v)| (k.clone(), v.clone())));
            let of_head = call(head)?;
            for w in call(&merged)? {
                match files.get_mut(&w.path) {
                    Some(changed) => {
                        if let Some(h) = of_head.iter().find(|h| h.path == w.path)
                            && let Some(committed) = head.get_mut(&h.path)
                        {
                            committed.clone_from(&h.text);
                        }
                        *changed = w.text;
                    }
                    None => {
                        head.insert(w.path, w.text);
                    }
                }
            }
            if reads.contains(id) {
                out.push(self.install(id, eco, &call(&BTreeMap::new())?, resolver)?);
            }
        }
        Ok(out)
    }

    /// A rule that asks its language's type service runs in the project its type-service tool's `serve.types.tests`
    /// describes (06 Formats): its `defaults` join the case's packages (of `package.ecosystem`), and each of its
    /// `files` the case does not write is written in the head, `{dependencies}`, `{types}` and `{requirements}`
    /// filled from those packages. The type service's ecosystem, when the rule asks it.
    fn type_project(
        &self,
        rule: &Rule,
        packages: &mut Vec<(EcosystemId, TestPackage)>,
        head: &mut BTreeMap<String, String>,
        files: &BTreeMap<String, String>,
    ) -> Result<Option<EcosystemId>, String> {
        let asks = rule.enforce.iter().any(|e| match e {
            Enforcement::AstGrep(a) => !a.where_.is_empty(),
            Enforcement::Run(r) => r.phase == Phase::Typecheck,
            _ => false,
        });
        let language = rule
            .scope
            .language
            .as_ref()
            .and_then(|l| self.catalog.ecosystems().languages.get(l));
        let Some((tool, _)) = language.and_then(|l| l.types.as_ref()).filter(|_| asks) else {
            return Ok(None);
        };
        let Some(types) = self
            .catalog
            .tool(tool)
            .and_then(|t| t.serve.as_ref())
            .and_then(|s| s.get("types"))
        else {
            return Ok(None);
        };
        let ecosystem = types
            .pointer("/package/ecosystem")
            .and_then(Value::as_str)
            .map(|e| EcosystemId::parse(e).map_err(|e| e.to_string()))
            .transpose()?
            .or_else(|| language.and_then(|l| l.ecosystem.clone()));
        let Some(tests) = types.get("tests") else {
            return Ok(ecosystem);
        };
        if let Some(eco) = &ecosystem {
            for (name, version) in tests
                .get("defaults")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
            {
                if !packages.iter().any(|(e, p)| e == eco && &p.name == name) {
                    let version = version.as_str().unwrap_or_default().to_owned();
                    packages.push((
                        eco.clone(),
                        TestPackage {
                            name: name.clone(),
                            version,
                        },
                    ));
                }
            }
        }
        let mine: Vec<&TestPackage> = packages
            .iter()
            .filter(|(e, _)| Some(e) == ecosystem.as_ref())
            .map(|(_, p)| p)
            .collect();
        let prefix = tests.get("types").and_then(Value::as_str);
        let requirement = tests
            .get("requirement")
            .and_then(Value::as_str)
            .unwrap_or("{name}");
        let fill = Fill {
            dependencies: mine
                .iter()
                .map(|p| (p.name.clone(), Value::String(p.version.clone())))
                .collect(),
            types: mine
                .iter()
                .filter_map(|p| prefix.and_then(|x| p.name.strip_prefix(x)))
                .map(|t| Value::String(t.to_owned()))
                .collect(),
            requirements: mine
                .iter()
                .map(|p| {
                    requirement
                        .replace("{name}", &p.name)
                        .replace("{version}", &p.version)
                })
                .collect::<Vec<_>>()
                .join(", "),
        };
        for (path, form) in tests
            .get("files")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            if head.contains_key(path) || files.contains_key(path) {
                continue;
            }
            let text = match (form.get("text").and_then(Value::as_str), form.get("json")) {
                (Some(t), _) => fill.text(t),
                (None, Some(j)) => format!("{}\n", pretty(&fill.json(j))),
                (None, None) => {
                    return Err(format!(
                        "{tool}: serve.types.tests.files.{path} gives no text or json"
                    ));
                }
            };
            head.insert(path.clone(), text);
        }
        Ok(ecosystem)
    }

    /// Installs the packages `manifests` declare with the ecosystem's `install` (its first word a tool, run as
    /// Forge's pin of it), once per set of manifests: `test-projects/<hash>/` under the cache root (spec 12).
    fn install(
        &self,
        id: &EcosystemId,
        eco: &Ecosystem,
        manifests: &[WrittenFile],
        resolver: &ToolResolver<'_>,
    ) -> Result<Installed, String> {
        let words: Vec<String> = eco
            .spec
            .get("install")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let env_dir = eco
            .spec
            .value()
            .pointer("/environment/dir")
            .and_then(Value::as_str);
        let (Some((tool, args)), Some(env_dir)) = (words.split_first(), env_dir) else {
            return Err(format!(
                "the ecosystem {id} gives no install and environment: the case's tests.deps cannot be installed"
            ));
        };
        let mut key = format!("{id}\0{}\0", words.join(" "));
        for m in manifests {
            key.push_str(&format!("{}\0{}\0", m.path, m.text));
        }
        let hash = Sha256Hex::of_bytes(key.as_bytes());
        let name = PathComponent::parse(&hash.as_str()[..TEST_PROJECT_HASH_LEN])
            .map_err(|e| e.to_string())?;
        let project = self.world.home.test_project_dir(&name);
        let marker = project.join(INSTALLED_MARKER);
        let lock = self
            .installs
            .lock()
            .map(|mut m| m.entry(name.to_string()).or_default().clone())
            .ok();
        let _held = lock.as_ref().map(|l| l.lock());
        if !marker.is_file() {
            let io = |e: std::io::Error| format!("{}: {e}", project.display());
            let _ = std::fs::remove_dir_all(&project);
            std::fs::create_dir_all(&project).map_err(io)?;
            for m in manifests {
                write_files(
                    &project,
                    &BTreeMap::from([(m.path.clone(), m.text.clone())]),
                )
                .map_err(io)?;
            }
            let tool = ToolId::parse(tool).map_err(|e| e.to_string())?;
            let spec = resolver
                .specs()
                .get(&tool)
                .ok_or_else(|| format!("Forge has no tool {tool}"))?;
            let pin = spec
                .pin
                .as_ref()
                .ok_or_else(|| format!("Forge pins no {tool} to install the case's tests.deps"))?;
            let exe = resolver
                .provisioner()
                .ensure(pin)
                .map_err(|e| format!("{tool}: {e}"))?;
            let argv: Vec<String> = std::iter::once(exe.to_string_lossy().into_owned())
                .chain(args.iter().cloned())
                .collect();
            let runner = resolver.runner();
            let inv = runner
                .invocation(spec, &argv)
                .cwd(&project)
                .timeout(INSTALL_TIMEOUT);
            let out = runner.run(&tool, &inv).map_err(|e| e.to_string())?;
            if out.code() != Some(0) {
                return Err(format!(
                    "installing the case's tests.deps ({}) failed: {}",
                    words.join(" "),
                    out.both().trim()
                ));
            }
            std::fs::write(&marker, key).map_err(io)?;
        }
        Ok(Installed {
            dir: env_dir.to_owned(),
            at: project.join(env_dir),
        })
    }

    /// The cases of one repository, in sequence: each case's files written, run and removed; the type services
    /// they started stopped at the end, and the repository removed.
    fn run_group(&self, dir: &Path, group: Vec<Prepared<'_>>, send: &dyn Fn(CaseLine)) {
        let mut shared = Shared {
            previous: BTreeMap::new(),
            typed: BTreeSet::new(),
            ready: false,
        };
        let count = group.len();
        for (n, case) in group.into_iter().enumerate() {
            let began = std::time::Instant::now();
            let (passed, detail) = match self.judge(&case, dir, &mut shared, n + 1 == count) {
                Ok(r) => r,
                Err(e) => (false, e),
            };
            let ms = u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX);
            send(CaseLine {
                item: case.rule.id.to_string(),
                case: case.index,
                expect: case.expect,
                passed,
                detail,
                ms,
            });
        }
        // What a case that failed before its run left running.
        if let Ok(repo) = forge_core::world::home::RepoId::of_root(dir) {
            for unit in &shared.typed {
                let name = ServerName::Types { unit: unit.clone() };
                if let Ok(Place {
                    socket: Some(socket),
                    ..
                }) = Place::of(&self.world.home, dir, &name, &self.world.env.tmpdir())
                {
                    let _ = TypesClient::new(&socket, WAITS).stop();
                }
            }
            let _ = std::fs::remove_dir_all(self.world.home.repo_state_dir(&repo));
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Removes the previous case's files (all but `.git`, the linked environments, and the files `next` writes
    /// with the text they already hold) and its run state (all but the type services'). A file the next case writes
    /// unchanged is never removed and recreated: a type service watching it (a `tsconfig.json`) would lose its
    /// project (04.84: one type service serves all the cases).
    fn clear(
        &self,
        dir: &Path,
        case: &Prepared<'_>,
        repo_state: &Path,
        next: &BTreeMap<String, String>,
    ) -> std::io::Result<()> {
        let keep = |name: &str| name == ".git" || case.installed.iter().any(|i| i.dir == name);
        prune(dir, "", next, &keep)?;
        if let Ok(entries) = std::fs::read_dir(repo_state) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with("types-") {
                    continue;
                }
                let p = entry.path();
                let _ = if p.is_dir() {
                    std::fs::remove_dir_all(&p)
                } else {
                    std::fs::remove_file(&p)
                };
            }
        }
        Ok(())
    }

    /// A turn-end run of the rule alone on the case's repository (04.84).
    fn judge(
        &self,
        case: &Prepared<'_>,
        dir: &Path,
        shared: &mut Shared,
        last: bool,
    ) -> Result<(bool, String), String> {
        let world = self.world;
        let rule = case.rule;
        let io = |e: std::io::Error| e.to_string();
        std::fs::create_dir_all(dir).map_err(io)?;
        let repo = forge_core::world::home::RepoId::of_root(dir).map_err(io)?;
        let repo_state = world.home.repo_state_dir(&repo);
        let git = world.git.repo(dir);
        let identity = ["-c", "user.name=forge", "-c", "user.email=forge@localhost"];
        if !shared.ready {
            git.run(&["init", "-q"]).map_err(|e| e.to_string())?;
            shared.ready = true;
        }
        let mut files = case.files.clone();
        // The case's own `forge.yaml` (its files over its head) is kept, with the rule's packs and decision added.
        let own = files
            .remove(PROJECT_FILE)
            .or_else(|| case.head.get(PROJECT_FILE).cloned());
        let config = case_config(rule, own.as_deref())?;
        let mut committed = case.head.clone();
        committed.insert(PROJECT_FILE.to_owned(), config.clone());
        let mut next = committed.clone();
        next.extend(files.iter().map(|(k, v)| (k.clone(), v.clone())));
        self.clear(dir, case, &repo_state, &next).map_err(io)?;
        let tools = ToolBase::new(world, self.catalog, repo.clone());
        let resolver = tools.resolver(NetPolicy::Allowed);
        write_files(dir, &committed).map_err(io)?;
        git.run(&["add", "-A"]).map_err(|e| e.to_string())?;
        // A file the case adds that the previous case left in place (same text, kept for the type services) is
        // the change's, never the head's.
        let added: Vec<&str> = files
            .keys()
            .filter(|p| !committed.contains_key(*p))
            .map(String::as_str)
            .collect();
        if !added.is_empty() {
            let mut unstage = vec!["rm", "-q", "--cached", "--ignore-unmatch", "--"];
            unstage.extend(added);
            git.run(&unstage).map_err(|e| e.to_string())?;
        }
        let mut commit: Vec<&str> = identity.to_vec();
        commit.extend(["commit", "-q", "--no-verify", "--allow-empty", "-m", "head"]);
        git.run(&commit).map_err(|e| e.to_string())?;
        write_files(dir, &files).map_err(io)?;
        link_environments(dir, &case.installed).map_err(io)?;

        let parsed =
            ProjectConfig::parse(self.catalog, PROJECT_FILE, config.as_bytes()).map_err(|i| {
                i.iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("; ")
            })?;
        let personal = PersonalConfig::default();
        let decisions = Decisions::new(&parsed, &personal).map_err(|e| e.to_string())?;
        let paths = git
            .ls_files(Listed::TrackedAndUntracked, &[])
            .map_err(|e| e.to_string())?;
        let repo_files = RepoFiles::new(paths, Box::new(WorkTree::new(dir)));
        let facts = ProjectFacts::gather(self.catalog, &parsed, self.code, repo_files)
            .map_err(|e| e.to_string())?;
        // 04.84: the rule's tool runs with Forge's settings: its layer and include, committed with the head (what
        // `forge apply` writes, from the plan before the tools' configs exist).
        let layered = tool_layers(
            &Plan::build(&facts, &decisions, Level::Project),
            &rule.id,
            dir,
            &resolver,
        )?;
        // R88: stand-ins against the tools configured here.
        let plan = Plan::build_with(
            &facts,
            &decisions,
            Level::Project,
            &ToolsConfigured::new(resolver.specs(), dir),
        );
        if let Some(why) = inactive(&plan, &rule.id) {
            return Ok((
                false,
                format!("the rule is not active in the case's project: {why}"),
            ));
        }
        if !layered.is_empty() {
            let mut add: Vec<&str> = vec!["add", "--"];
            add.extend(
                layered
                    .iter()
                    .filter(|p| !files.contains_key(*p))
                    .map(String::as_str),
            );
            if add.len() > 2 {
                git.run(&add).map_err(|e| e.to_string())?;
                let mut amend: Vec<&str> = identity.to_vec();
                // `--allow-empty`: the previous case of this repository may have committed the same tree.
                amend.extend([
                    "commit",
                    "-q",
                    "--no-verify",
                    "--allow-empty",
                    "--amend",
                    "-m",
                    "head",
                ]);
                git.run(&amend).map_err(|e| e.to_string())?;
            }
        }
        let here = machine(world, dir);
        let units = FactsUnits::of(&plan, dir, &here);
        // A rule of `tool` enforcements alone runs nothing by itself (its tool runs from the rules that run it): its
        // case is handed to the tool as the audit hands a test (04.85, 06.109). So is one whose other enforcements
        // are stand-ins: its tools are configured here, so the stand-ins are not in effect (04.42, R207).
        let tools: Vec<&forge_packs::model::items::ToolCheck> = rule
            .enforce
            .iter()
            .filter_map(|e| {
                if let Enforcement::Tool(t) = e {
                    Some(t)
                } else {
                    None
                }
            })
            .collect();
        let stand_in = |e: &Enforcement| match e {
            Enforcement::AstGrep(a) => a.stand_in == forge_packs::model::items::StandIn::Allowed,
            Enforcement::Grep(g) => g.stand_in == forge_packs::model::items::StandIn::Allowed,
            _ => false,
        };
        if !tools.is_empty()
            && tools.len() + rule.enforce.iter().filter(|e| stand_in(e)).count()
                == rule.enforce.len()
        {
            let at = crate::audit::CaseRepository {
                facts: plan.facts(),
                root: dir,
                resolver: &resolver,
                units: &units,
            };
            return self.audited(case, &at, &tools);
        }
        let bench = ToolBench::new(&resolver, &units, dir);
        let only = BTreeSet::from([rule.id.clone()]);
        let approved = ApprovedTests::new();
        let functions = Engine::new(self.catalog, self.code, &only, &approved);
        let ledger = AdviceLedger::new();
        let check = Check {
            plan: &plan,
            decisions: &decisions,
            settings: &parsed.settings,
            tools: &bench,
            registry: self.code,
            functions: &functions,
            code: self.code,
            world,
            machine: &here,
            git: &git,
            repo_state: &repo_state,
            only: Some(&only),
            ledger: &ledger,
        };
        // The files this case wrote over the previous one's: the running type services re-read them (06.128).
        let mut now = committed;
        now.extend(files);
        for p in &layered {
            if let Ok(t) = std::fs::read_to_string(dir.join(p)) {
                now.insert(p.clone(), t);
            }
        }
        let mut changed: Vec<String> = now
            .iter()
            .filter(|(p, t)| shared.previous.get(*p) != Some(*t))
            .map(|(p, _)| p.clone())
            .collect();
        changed.extend(
            shared
                .previous
                .keys()
                .filter(|p| !now.contains_key(*p))
                .cloned(),
        );
        shared.previous = now;
        for unit in &shared.typed {
            let name = ServerName::Types { unit: unit.clone() };
            if let Ok(Place {
                socket: Some(socket),
                ..
            }) = Place::of(&world.home, dir, &name, &world.env.tmpdir())
            {
                let _ = TypesClient::new(&socket, WAITS).changed(&changed);
            }
        }
        // 06.126: the type services the rule asks, started as `forge check` starts them (one per unit, kept for
        // the next cases of this repository).
        let servers = ProjectServers {
            world,
            registry: self.code,
            plan: &plan,
            root: dir,
            resolver: &resolver,
            units: &units,
            forge: self.exe,
        };
        let typed = servers.type_units(|id| *id == rule.id);
        let started = servers.ensure_types(&typed);
        shared.typed.extend(typed);
        // 04.84: the turn opened at the case's head, with nothing uncommitted.
        let head_commit = git.run(&["rev-parse", "HEAD"]).map_err(|e| e.to_string())?;
        let turn = TurnStart {
            head: Some(String::from_utf8_lossy(&head_commit).trim().to_owned()),
            uncommitted: BTreeMap::new(),
        };
        let result = check.run(&Request::TurnEnd { turn: Some(turn) });
        // The repository's last case: its type services go with it.
        if last {
            servers.stop_types(&shared.typed.iter().cloned().collect::<Vec<_>>());
        }
        let result = result.map_err(|e| e.to_string())?;
        let notes: Vec<String> = started
            .iter()
            .chain(&result.output.notes)
            .map(ToString::to_string)
            .collect();
        let notes = if notes.is_empty() {
            "none".to_owned()
        } else {
            notes.join("; ")
        };
        if let Some(skip) = result.rule_runs.iter().find_map(|r| match &r.run {
            // the note's own text (it says "skipped: …" or "not enforced: …"), never the value's Debug form
            RuleRun::Skipped(s) if r.rule == rule.id => Some(s.note(&rule.id).map_or_else(
                || "skipped: its condition does not hold".to_owned(),
                |n| n.text,
            )),
            _ => None,
        }) {
            return Ok((false, format!("{skip}; notes: {notes}")));
        }
        let mine = result
            .settlement
            .settled
            .iter()
            .filter(|s| s.finding.rule == rule.id);
        let found: Vec<String> = mine
            .clone()
            .filter(|s| matches!(s.disposition, Disposition::Blocks | Disposition::Advice))
            .map(|s| s.finding.person_text())
            .collect();
        // 04.85: a case naming a code expects that code.
        let coded = |s: &&forge_check::Settled| {
            case.code
                .as_ref()
                .is_none_or(|c| s.finding.code.as_deref() == Some(c.as_str()))
        };
        let expected = mine
            .clone()
            .filter(|s| matches!(s.disposition, Disposition::Blocks | Disposition::Advice))
            .filter(coded)
            .count();
        let errors = mine
            .filter(|s| s.disposition == Disposition::Blocks)
            .filter(coded)
            .count();
        let codes = case
            .code
            .as_ref()
            .map(|c| format!(" with code {c}"))
            .unwrap_or_default();
        // A turn-end run keeps a formatter's or fixer's rewrites (08.6): the case's file it rewrote is what the
        // rule did, as a commit run's finding would say it (08.35, R209).
        let rewritten: Vec<String> = case
            .files
            .iter()
            .filter(|(p, t)| {
                p.as_str() != PROJECT_FILE
                    && std::fs::read(dir.join(p.as_str())).is_ok_and(|b| b != t.as_bytes())
            })
            .map(|(p, _)| format!("{p} This file is not as its formatter or fixer writes it"))
            .collect();
        let found: Vec<String> = found.into_iter().chain(rewritten.iter().cloned()).collect();
        let (expected, errors) = (expected + rewritten.len(), errors + rewritten.len());
        Ok(if want(case) {
            (
                expected > 0,
                if found.is_empty() {
                    format!("no finding; notes: {notes}")
                } else if expected == 0 {
                    format!("no finding{codes}: {}", found.join("; "))
                } else {
                    found.join("; ")
                },
            )
        } else {
            (
                errors == 0,
                if errors == 0 {
                    "no error".to_owned()
                } else {
                    found.join("; ")
                },
            )
        })
    }
}

impl RuleCases<'_> {
    /// A case of a rule of `tool` enforcements alone, judged by its tools' reports of it (04.85): a `match` case
    /// passes when one reports an expected code (the case's `code`, else the enforcement's codes), a `no_match` case
    /// when none reports one as an error.
    fn audited(
        &self,
        case: &Prepared<'_>,
        at: &crate::audit::CaseRepository<'_, '_>,
        tools: &[&forge_packs::model::items::ToolCheck],
    ) -> Result<(bool, String), String> {
        let rule = case.rule;
        let expect = if want(case) {
            forge_tools::audit::Expect::Match
        } else {
            forge_tools::audit::Expect::NoMatch
        };
        let test = rule
            .tests
            .matching
            .get(case.index)
            .filter(|_| want(case))
            .or_else(|| {
                rule.tests
                    .not_matching
                    .get(case.index)
                    .filter(|_| !want(case))
            });
        let test = test.ok_or("the case is not in the rule's tests")?;
        let (mut found, mut errors, mut reported) = (0, 0, Vec::new());
        for t in tools {
            let codes: Vec<String> = case
                .code
                .clone()
                .map_or_else(|| t.codes.clone(), |c| vec![c]);
            let hits = crate::audit::case_hits(at, rule, t, (expect, test))?;
            // an enforcement naming no codes (the tool's whole report, settings alone) is matched by any report
            for h in hits
                .iter()
                .filter(|h| codes.is_empty() || h.code.as_ref().is_some_and(|c| codes.contains(c)))
            {
                found += 1;
                if h.severity == forge_core::output::Severity::Error {
                    errors += 1;
                }
                let code = h.code.as_deref().unwrap_or_default();
                reported.push(if h.message.is_empty() {
                    format!("{} {code}", t.tool)
                } else {
                    format!("{} {code}: {}", t.tool, h.message)
                });
            }
        }
        let codes = case.code.clone().unwrap_or_else(|| {
            tools
                .iter()
                .flat_map(|t| t.codes.clone())
                .collect::<Vec<_>>()
                .join(", ")
        });
        let codes = if codes.is_empty() {
            "no finding".to_owned()
        } else {
            codes
        };
        Ok(if want(case) {
            (
                found > 0,
                if found > 0 {
                    reported.join("; ")
                } else {
                    format!("{codes} not reported")
                },
            )
        } else {
            (
                errors == 0,
                if errors == 0 {
                    "no error".to_owned()
                } else {
                    reported.join("; ")
                },
            )
        })
    }
}

fn want(case: &Prepared<'_>) -> bool {
    case.expect == "match"
}

/// What the cases of one repository share: the files the last case left, the type services' units, whether the
/// repository exists.
struct Shared {
    previous: BTreeMap<String, String>,
    typed: BTreeSet<String>,
    ready: bool,
}

/// Forge's layer of each tool the rule's `tool` enforcements run, and the include (or owned keys) that makes the
/// project's config read it (06.59–06.64), as `forge apply` writes them; the paths written.
fn tool_layers(
    plan: &Plan<'_, '_>,
    rule: &RuleId,
    dir: &Path,
    resolver: &ToolResolver<'_>,
) -> Result<Vec<String>, String> {
    use forge_tools::config::{self as tc, IncludeEdit, LayerEntry, Layering};
    let units = plan.facts().units();
    let mut by_tool: BTreeMap<ToolId, (Vec<LayerEntry>, BTreeSet<String>)> = BTreeMap::new();
    for r in plan.rules().filter(|r| &r.rule.id == rule) {
        for here in &r.units {
            for e in &here.enforcements {
                let Enforcement::Tool(t) = e.enforcement else {
                    continue;
                };
                let codes: Vec<String> = match &e.effect {
                    Effect::InEffect => t.codes.clone(),
                    Effect::SomeCodes { on, .. } => on.iter().map(|c| (*c).to_owned()).collect(),
                    Effect::NotInEffect(_) => continue,
                };
                let entry = LayerEntry {
                    codes,
                    options: t
                        .options
                        .iter()
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect(),
                    settings: Value::Object(t.settings.clone()),
                };
                let (entries, dirs) = by_tool.entry(t.tool.clone()).or_default();
                if !entries.contains(&entry) {
                    entries.push(entry);
                }
                dirs.insert(units.get(here.unit).dir().to_owned());
            }
        }
    }
    let read = |rel: &str| std::fs::read_to_string(dir.join(rel)).ok();
    let mut written = Vec::new();
    let mut write = |rel: String, text: &str| -> Result<(), String> {
        write_files(dir, &BTreeMap::from([(rel.clone(), text.to_owned())]))
            .map_err(|e| e.to_string())?;
        written.push(rel);
        Ok(())
    };
    for (tool, (entries, dirs)) in by_tool {
        let Some(spec) = resolver.specs().get(&tool) else {
            continue;
        };
        let Some(layering) = spec.config.as_ref().and_then(|c| c.layering.as_ref()) else {
            continue;
        };
        let dirs: Vec<String> = dirs.into_iter().collect();
        let edits = match layering {
            Layering::Include(inc) => {
                let layer = tc::render_forge_layer(spec, &entries).map_err(|e| e.to_string())?;
                write(format!("{}/{}", tc::FORGE_LAYERS, inc.file), &layer)?;
                tc::include_edits(spec, dir, &dirs, &read).map_err(|e| e.to_string())?
            }
            Layering::OwnedKeys(_) => {
                let mut codes: Vec<String> = entries
                    .iter()
                    .flat_map(|e| e.codes.iter().cloned())
                    .collect();
                codes.sort();
                codes.dedup();
                tc::owned_key_edits(spec, dir, &dirs, &codes, &read).map_err(|e| e.to_string())?
            }
        };
        for w in edits {
            match w.edit {
                IncludeEdit::Edited(t) | IncludeEdit::Created(t) => write(w.file, &t)?,
                IncludeEdit::AlreadyIncluded | IncludeEdit::Manual(_) => {}
            }
        }
    }
    Ok(written)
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
        self.facts
            .roles()
            .get(role)
            .is_some_and(|r| r.matches(self.facts.files(), self.facts.units(), path))
    }

    fn role_is_empty(&self, role: &RoleName) -> bool {
        let files = self.facts.files().paths();
        !files.iter().any(|p| self.has_role(p, role)) || !self.root.exists()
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
    let bash = |t: &str| CaseCall {
        tool: ToolCall::SHELL.to_owned(),
        text: Some(t.to_owned()),
        path: None,
        after: 0,
    };
    match v {
        Value::String(t) => {
            let call = match t.split_once('(') {
                Some((tool, rest))
                    if t.ends_with(')')
                        && tool.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') =>
                {
                    let arg = rest[..rest.len() - 1].to_owned();
                    if tool == ToolCall::SHELL {
                        bash(&arg)
                    } else {
                        CaseCall {
                            tool: tool.to_owned(),
                            text: None,
                            path: Some(arg),
                            after: 0,
                        }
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
                .map(|f| {
                    f.iter()
                        .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_owned()))
                        .collect()
                })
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
                    let path = c
                        .get("input")
                        .and_then(|i| ToolCall::paths(i).first().copied());
                    Some(CaseCall {
                        tool: tool.to_owned(),
                        text: None,
                        path: path.map(str::to_owned),
                        after,
                    })
                })
                .collect();
            (calls, BTreeMap::new())
        }
        _ => (Vec::new(), BTreeMap::new()),
    }
}

/// A policy's cases: its decider alone, run from a directory holding the case's files (04.126); `match` means
/// the policy decides the (last) call.
fn policy_cases(
    ctx: &Context<'_>,
    rc: &RuleCases<'_>,
    models: &CommandModels,
    policy: &Policy,
) -> Vec<CaseLine> {
    let (catalog, code, scratch) = (rc.catalog, rc.code, rc.scratch);
    let guard = match Guard::new(models.clone(), [policy], Permissions::All) {
        Ok(g) => g,
        Err(e) => {
            return vec![CaseLine {
                item: policy.id.to_string(),
                case: 0,
                expect: "match",
                passed: false,
                detail: e.to_string(),
                ms: 0,
            }];
        }
    };
    let cases = policy
        .tests
        .matching
        .iter()
        .enumerate()
        .map(|(i, c)| ("match", i, c))
        .chain(
            policy
                .tests
                .not_matching
                .iter()
                .enumerate()
                .map(|(i, c)| ("no_match", i, c)),
        );
    let home = ctx.world.env.home_dir();
    cases
        .map(|(expect, i, case)| {
            let value = case.0.value();
            let (calls, files) = calls_of(value);
            let dir = scratch.join(format!(
                "{}-{expect}-{i}",
                policy.id.as_str().replace('/', "-")
            ));
            let result = (|| -> Result<bool, String> {
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                write_files(&dir, &files).map_err(|e| e.to_string())?;
                let config = ProjectConfig::default();
                let paths: Vec<String> = files.keys().cloned().collect();
                let facts = ProjectFacts::gather(
                    catalog,
                    &config,
                    code,
                    RepoFiles::new(paths, Box::new(WorkTree::new(&dir))),
                )
                .map_err(|e| e.to_string())?;
                let world = CaseSurroundings {
                    facts: &facts,
                    root: &dir,
                };
                let gctx = GuardContext {
                    root: &dir,
                    cwd: &dir,
                    home: home.as_deref(),
                    world: &world,
                };
                let mut states = BTreeMap::new();
                let mut now = Moment(1_000_000);
                let mut decided = false;
                for call in &calls {
                    now = now.after(call.after);
                    let line = call
                        .text
                        .as_ref()
                        .map(|t| guard.parse(t, &dir, home.as_deref()));
                    let act = match (&line, &call.path, FileTool::from_name(&call.tool)) {
                        (Some(l), _, _) => Act::Command(l),
                        (None, Some(p), Some(ft)) => Act::Files(ft, vec![p.as_str()]),
                        _ => Act::Other,
                    };
                    let d = guard.decide(
                        &ToolCall {
                            tool: &call.tool,
                            act,
                        },
                        &gctx,
                        &NoCounts(&states),
                        now,
                    );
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
                Ok(decided) => (
                    decided == want,
                    format!(
                        "{value}: {}",
                        if decided { "decided" } else { "not decided" }
                    ),
                ),
                Err(e) => (false, e),
            };
            CaseLine {
                item: policy.id.to_string(),
                case: i,
                expect,
                passed,
                detail,
                ms: 0,
            }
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
        let caps: Vec<&Capability> = catalog
            .capabilities()
            .filter(|c| named(ids, c.id.as_str()))
            .collect();
        let fail_all = |detail: String| -> Vec<CaseLine> {
            caps.iter()
                .map(|c| CaseLine {
                    item: c.id.to_string(),
                    case: 0,
                    expect: "selected",
                    passed: false,
                    detail: detail.clone(),
                    ms: 0,
                })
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
            Some(Ok(SelectorState::On(key))) => {
                Some(ModelSelector::new(&config, key.clone(), &world.http))
            }
            _ => None,
        };
        let here = match (&selector, state) {
            (Some(s), _) => SelectorHere::On(s),
            (None, Some(Ok(SelectorState::Off(why)))) => SelectorHere::Off(why),
            (None, _) => SelectorHere::Off(forge_capabilities::OffReason::NoConsent),
        };
        let mut out = Vec::new();
        for cap in caps
            .iter()
            .filter(|c| !c.selected.is_empty() || !c.not_selected.is_empty())
        {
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
                out.push(CaseLine {
                    item: r.capability.to_string(),
                    case: *n,
                    expect,
                    passed,
                    detail,
                    ms: 0,
                });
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
        let root = self
            .root
            .ok_or("forge pack test --record runs in a repository")?;
        if cap.provenance.file.origin() == Origin::Bundled
            && !root.join(cap.provenance.file.shown()).is_file()
        {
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
    format!(
        "{}.answers.json",
        shown.strip_suffix(".yaml").unwrap_or(shown)
    )
}
