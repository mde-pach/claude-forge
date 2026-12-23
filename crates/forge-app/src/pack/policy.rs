//! A policy's cases (04.126): its decider alone, run from a directory holding the case's files.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use forge_guard::line::Start;
use forge_guard::{
    Act, CommandModels, Context as GuardContext, Guard, Line, Moment, Permissions, Surroundings, ToolCall, TurnChanges,
};
use forge_project::model::{FactValue, ProjectFacts};
use forge_project::packs::Catalog;
use forge_project::packs::hook::KnownServer;
use forge_project::packs::ids::{FactName, RoleName};
use forge_project::packs::model::items::{Policy, PolicyCase};
use forge_project::packs::model::permission::{FileTool, tool_and_specifier};
use forge_tools::audit::Expect;

use serde_json::Value;

use super::files::case_project;
use super::{CaseLine, RuleCases};
use crate::context::Context;
use crate::hook::event::{Call, Tool};
use crate::host::wire::call_from;

/// A temporary repository's facts, as a guard reads its surroundings.
struct CaseSurroundings<'a, 'c> {
    facts: &'a ProjectFacts<'c>,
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
        self.facts.role_is_empty(role)
    }
}

/// One call of a policy case, as Claude Code would make it.
struct CaseCall {
    call: Call,
    /// The argument of a `Tool(<argument>)` that is neither a command line nor a file's path (04.126).
    specifier: Option<String>,
    after: u64,
}

impl CaseCall {
    fn of(tool: &str, input: &Value) -> Option<CaseCall> {
        Some(CaseCall { call: call_from(Some(tool), input, None)?, specifier: None, after: 0 })
    }
}

fn shell(command: &str) -> Option<CaseCall> {
    CaseCall::of(crate::host::SHELL, &crate::host::shell_input(command))
}

/// A case's `Tool(specifier)`, else a command string.
fn text_call(t: &str) -> Option<CaseCall> {
    match tool_and_specifier(t) {
        None | Some((_, None)) => shell(t),
        Some((crate::host::SHELL, Some(command))) => shell(command),
        Some((tool, Some(path))) if tool.parse::<FileTool>().is_ok() => {
            CaseCall::of(tool, &crate::host::file_input(path))
        }
        Some((tool, Some(argument))) => {
            CaseCall::of(tool, &Value::Null).map(|c| CaseCall { specifier: Some(argument.to_owned()), ..c })
        }
    }
}

/// The calls of a case (04.126): `Tool(specifier)`, a command string, `{command, files}`, or a list of calls.
fn calls_of(case: &PolicyCase) -> (Vec<CaseCall>, BTreeMap<String, String>) {
    match case {
        PolicyCase::Text(t) => (text_call(t).into_iter().collect(), BTreeMap::new()),
        PolicyCase::Command(c) => {
            let files = c.files.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            (shell(&c.command).into_iter().collect(), files)
        }
        PolicyCase::Calls(list) => {
            let calls = list.iter().filter_map(|c| {
                let call = match &c.command {
                    Some(command) => shell(command),
                    None => CaseCall::of(c.tool.as_deref()?, c.input.as_ref().unwrap_or(&Value::Null)),
                };
                call.map(|made| CaseCall { after: c.after, ..made })
            });
            (calls.collect(), BTreeMap::new())
        }
    }
}

/// What a policy's cases run with.
struct PolicyRun<'a> {
    ctx: &'a Context<'a>,
    guard: &'a Guard,
    models: &'a CommandModels,
    servers: &'a [KnownServer],
    catalog: &'a Catalog,
    home: Option<PathBuf>,
}

impl PolicyRun<'_> {
    /// Whether the policy decides the case's last call, its calls made in turn from `dir` holding its files.
    fn decides(&self, dir: &Path, case: &PolicyCase) -> Result<bool, String> {
        let (calls, files) = calls_of(case);
        let project = case_project(self.ctx, self.catalog, dir, &files)?;
        project.with(|stages| {
            let facts = stages.facts().map_err(|e| e.to_string())?;
            Ok(self.decided(dir, &calls, &CaseSurroundings { facts }))
        })
    }

    /// Whether the policy decides the last of `calls`, made in turn from `dir` in `world`.
    fn decided(&self, dir: &Path, calls: &[CaseCall], world: &CaseSurroundings<'_, '_>) -> bool {
        let home = self.home.as_deref();
        let gctx = GuardContext { root: dir, home, world };
        let start = Start {
            home: self.home.clone(),
            variables: vec![("CLAUDE_PROJECT_DIR".to_owned(), dir.display().to_string())],
            ..Start::at(dir)
        };
        let mut states = BTreeMap::new();
        let mut now = Moment(1_000_000);
        let mut decided = false;
        for CaseCall { call, specifier, after } in calls {
            now = now.after(*after);
            let line = match &call.tool {
                Tool::Shell { command } => Some(Line::parse(command, self.models, &start)),
                _ => None,
            };
            let server = match &call.tool {
                Tool::Server { server, .. } => self.servers.iter().find(|s| s.server == *server),
                _ => None,
            };
            let act = match specifier {
                Some(argument) => Act::other(Some(argument)),
                None => call.reading(line.as_ref(), server, &start).act,
            };
            let judged = self.guard.judge(&ToolCall { tool: &call.name, act: &act, adds: &[] }, &gctx);
            let counted = judged.count(&mut states, now);
            decided = !judged.verdicts(counted).is_empty();
            now = now.after(1);
        }
        decided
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
    let guard = Guard::new(models.clone(), [(&policy.id, &policy.judges)], Permissions::All);
    let servers = rc.catalog.known_servers();
    let home = ctx.world.env.home_dir();
    let run = PolicyRun { ctx, guard: &guard, models, servers: &servers, catalog: rc.catalog, home };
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
