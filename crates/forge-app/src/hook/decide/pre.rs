//! PreToolUse (09.41–09.54): the reviewer lifecycle first, then the internals refusal and the command-line refusal,
//! then every policy of this level together under the one precedence, then where an ask goes.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use forge_capabilities::deliver::ON_DEMAND_HEADING;
use forge_core::ids::{RuleId, ToolId};
use forge_core::is_forge;
use forge_guard::{Act, Answer, BehaviourState, Decision as Kind, Line, Moment, Origin, Reason, ToolCall, Verdict};
use forge_packs::model::items::FileTool;

use super::events::{absolute_path, applied_project, hook_call, machine, repo_path};
use super::{Ctx, Decision, Effect, Fresh, Internal, ReviewChange, TestText, capability_effects, failed};
use crate::hook::cache::ServerTool;
use crate::hook::error::HookError;
use crate::hook::event::{AgentKind, Call, Tool};
use crate::hook::response::{AllowDeny, Pre, Response};
use crate::hook::review::{AskKey, AskPolicy, Asked, PromptFacts, Review, ReviewState, prompt, texts};
use crate::hook::store::BashSnap;

/// 09.42.
const INTERNALS: &str = "Internal files of this project's quality tooling: its checks run by themselves after each edit and when you stop; nothing here is needed for your task.";
/// 09.50: the test-edit ask's reason starts with this, then names the file and its tests.
const TEST_EDIT: &str = "Changing tests that existed before this turn needs approval:";

fn deny(reason: impl Into<String>) -> Decision {
    Decision::of(Response::Pre(Pre::Deny(reason.into())))
}

/// The behaviour counts of the calling agent.
struct Counts<'a>(Option<&'a BTreeMap<RuleId, BehaviourState>>);

impl forge_guard::BehaviourCounts for Counts<'_> {
    fn state(&self, policy: &RuleId) -> BehaviourState {
        self.0.and_then(|m| m.get(policy)).cloned().unwrap_or_default()
    }
}

/// `~`, `$HOME` and `${HOME}` expanded, made absolute from the call's directory, normalised (09.45).
fn absolute(ctx: &Ctx<'_>, written: &str, home: Option<&Path>) -> PathBuf {
    forge_core::relpath::resolve(written, Some(&ctx.scope.cwd), home)
        .unwrap_or_else(|| super::events::absolute_path(ctx, written))
}

/// How a call touches a path it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Touch {
    Reads,
    Changes,
}

/// The paths a call names and how it touches each.
fn touched(ctx: &Ctx<'_>, call: &Call, line: Option<&Line>) -> Vec<(String, Touch)> {
    match &call.tool {
        Tool::Read { paths, .. } => paths.iter().map(|p| (p.clone(), Touch::Reads)).collect(),
        Tool::Edit { path, .. } => path.iter().map(|p| (p.clone(), Touch::Changes)).collect(),
        Tool::Server { paths, .. } => {
            let how = if ctx.server_tool(call) == ServerTool::Read { Touch::Reads } else { Touch::Changes };
            paths.iter().map(|p| (p.clone(), how)).collect()
        }
        // Every argument word may name a path (`rm forge.lock`); it changes what it names unless the command only
        // reads, by its model (09.42, 09.43). Redirections that write change their target.
        Tool::Shell { .. } => line
            .into_iter()
            .flat_map(|l| &l.commands)
            .flat_map(|c| {
                let how = if ctx.ports.only_reads(c) { Touch::Reads } else { Touch::Changes };
                let words = c
                    .words
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| !c.positions.contains(i))
                    .map(move |(_, w)| (w.text.clone(), how));
                let writes =
                    c.redirects.iter().filter(|r| r.writes_file()).map(|r| (r.target.text.clone(), Touch::Changes));
                words.chain(writes).collect::<Vec<_>>()
            })
            .filter(|(w, _)| !w.is_empty())
            .collect(),
        Tool::Agent { .. } | Tool::Handback { .. } | Tool::Message { .. } | Tool::Other => Vec::new(),
    }
}

/// The internals refusal (09.42–09.45).
fn internals(ctx: &Ctx<'_>, call: &Call, line: Option<&Line>, home: Option<&Path>) -> bool {
    touched(ctx, call, line).into_iter().any(|(written, how)| {
        let abs = absolute(ctx, &written, home);
        match (ctx.ports.internal(&abs), how) {
            (Internal::Root, _) => true,
            (Internal::Record | Internal::PathDir, Touch::Changes) => true,
            (Internal::PathDir, Touch::Reads) => written.split('/').any(|s| s == ".."),
            (Internal::Record, Touch::Reads) | (Internal::No, _) => false,
        }
    })
}

/// The command-line refusal (09.46): the text, when the line runs a Forge command the agent may not.
fn command_line(ctx: &Ctx<'_>, line: &Line) -> Option<String> {
    let refused = line.commands.iter().any(|c| {
        c.positions.iter().any(|&at| {
            is_forge(c.name_at(at)) && {
                let rest: Vec<&str> = c.words.iter().skip(at + 1).map(|w| w.text.as_str()).collect();
                !crate::check::agent_may_run(&rest)
            }
        })
    });
    if !refused {
        return None;
    }
    let by_hand = crate::AppError::RunByAgent.to_string();
    let offered = ctx.state.told.offered();
    Some(if offered.is_empty() { by_hand } else { format!("{by_hand}\n\n{ON_DEMAND_HEADING}\n{}", offered.join("\n")) })
}

/// What the guard reads a call as.
fn act<'a>(ctx: &Ctx<'_>, call: &'a Call, line: Option<&'a Line>) -> Act<'a> {
    match (&call.tool, line) {
        (Tool::Shell { .. }, Some(l)) => Act::Command(l),
        (Tool::Read { tool, paths }, _) => Act::Files(*tool, paths.iter().map(String::as_str).collect()),
        (Tool::Edit { tool, path, .. }, _) => Act::Files(*tool, path.iter().map(String::as_str).collect()),
        (Tool::Server { paths, .. }, _) => match ctx.server_tool(call) {
            ServerTool::Read => Act::Files(FileTool::Read, paths.iter().map(String::as_str).collect()),
            ServerTool::Edit => Act::Files(FileTool::Edit, paths.iter().map(String::as_str).collect()),
            _ => Act::Other(None),
        },
        _ => Act::Other(None),
    }
}

/// Every policy of this level on the call, with the server facet's refusal, under the one precedence (09.41).
fn policies(ctx: &Ctx<'_>, call: &Call, line: Option<&Line>, effects: &mut Vec<Effect>) -> Result<Answer, HookError> {
    if !ctx.scope.applied() {
        return Ok(Answer::NoOpinion);
    }
    let plan = ctx.ports.plan()?;
    let agent = ctx.env.actor.key();
    let counts = Counts(ctx.state.behaviour.get(&agent));
    let decided = ctx.ports.guard(
        &ToolCall { tool: &call.name, act: act(ctx, call, line) },
        &counts,
        Moment(ctx.fixed.now.saturating_mul(1000)),
    )?;
    effects.extend(decided.effects.into_iter().map(|e| Effect::Behaviour {
        agent: agent.clone(),
        policy: e.policy,
        state: e.state,
    }));
    let mut verdicts = decided.verdicts;
    verdicts.extend(test_edit_ask(ctx, call)?);
    if let Tool::Server { server, .. } = &call.tool
        && let ServerTool::Refused(says) = ctx.server_tool(call)
        && let Some(s) = plan.servers.iter().find(|s| &s.server == server)
        && let Ok(id) = ToolId::parse(&s.tool)
    {
        verdicts.push(Verdict {
            decision: Kind::Deny,
            origin: Origin::Tool(id),
            reason: Reason::new(says),
            review: None,
        });
    }
    Ok(forge_guard::precedence(verdicts))
}

/// The test-edit ask (09.50): at project level, an edit tool's change to a test file an active rule running
/// `test-edits` judges asks when it changes beyond formatting, or removes, tests that existed at the turn's base
/// and whose edit this turn did not approve (09.51).
fn test_edit_ask(ctx: &Ctx<'_>, call: &Call) -> Result<Option<Verdict>, HookError> {
    let Some(project) = applied_project(ctx) else {
        return Ok(None);
    };
    let Tool::Edit { path: Some(written), change, .. } = &call.tool else {
        return Ok(None);
    };
    let Some(path) = repo_path(ctx, &project.root, written) else {
        return Ok(None);
    };
    if !ctx.ports.plan()?.test_edits.iter().any(|r| r.at.covers(&path)) {
        return Ok(None);
    }
    let turn = &ctx.state.turn;
    let Some(found) = ctx.ports.test_edits(&path, TestText::Proposed(change), turn.base())? else {
        return Ok(None);
    };
    let approved = turn.approved();
    let named: Vec<String> = found
        .tests
        .iter()
        .filter(|t| !approved.holds(&path, &t.key))
        .map(|t| format!("\"{}\" {}", t.key, t.kind))
        .collect();
    if named.is_empty() {
        return Ok(None);
    }
    Ok(Some(Verdict {
        decision: Kind::Ask,
        origin: Origin::Item(found.rule),
        reason: Reason::new(format!("{TEST_EDIT} {path}: {}.", named.join(", "))),
        review: found.review,
    }))
}

/// The files the turn created and changed, for the reviewer (09.88).
fn turn_files(ctx: &Ctx<'_>) -> (Vec<String>, Vec<String>) {
    let Ok(now) = ctx.ports.status() else {
        return (Vec::new(), Vec::new());
    };
    let before = ctx.state.turn.base().map(|b| &b.uncommitted);
    let (mut created, mut changed) = (Vec::new(), Vec::new());
    for (path, blob) in &now.dirty {
        if before.is_some_and(|b| b.contains_key(path)) || blob.is_none() {
            continue;
        }
        if now.untracked.contains(path) { created.push(path.clone()) } else { changed.push(path.clone()) }
    }
    (created, changed)
}

/// Where an ask goes (09.80–09.85).
pub(super) fn route(ctx: &Ctx<'_>, call: &Call, verdict: &Verdict, effects: &mut Vec<Effect>) -> Response {
    let reason = verdict.reason.to_string();
    if ctx.reviewer {
        return Response::Pre(Pre::Deny(reason));
    }
    let policy = AskPolicy::of(ctx.fixed.settings.ask_review, ctx.fixed.settings.attendance, ctx.env.permission_mode);
    if policy == AskPolicy::Person {
        return Response::Pre(Pre::Ask(reason));
    }
    let rule = verdict.origin.to_string();
    let asked = Asked::Rule { rule: &rule, concern: &reason };
    Response::Pre(match ask_reviewer(ctx, call, &asked, verdict.review.as_deref(), || turn_files(ctx), effects) {
        Some((AllowDeny::Allow, text)) => Pre::Allow(text),
        Some((AllowDeny::Deny, text)) => Pre::Deny(text),
        None => Pre::Deny(texts::review_needed()),
    })
}

/// An ask routed to the reviewer (09.82–09.85, 09.86): the settled verdict and its text when one is kept for its
/// key; else `None`, the review queued once per key (its prompt names the turn's `files`, created and changed).
pub(super) fn ask_reviewer(
    ctx: &Ctx<'_>,
    call: &Call,
    asked: &Asked<'_>,
    question: Option<&str>,
    files: impl FnOnce() -> (Vec<String>, Vec<String>),
    effects: &mut Vec<Effect>,
) -> Option<(AllowDeny, String)> {
    let request = ctx.state.turn.request();
    let key = AskKey::of(asked, &call.name, &call.input, request);
    if let Some(v) = ctx.state.verdicts.get(&key) {
        return Some((v.decision, texts::settled(&v.reason)));
    }
    if !ctx.state.reviews.iter().any(|r| r.key == key) {
        let (created, changed) = files();
        let repository = ctx.scope.root().display().to_string();
        let facts = PromptFacts {
            repository: &repository,
            tool: &call.name,
            input: &call.input,
            concern: asked.concern(),
            question,
            request,
            created: &created,
            changed: &changed,
        };
        effects.push(Effect::Review(ReviewChange::Add(Review {
            key,
            prompt: prompt(&facts, ctx.fixed.budgets),
            tool: call.name.clone(),
            input: call.input.clone(),
            state: ReviewState::Waiting { since: ctx.fixed.now },
        })));
    }
    None
}

/// PreToolUse.
pub(super) fn pre_tool(ctx: &Ctx<'_>, call: &Call) -> Decision {
    let reviewer = ctx.reviewer;
    let duties = ctx.scope.holds_duties();
    if duties {
        let lifecycle =
            if reviewer { super::agents::reviewer_call(ctx, call) } else { super::agents::main_call(ctx, call) };
        if let Some(d) = lifecycle {
            return d;
        }
    }
    let mut effects = Vec::new();
    let line = match &call.tool {
        Tool::Shell { command } => match ctx.ports.line(command) {
            Ok(l) => Some(l),
            Err(e) => {
                effects.push(failed(&e, "The command could not be read"));
                None
            }
        },
        _ => None,
    };
    if duties {
        if internals(ctx, call, line.as_ref(), ctx.ports.home_dir()) {
            return deny(INTERNALS).with(effects);
        }
        if let Some(text) = line.as_ref().and_then(|l| command_line(ctx, l)) {
            return deny(text).with(effects);
        }
    }
    let response = match policies(ctx, call, line.as_ref(), &mut effects) {
        Err(e) => {
            effects.push(failed(&e, "The policies could not be judged"));
            Response::NoOpinion
        }
        Ok(Answer::NoOpinion) => Response::NoOpinion,
        Ok(Answer::Decided(v)) => match v.decision {
            Kind::Deny => Response::Pre(Pre::Deny(v.reason.to_string())),
            Kind::Ask => route(ctx, call, &v, &mut effects),
        },
    };
    let denied = matches!(response, Response::Pre(Pre::Deny(_)));
    if !reviewer
        && !denied
        && applied_project(ctx).is_some()
        && ctx.snapshotted(call)
        && let Some(id) = &call.id
    {
        match ctx.ports.bash_tree(id, Fresh::Before) {
            Ok(tree) => effects.push(Effect::Bash(id.clone(), BashSnap::Before { tree })),
            Err(HookError::SnapshotBudget(d)) => {
                effects.push(Effect::Bash(id.clone(), BashSnap::Skipped));
                effects.push(machine(format!(
                    "Snapshotting the working tree took longer than {} s, so a command's changes were left to the check when Claude stops.",
                    d.as_secs()
                )));
            }
            Err(e) => effects.push(failed(&e, "The working tree could not be snapshotted")),
        }
    }
    if !reviewer
        && !denied
        && let Some(project) = applied_project(ctx)
        && let Tool::Edit { path: Some(written), .. } = &call.tool
        && repo_path(ctx, &project.root, written).is_none()
    {
        effects.push(Effect::Mirror(absolute_path(ctx, written)));
    }
    // Forge's reviewer is never a subagent the capabilities read (05.27).
    let starts_reviewer = matches!(call.tool, Tool::Agent { kind: AgentKind::Reviewer });
    if response == Response::NoOpinion && !reviewer && !starts_reviewer {
        let (context, more) = capability_effects(ctx.ports.trigger(&hook_call(ctx, Some(call)), &ctx.state.told));
        return Decision::of(Response::context(context)).with(effects).with(more);
    }
    Decision::of(response).with(effects)
}
