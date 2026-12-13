//! PostToolUse and the asynchronous type check after a call (09.51, 09.55–09.68).

use std::collections::BTreeMap;
use std::path::Path;

use forge_core::world::env::Forced;

use super::events::{absolute_path, applied_project, hook_call, join, repo_path};
use super::{Ctx, Decision, Effect, Fresh, Outside, Rewake, TestText, TurnView, capability_effects, failed};
use crate::hook::event::{AgentKind, Call, Ended, Tool, ToolUseId};
use crate::hook::response::Response;
use crate::hook::review::texts;
use crate::hook::store::{BashSnap, Held};
use crate::hook::turn::RunSummary;

/// Whether the files a shell or server edit call changed are kept for its `post-tool-types` (09.66): the plan has
/// a type check and `FORGE_EDIT_TYPECHECK` is not `never`.
fn kept_for_types(ctx: &Ctx<'_>) -> bool {
    ctx.fixed.settings.edit_typecheck != Forced::Never && ctx.ports.plan().is_ok_and(|p| !p.type_units.is_empty())
}

/// The id of a call whose changes a snapshot collects: a shell call, or a server's edit tool (09.55).
fn snapshot_id<'a>(ctx: &Ctx<'_>, call: &'a Call) -> Option<&'a ToolUseId> {
    call.id.as_ref().filter(|_| ctx.snapshotted(call))
}

/// The files a call changed (09.55, 09.56).
fn changed_files(ctx: &Ctx<'_>, root: &Path, call: &Call) -> (Vec<String>, Vec<Effect>) {
    let mut effects = Vec::new();
    if let Tool::Edit { path: Some(p), .. } = &call.tool {
        return (repo_path(ctx, root, p).into_iter().collect(), effects);
    }
    let Some(id) = snapshot_id(ctx, call) else {
        return (Vec::new(), effects);
    };
    let before = match ctx.ports.bash(id) {
        Ok(Some(BashSnap::Before { tree })) => tree,
        Ok(Some(BashSnap::Changed { files })) => return (files, effects),
        Ok(Some(BashSnap::Skipped) | None) => {
            effects.push(Effect::DropBash(id.clone()));
            return (Vec::new(), effects);
        }
        Err(e) => {
            effects.push(Effect::DropBash(id.clone()));
            effects.push(failed(&e, "The call's snapshot could not be read"));
            return (Vec::new(), effects);
        }
    };
    let files = match ctx.ports.bash_tree(id, Fresh::After).and_then(|after| ctx.ports.changed(&before, &after)) {
        Ok(files) => files.into_iter().filter(|f| root.join(f).is_file()).collect(),
        Err(e) => {
            effects.push(failed(&e, "The files the call changed could not be found"));
            Vec::new()
        }
    };
    effects.push(if kept_for_types(ctx) {
        Effect::BashChanged(id.clone(), files.clone())
    } else {
        Effect::DropBash(id.clone())
    });
    (files, effects)
}

/// The files of a call an after-edit run or the type check judges: collectable, not excluded, within the
/// edit-files budget (09.57, 09.58).
fn judged(ctx: &Ctx<'_>, files: Vec<String>) -> Vec<String> {
    let mut files: Vec<String> =
        files.into_iter().filter(|f| !forge_model::is_forges_own(f) && !ctx.ports.excluded(f)).collect();
    files.truncate(ctx.fixed.budgets.edit_files);
    files
}

/// The test edits a call that ran approved (09.51): an edit tool's file, as it is now, against the turn's base.
fn approvals(ctx: &Ctx<'_>, root: &Path, call: &Call, ended: Ended) -> Vec<Effect> {
    let (Tool::Edit { path: Some(p), .. }, Ended::Ran) = (&call.tool, ended) else {
        return Vec::new();
    };
    let Some(path) = repo_path(ctx, root, p) else {
        return Vec::new();
    };
    if !ctx.ports.plan().is_ok_and(|plan| plan.test_edits.iter().any(|r| r.at.covers(&path))) {
        return Vec::new();
    }
    match ctx.ports.test_edits(&path, TestText::OnDisk, ctx.state.turn.base()) {
        Ok(Some(found)) if !found.tests.is_empty() => {
            vec![Effect::Approve { tests: found.tests.into_iter().map(|t| t.key).collect(), path }]
        }
        Ok(_) => Vec::new(),
        Err(e) => vec![failed(&e, "The edited tests could not be read")],
    }
}

/// How an after-edit run's findings reach the agent: held for the call's batch, or at once without a
/// `tool_use_id` (09.61, 09.62).
fn give(
    ctx: &Ctx<'_>,
    call: &Call,
    files: &[String],
    run: &RunSummary,
    caps: Option<String>,
) -> (Response, Vec<Effect>) {
    let mut effects: Vec<Effect> = run.notes.iter().cloned().map(Effect::Note).collect();
    if !run.advice.is_empty() {
        effects.push(Effect::Advice(run.advice.clone()));
    }
    let (unenforced, told) = not_enforced(&ctx.state.not_enforced, run);
    effects.extend(told);
    let caps = join([unenforced, caps]);
    // After a Bash edit Claude Code says nothing of a file a hook rewrote: the formatter's rewrite is said (09.59).
    let caps = match &call.tool {
        Tool::Shell { .. } => join([caps, formatted(&run.formatted)]),
        _ => caps,
    };
    let mut by_file: BTreeMap<String, Vec<String>> = files.iter().map(|f| (f.clone(), Vec::new())).collect();
    by_file.extend(run.by_file.clone());
    match &call.id {
        Some(id) => {
            effects.push(Effect::Hold(id.clone(), Held { at: ctx.fixed.now, files: by_file }));
            (Response::context(caps), effects)
        }
        None => {
            let findings = (!run.text.is_empty()).then(|| ctx.fixed.budgets.edit_lines.apply(&run.text));
            (Response::context(join([findings, caps])), effects)
        }
    }
}

/// What the agent is told of the rules not enforced (09.63), when this run changes it: the rules it judged leave
/// the list, the ones it could not judge join it with why. One line, and the effect remembering it.
fn not_enforced(told: &BTreeMap<String, String>, run: &RunSummary) -> (Option<String>, Option<Effect>) {
    let mut now = told.clone();
    for (rule, why) in &run.enforced {
        match why {
            Some(why) => now.insert(rule.clone(), why.clone()),
            None => now.remove(rule),
        };
    }
    if &now == told {
        return (None, None);
    }
    let line = if now.is_empty() {
        "Forge checks every rule again.".to_owned()
    } else {
        let each: Vec<String> = now.iter().map(|(rule, why)| format!("{rule} ({why})")).collect();
        format!("Forge is not checking these rules now: {}.", each.join("; "))
    };
    (Some(line), Some(Effect::NotEnforced(now)))
}

/// A file an edit tool wrote outside the repository, judged with the project's rules against its mirrored copy
/// (09.60).
fn outside_edit(ctx: &Ctx<'_>, call: &Call, written: &str, caps: Option<String>) -> Decision {
    let path = absolute_path(ctx, written);
    let key = path.to_string_lossy().into_owned();
    let turn = &ctx.state.turn;
    let (advice, approved) = (turn.advice(), turn.approved());
    let view = TurnView { base: turn.base(), advice: &advice, approved: &approved };
    let file = Outside { path: &path, area: ctx.ports.outside_area(&path), previous: ctx.state.mirror.get(&key) };
    match ctx.ports.outside_edit(&file, view) {
        Ok(run) => {
            let (response, effects) = give(ctx, call, &[key], &run, caps);
            Decision::of(response).with(effects)
        }
        Err(e) => Decision::of(Response::context(caps)).with([failed(&e, "The after-edit check could not run")]),
    }
}

/// PostToolUse / PostToolUseFailure (09.51, 09.55–09.63, 09.95, 05.60, 05.101–05.104).
pub(super) fn post_tool(ctx: &Ctx<'_>, call: &Call, ended: Ended) -> Decision {
    if matches!(&call.tool, Tool::Agent { kind: AgentKind::Reviewer }) {
        return if ctx.scope.holds_duties() {
            Decision::of(Response::Context(texts::RETRY.to_owned()))
        } else {
            Decision::none()
        };
    }
    let (caps, mut effects) = capability_effects(ctx.ports.trigger(&hook_call(ctx, Some(call)), &ctx.state.told));
    let Some(project) = applied_project(ctx) else {
        return Decision::of(Response::context(caps)).with(effects);
    };
    let (norms, told) = super::norms::untold(ctx);
    effects.extend(told);
    let caps = join([norms, caps]);
    if let (Tool::Shell { command }, Ended::Ran) = (&call.tool, ended)
        && let Ok(line) = ctx.ports.line(command)
    {
        let loads = ctx.ports.loads(&line);
        if !loads.is_empty() {
            effects.push(Effect::CapabilityLog(loads));
        }
    }
    let caps = match (&call.tool, awaited(ctx)) {
        (Tool::Shell { .. }, Some((lines, told, left))) => {
            effects.push(Effect::Activate(lines, left));
            join([caps, Some(told)])
        }
        _ => caps,
    };
    if let Tool::Edit { path: Some(p), .. } = &call.tool
        && repo_path(ctx, &project.root, p).is_none()
    {
        return outside_edit(ctx, call, p, caps).with(effects);
    }
    let (files, more) = changed_files(ctx, &project.root, call);
    effects.extend(more);
    let files = judged(ctx, files);
    if files.is_empty() {
        return Decision::of(Response::context(caps)).with(effects);
    }
    let turn = &ctx.state.turn;
    let cats = ctx.ports.catalogues(&files, turn.base(), &turn.catalogues());
    effects.extend(cats.notes.into_iter().map(Effect::Note));
    if !cats.given.is_empty() {
        effects.push(Effect::Catalogues(cats.given));
    }
    let caps = join([caps, (!cats.texts.is_empty()).then(|| cats.texts.join("\n\n"))]);
    let approve = approvals(ctx, &project.root, call, ended);
    let (advice, mut approved) = (turn.advice(), turn.approved());
    for a in &approve {
        if let Effect::Approve { path, tests } = a {
            for t in tests {
                approved.approve(path, t);
            }
        }
    }
    effects.extend(approve);
    let view = TurnView { base: turn.base(), advice: &advice, approved: &approved };
    let run = match ctx.ports.after_edit(&files, view) {
        Ok(r) => r,
        Err(e) => {
            effects.push(failed(&e, "The after-edit check could not run"));
            return Decision::of(Response::context(caps)).with(effects);
        }
    };
    let (response, more) = give(ctx, call, &files, &run, caps);
    Decision::of(response).with(effects).with(more)
}

/// An environment the session waited for, found now (09.115): its export lines, what the agent is told, and the
/// ecosystems still awaited.
fn awaited(ctx: &Ctx<'_>) -> Option<(Vec<String>, String, Vec<String>)> {
    let waiting = &ctx.state.awaiting.ecosystems;
    if waiting.is_empty() {
        return None;
    }
    let mut found = ctx.ports.activations();
    found.active.retain(|a| waiting.contains(&a.ecosystem));
    found.missing.clear();
    if found.active.is_empty() {
        return None;
    }
    let left = waiting.iter().filter(|w| found.active.iter().all(|a| &a.ecosystem != *w)).cloned().collect();
    let (lines, told) = found.lines();
    Some((lines, told.join("\n"), left))
}

/// What each formatter rewrote, one line per formatter: "`a.py` and `b.py` were formatted with ruff."
fn formatted(rewrote: &[(String, String)]) -> Option<String> {
    let mut by: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (path, tool) in rewrote {
        by.entry(tool).or_default().push(format!("`{path}`"));
    }
    let lines: Vec<String> = by
        .into_iter()
        .map(|(tool, mut paths)| {
            let last = paths.pop().unwrap_or_default();
            match paths.is_empty() {
                true => format!("{last} was formatted with {tool}."),
                false => format!("{} and {last} were formatted with {tool}.", paths.join(", ")),
            }
        })
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// The text a wake starts with (09.66).
const TYPE_ERRORS: &str = "The edited files have type errors:";

/// Whether the asynchronous type check runs for this session (09.68): `FORGE_EDIT_TYPECHECK` decides, else it
/// gives no opinion at once where Claude Code would wait for it (`claude -p` without streamed input).
fn types_run(ctx: &Ctx<'_>) -> bool {
    match ctx.fixed.settings.edit_typecheck {
        Forced::Always => true,
        Forced::Never => false,
        Forced::Auto => match ctx.fixed.settings.rewake {
            Rewake::Background => true,
            Rewake::ForegroundUnlessStreaming => ctx.ports.streaming_input(),
        },
    }
}

/// The asynchronous type check after a batch of calls (09.66–09.68): the running type services' errors in the
/// files the batch's calls changed wake the agent, once the whole batch has landed.
pub(super) fn post_tool_types(ctx: &Ctx<'_>, calls: &[Call]) -> Decision {
    let Some(project) = applied_project(ctx) else {
        return Decision::none();
    };
    let snapshots: Vec<&ToolUseId> = calls.iter().filter_map(|c| snapshot_id(ctx, c)).collect();
    let planned = ctx.ports.plan().is_ok_and(|p| !p.type_units.is_empty());
    if !planned || !types_run(ctx) {
        let collected =
            snapshots.into_iter().filter(|id| matches!(ctx.ports.bash(id), Ok(Some(BashSnap::Changed { .. }))));
        return Decision::none().with(collected.map(|id| Effect::DropBash(id.clone())));
    }
    let mut effects = Vec::new();
    let mut files = Vec::new();
    for call in calls {
        match (&call.tool, snapshot_id(ctx, call)) {
            (Tool::Edit { path: Some(p), .. }, _) => files.extend(repo_path(ctx, &project.root, p)),
            (_, Some(id)) => {
                effects.push(Effect::DropBash(id.clone()));
                match ctx.ports.collected(id) {
                    Ok(found) => files.extend(found.unwrap_or_default()),
                    Err(e) => effects.push(failed(&e, "The files the call changed could not be read")),
                }
            }
            _ => {}
        }
    }
    files.sort();
    files.dedup();
    let files = judged(ctx, files);
    if files.is_empty() {
        return Decision::none().with(effects);
    }
    let answer = ctx.ports.type_errors(&files, ctx.state.turn.base());
    effects.extend(answer.notes.into_iter().map(Effect::Note));
    if answer.lines.is_empty() {
        return Decision::none().with(effects);
    }
    let lines = ctx.fixed.budgets.edit_lines.apply(&answer.lines.join("\n"));
    Decision::of(Response::Wake(format!("{TYPE_ERRORS}\n{lines}"))).with(effects)
}
