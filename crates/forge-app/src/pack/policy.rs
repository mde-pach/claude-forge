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
use forge_project::packs::model::items::{CallsStep, Policy, PolicyCase};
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
}

impl CaseCall {
    fn of(tool: &str, input: &Value) -> Option<CaseCall> {
        Some(CaseCall { call: call_from(Some(tool), input, None)?, specifier: None })
    }
}

fn shell(command: &str) -> Option<CaseCall> {
    CaseCall::of(crate::host::SHELL, &crate::host::shell_input(command))
}

/// The call a case writes: `Tool(specifier)`, `Tool({"input": …})`, else a command.
fn text_call(t: &str) -> Option<CaseCall> {
    let named = tool_and_specifier(t).and_then(|(tool, specifier)| Some((tool, specifier?)));
    let input = named.and_then(|(tool, text)| Some((tool, serde_json::from_str::<Value>(text).ok()?)));
    if let Some((tool, input)) = input.filter(|(_, input)| input.is_object()) {
        return CaseCall::of(tool, &input);
    }
    match named {
        None => shell(t),
        Some((crate::host::SHELL, command)) => shell(command),
        Some((tool, path)) if tool.parse::<FileTool>().is_ok() => CaseCall::of(tool, &crate::host::file_input(path)),
        Some((tool, argument)) => {
            CaseCall::of(tool, &Value::Null).map(|c| CaseCall { specifier: Some(argument.to_owned()), ..c })
        }
    }
}

/// What a case does (04.126), and the files it is done among.
fn steps_of(case: &PolicyCase) -> (Vec<CallsStep>, BTreeMap<String, String>) {
    match case {
        PolicyCase::Text(text) => (vec![CallsStep::Call(text.clone())], BTreeMap::new()),
        PolicyCase::Command(c) => {
            let files = c.files.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            (vec![CallsStep::Call(format!("{}({})", crate::host::SHELL, c.command))], files)
        }
        PolicyCase::Calls(c) => (c.calls.clone(), BTreeMap::new()),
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
        let (steps, files) = steps_of(case);
        let project = case_project(self.ctx, self.catalog, dir, &files)?;
        project.with(|stages| {
            let facts = stages.facts().map_err(|e| e.to_string())?;
            Ok(self.decided(dir, &steps, &CaseSurroundings { facts }))
        })
    }

    /// Whether the policy decides the last call of `steps`, made in turn from `dir` in `world`.
    fn decided(&self, dir: &Path, steps: &[CallsStep], world: &CaseSurroundings<'_, '_>) -> bool {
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
        for step in steps {
            let made = match step {
                CallsStep::Call(text) => text_call(text),
                CallsStep::Pause(seconds) => {
                    now = now.after(*seconds);
                    continue;
                }
            };
            let Some(CaseCall { call, specifier }) = &made else { continue };
            let line = match &call.tool {
                Tool::Shell { command } => Some(Line::parse(command, self.models, &start)),
                _ => None,
            };
            let server = match &call.tool {
                Tool::Server { server, .. } => self.servers.iter().find(|s| s.tool.as_str() == server),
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
            CaseLine::timed(item.clone(), i, expect, || {
                let decides = run.decides(&dir, case);
                let _ = std::fs::remove_dir_all(&dir);
                let decided = decides?;
                let said = if decided { "decided" } else { "not decided" };
                Ok((decided == (expect == Expect::Match), format!("{case}: {said}")))
            })
        })
        .collect()
}
