//! PreToolUse (09.41–09.54): the reviewer lifecycle first, then the internals refusal and the command-line refusal,
//! then every policy of this level together under the one precedence, then where an ask goes.

use forge_capabilities::deliver::ON_DEMAND_HEADING;
use forge_core::is_forge;
use forge_guard::{Act, Answer, Decision as Kind, File, Line, Moment, Origin, Reason, ToolCall, Verdict};

use super::ask::route;
use super::events::{applied_project, hook_call, machine, outside_path, repo_path};
use super::{Ctx, Decision, Effect, Fresh, Internal, answered, capability_effects, failed};
use crate::hook::error::HookError;
use crate::hook::event::{AgentKind, Call, EditChange, Reading, Tool};
use crate::hook::response::{Pre, Response};
use crate::hook::store::BashSnap;
use crate::hook::turn::ComparedTests;

/// 09.42.
const INTERNALS: &str = "Internal files of this project's quality tooling: its checks run by themselves after each edit and when you stop; nothing here is needed for your task.";
/// 09.50: the test-edit ask's reason starts with this, then names the file and its tests.
const TEST_EDIT: &str = "Changing tests that existed before this turn needs approval:";

fn deny(reason: impl Into<String>) -> Decision {
    Decision::of(Response::Pre(Pre::Deny(reason.into())))
}

/// The internals refusal (09.42–09.45).
fn internals(ctx: &Ctx<'_>, act: &Act<'_>) -> bool {
    act.files.iter().any(|file| match ctx.ports.internal(file) {
        Internal::Root => true,
        Internal::Record => file.touch.may_change(),
        Internal::PathDir => file.touch.may_change() || file.written.split('/').any(|s| s == ".."),
        Internal::No => false,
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

/// Every policy of this level on the call, with what a server's tool file refuses, under the one precedence (09.41).
fn policies(ctx: &Ctx<'_>, call: &Call, reading: &Reading<'_>, effects: &mut Vec<Effect>) -> Result<Answer, HookError> {
    if !ctx.scope.applied() {
        return Ok(Answer::NoOpinion);
    }
    ctx.ports.session_plan()?;
    let adds = manifest_adds(ctx, reading.edit())?;
    let judged = ctx.ports.judge(&ToolCall { tool: &call.name, act: &reading.act, adds: &adds })?;
    // the call is counted once, at this moment, whatever another policy says of it (04.118)
    let counted = if judged.counts() {
        let now = Moment(ctx.fixed.now.saturating_mul(1000));
        let counted = ctx.scope.store.behaviours(&ctx.env.actor.key(), |states| judged.count(states, now));
        answered(counted, effects).unwrap_or_default()
    } else {
        Vec::new()
    };
    let mut verdicts = judged.verdicts(counted);
    verdicts.extend(test_edit_ask(ctx, call, reading.edit(), effects)?);
    verdicts.extend(reading.refused.map(|(tool, says)| Verdict {
        decision: Kind::Deny,
        origin: Origin::Tool(tool.clone()),
        reason: Reason::new(says),
        review: None,
    }));
    Ok(forge_guard::precedence(verdicts))
}

/// The packages an edit adds to a dependency manifest of the project (04.113): empty without an edit, or when the text
/// after the edit cannot be told before it runs.
fn manifest_adds(ctx: &Ctx<'_>, edit: Option<(&File, &EditChange)>) -> Result<Vec<String>, HookError> {
    let (Some(project), Some((file, change))) = (applied_project(ctx), edit) else {
        return Ok(Vec::new());
    };
    let Some(path) = repo_path(&project.root, file) else {
        return Ok(Vec::new());
    };
    ctx.ports.manifest_adds(&path, change)
}

/// The test-edit ask (09.50): at project level, an edit of a test file an active rule running
/// `test-edits` judges asks when it changes beyond formatting, or removes, tests that existed at the turn's base
/// and whose edit this turn did not approve. What it changes is kept under the call's id: the call approves it when it
/// runs (09.51).
fn test_edit_ask(
    ctx: &Ctx<'_>,
    call: &Call,
    edit: Option<(&File, &EditChange)>,
    effects: &mut Vec<Effect>,
) -> Result<Option<Verdict>, HookError> {
    let (Some(project), Some((file, change))) = (applied_project(ctx), edit) else {
        return Ok(None);
    };
    let Some(path) = repo_path(&project.root, file) else {
        return Ok(None);
    };
    let turn = &ctx.state.turn;
    let Some(found) = ctx.ports.test_edits(&path, change, turn.base())? else {
        return Ok(None);
    };
    if let Some(id) = call.id.as_ref().filter(|_| !found.tests.is_empty()) {
        let tests = found.tests.iter().map(|t| t.key.clone()).collect();
        effects.push(Effect::Compared(id.clone(), ComparedTests { path: path.clone(), tests }));
    }
    let approved = turn.approved();
    let named: Vec<String> = found
        .tests
        .iter()
        .filter(|t| !approved.holds(&path, &t.key))
        .map(|t| format!("\"{}\" {}", t.key, t.kind))
        .collect();
    Ok((!named.is_empty()).then(|| Verdict {
        decision: Kind::Ask,
        origin: Origin::Item(found.rule),
        reason: Reason::new(format!("{TEST_EDIT} {path}: {}.", named.join(", "))),
        review: found.review,
    }))
}

/// The command line of a shell call, parsed.
fn line(ctx: &Ctx<'_>, call: &Call, effects: &mut Vec<Effect>) -> Option<Line> {
    let Tool::Shell { command } = &call.tool else {
        return None;
    };
    ctx.ports.line(command).map_err(|e| effects.push(failed(&e, "The command could not be read"))).ok()
}

/// The policies' answer on the call: a deny, an ask where it goes, or no opinion.
fn answer(ctx: &Ctx<'_>, call: &Call, reading: &Reading<'_>, effects: &mut Vec<Effect>) -> Response {
    match policies(ctx, call, reading, effects) {
        Err(e) => {
            effects.push(failed(&e, "The policies could not be judged"));
            Response::NoOpinion
        }
        Ok(Answer::NoOpinion) => Response::NoOpinion,
        Ok(Answer::Decided(v)) => match v.decision {
            Kind::Deny => Response::Pre(Pre::Deny(v.reason.to_string())),
            Kind::Ask => route(ctx, call, &v, effects),
        },
    }
}

/// What is kept before a call the main agent may make at project level: the working tree's snapshot for a call
/// whose changes a snapshot collects (09.52), the file outside the repository a call edits (09.60).
fn keep_before(ctx: &Ctx<'_>, call: &Call, reading: &Reading<'_>, effects: &mut Vec<Effect>) {
    let Some(project) = applied_project(ctx) else {
        return;
    };
    if let Some(id) = call.id.as_ref().filter(|_| reading.snapshotted) {
        match ctx.ports.bash_tree(id, Fresh::Before) {
            Ok(before) => effects.push(Effect::Bash(id.clone(), BashSnap::Before { tree: before.tree })),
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
    if let Some((file, _)) = reading.edit()
        && repo_path(&project.root, file).is_none()
    {
        effects.extend(outside_path(file).map(|path| Effect::Mirror(path.to_owned())));
    }
}

/// PreToolUse.
pub(super) fn pre_tool(ctx: &Ctx<'_>, call: &Call) -> Decision {
    let reviewer = ctx.reviewer;
    let duties = ctx.scope.holds_duties();
    let mut effects = Vec::new();
    let line = line(ctx, call, &mut effects);
    let reading = ctx.reading(call, line.as_ref());
    if duties {
        let lifecycle = if reviewer {
            super::agents::reviewer_call(ctx, call, &reading.act)
        } else {
            super::agents::main_call(ctx, call)
        };
        if let Some(d) = lifecycle {
            return d.with(effects);
        }
    }
    if duties && internals(ctx, &reading.act) {
        return deny(INTERNALS).with(effects);
    }
    if let Some(text) = line.as_ref().filter(|_| duties).and_then(|l| command_line(ctx, l)) {
        return deny(text).with(effects);
    }
    let response = answer(ctx, call, &reading, &mut effects);
    if !reviewer && !matches!(response, Response::Pre(Pre::Deny(_))) {
        keep_before(ctx, call, &reading, &mut effects);
    }
    // Forge's reviewer is never a subagent the capabilities read (05.27).
    let starts_reviewer = matches!(call.tool, Tool::Agent { kind: AgentKind::Reviewer });
    if response == Response::NoOpinion && !reviewer && !starts_reviewer {
        let (context, more) = capability_effects(ctx.ports.trigger(&hook_call(ctx, Some(call))));
        return Decision::of(Response::context(context)).with(effects).with(more);
    }
    Decision::of(response).with(effects)
}
