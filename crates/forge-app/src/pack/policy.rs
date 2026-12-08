//! A policy's cases (04.126): its decider alone, run from a directory holding the case's files.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use forge_core::ids::RuleId;
use forge_guard::{
    Act, Answer, BehaviourCounts, BehaviourState, CommandModels, Context as GuardContext, Guard, Moment, Permissions,
    Surroundings, ToolCall, TurnChanges,
};
use forge_model::ports::WorkTree;
use forge_model::{FactValue, NoRoleMemory, ProjectFacts, RepoFiles};
use forge_packs::ids::{FactName, RoleName};
use forge_packs::model::items::{FileTool, Policy, PolicyCase};
use forge_packs::{Catalog, ProjectConfig};
use forge_sdk::Registry;
use forge_tools::audit::Expect;

use super::files::write_files;
use super::{CaseLine, RuleCases};
use crate::context::Context;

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

    fn turn_changes(&self) -> TurnChanges {
        TurnChanges::Unknown
    }

    fn has_role(&self, path: &str, role: &RoleName) -> bool {
        self.facts.has_role(path, role)
    }

    fn role_is_empty(&self, role: &RoleName) -> bool {
        self.facts.role_is_empty(role) || !self.root.exists()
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

fn shell(text: &str) -> CaseCall {
    CaseCall { tool: crate::host::SHELL.to_owned(), text: Some(text.to_owned()), path: None, after: 0 }
}

/// A case's `Tool(specifier)`, else a command string.
fn text_call(t: &str) -> CaseCall {
    match t.split_once('(') {
        Some((tool, rest)) if t.ends_with(')') && tool.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') => {
            let arg = rest[..rest.len() - 1].to_owned();
            if tool == crate::host::SHELL {
                shell(&arg)
            } else {
                CaseCall { tool: tool.to_owned(), text: None, path: Some(arg), after: 0 }
            }
        }
        _ => shell(t),
    }
}

/// The calls of a case (04.126): `Tool(specifier)`, a command string, `{command, files}`, or a list of calls.
fn calls_of(case: &PolicyCase) -> (Vec<CaseCall>, BTreeMap<String, String>) {
    match case {
        PolicyCase::Text(t) => (vec![text_call(t)], BTreeMap::new()),
        PolicyCase::Command(c) => {
            let files = c.files.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            (vec![shell(&c.command)], files)
        }
        PolicyCase::Calls(list) => {
            let calls = list
                .iter()
                .filter_map(|c| {
                    if let Some(cmd) = &c.command {
                        return Some(CaseCall { after: c.after, ..shell(cmd) });
                    }
                    let path = c.input.as_ref().and_then(|i| crate::host::paths(i).first().map(|p| (*p).to_owned()));
                    Some(CaseCall { tool: c.tool.clone()?, text: None, path, after: c.after })
                })
                .collect();
            (calls, BTreeMap::new())
        }
    }
}

/// Writes a case's files under `dir`; each is executable, as a case's file stands for a program as well as a
/// source (04.126).
fn write_case(dir: &Path, files: &BTreeMap<String, String>) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    write_files(dir, files).map_err(|e| e.to_string())?;
    for rel in files.keys() {
        std::fs::set_permissions(dir.join(rel), std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// What a policy's cases run with.
struct PolicyRun<'a> {
    guard: &'a Guard,
    catalog: &'a Catalog,
    code: &'a Registry,
    home: Option<PathBuf>,
}

impl PolicyRun<'_> {
    /// Whether the policy decides the case's last call, its calls made in turn from `dir` holding its files.
    fn decides(&self, dir: &Path, case: &PolicyCase) -> Result<bool, String> {
        let (calls, files) = calls_of(case);
        write_case(dir, &files)?;
        let paths: Vec<String> = files.keys().cloned().collect();
        let repo = RepoFiles::new(paths, Box::new(WorkTree::new(dir)));
        let facts = ProjectFacts::gather(self.catalog, &ProjectConfig::default(), self.code, repo, &NoRoleMemory)
            .map_err(|e| e.to_string())?;
        let world = CaseSurroundings { facts: &facts, root: dir };
        let home = self.home.as_deref();
        let gctx = GuardContext { root: dir, cwd: dir, home, world: &world };
        let mut states = BTreeMap::new();
        let mut now = Moment(1_000_000);
        let mut decided = false;
        for call in &calls {
            now = now.after(call.after);
            let line = call.text.as_ref().map(|t| self.guard.parse(t, dir, home));
            let act = match (&line, &call.path, call.tool.parse::<FileTool>().ok()) {
                (Some(l), _, _) => Act::Command(l),
                (None, Some(p), Some(ft)) => Act::Files(ft, vec![p.as_str()]),
                _ => Act::Other(call.path.as_deref()),
            };
            let d = self.guard.decide(&ToolCall { tool: &call.tool, act }, &gctx, &NoCounts(&states), now);
            states.extend(d.effects.into_iter().map(|e| (e.policy.to_string(), e.state)));
            decided = d.answer != Answer::NoOpinion;
            now = now.after(1);
        }
        Ok(decided)
    }
}

/// A policy's cases: its decider alone, run from a directory holding the case's files (04.126); `match` means
/// the policy decides the (last) call.
pub(super) fn policy_cases(
    ctx: &Context<'_>,
    rc: &RuleCases<'_>,
    models: &CommandModels,
    policy: &Policy,
) -> Vec<CaseLine> {
    let item = policy.id.to_string();
    let guard = match Guard::new(models.clone(), [policy], Permissions::All) {
        Ok(g) => g,
        Err(e) => return vec![CaseLine::failed(item, 0, Expect::Match, e.to_string())],
    };
    let run = PolicyRun { guard: &guard, catalog: rc.catalog, code: ctx.registry, home: ctx.world.env.home_dir() };
    let matching = policy.tests.matching.iter().enumerate().map(|(i, c)| (Expect::Match, i, c));
    let not = policy.tests.not_matching.iter().enumerate().map(|(i, c)| (Expect::NoMatch, i, c));
    matching
        .chain(not)
        .map(|(expect, i, case)| {
            let dir = rc.scratch.join(format!("{}-{}-{i}", policy.id.as_str().replace('/', "-"), <&str>::from(expect)));
            let result = run.decides(&dir, case);
            let _ = std::fs::remove_dir_all(&dir);
            let (passed, detail) = match result {
                Ok(decided) => (
                    decided == (expect == Expect::Match),
                    format!("{case}: {}", if decided { "decided" } else { "not decided" }),
                ),
                Err(e) => (false, e),
            };
            CaseLine { item: item.clone(), case: i, expect, passed, detail, ms: 0 }
        })
        .collect()
}
