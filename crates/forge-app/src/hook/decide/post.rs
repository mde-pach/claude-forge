//! PostToolUse and the asynchronous type check after a call (09.51, 09.55–09.68).

use std::collections::BTreeMap;
use std::path::Path;

use forge_core::text::{and_list, paragraphs};
use forge_core::world::env::Forced;

use super::events::{absolute_path, applied_project, hook_call, machine, repo_path};
use super::{Ctx, Decision, Effect, Fresh, Outside, Rewake, TestText, TurnView, answered, capability_effects, failed};
use crate::hook::event::{AgentKind, Call, EditChange, Ended, Tool, ToolUseId};
use crate::hook::response::Response;
use crate::hook::review::{self, texts};
use crate::hook::store::{BashSnap, Held};
use crate::hook::turn::RunSummary;

/// Whether the files a shell or server edit call changed are kept for its `post-tool-types` (09.66): the plan has
/// a type check and `FORGE_EDIT_TYPECHECK` is not `never`.
fn kept_for_types(ctx: &Ctx<'_>) -> bool {
    ctx.fixed.settings.edit_typecheck != Forced::Never
        && ctx.ports.session_plan().is_ok_and(|s| !s.type_units.is_empty())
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
        Some(BashSnap::Before { tree }) => tree,
        Some(BashSnap::Changed { files }) => return (files, effects),
        Some(BashSnap::Skipped) | None => {
            effects.push(Effect::DropBash(id.clone()));
            return (Vec::new(), effects);
        }
    };
    let after = ctx.ports.bash_tree(id, Fresh::After);
    let changed = after.and_then(|after| Ok((ctx.ports.changed(&before, &after.tree)?, after.left_out)));
    let files = match changed {
        Ok((files, left_out)) => {
            effects.extend(left_out.map(|why| {
                machine(format!("Some of the files a command changed are not known, git could not read them: {why}"))
            }));
            files.into_iter().filter(|f| root.join(f).is_file()).collect()
        }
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

/// The files of a call an after-edit run or the type check judges, within the edit-files budget (09.57, 09.58).
fn judged(ctx: &Ctx<'_>, files: Vec<String>, effects: &mut Vec<Effect>) -> Vec<String> {
    if files.is_empty() {
        return files;
    }
    let mut files = ctx.ports.judged(files).unwrap_or_else(|e| {
        effects.push(failed(&e, "Which of the edited files are judged could not be told"));
        Vec::new()
    });
    files.truncate(ctx.fixed.budgets.edit_files);
    files
}

/// The test edits a call that ran approved (09.51): the file it edits, as it is now, against the turn's base. An edit
/// whose text its call did not tell asked nothing, so it approves nothing.
fn approvals(ctx: &Ctx<'_>, root: &Path, call: &Call, ended: Ended) -> Vec<Effect> {
    let edit = ctx.reading(call, None).edit.filter(|e| *e.change != EditChange::Unknown);
    let (Some(edit), Ended::Ran) = (edit, ended) else {
        return Vec::new();
    };
    let Some(path) = repo_path(ctx, root, &edit.path) else {
        return Vec::new();
    };
    if ctx.ports.session_plan().is_err() {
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
/// `tool_use_id` (09.61, 09.62). Advice the turn has shown since the run began is left out (08.52).
fn give(
    ctx: &Ctx<'_>,
    call: &Call,
    files: &[String],
    mut run: RunSummary,
    caps: Option<String>,
) -> (Response, Vec<Effect>) {
    let store = &ctx.scope.store;
    let mut effects: Vec<Effect> = std::mem::take(&mut run.notes).into_iter().map(Effect::Note).collect();
    if !run.findings.is_empty() {
        answered(store.turn(|t| t.claim_advice(&mut run)), &mut effects);
    }
    let unenforced = not_enforced(ctx, &run, &mut effects);
    let caps = paragraphs([unenforced, caps].into_iter().flatten());
    // After a Bash edit Claude Code says nothing of a file a hook rewrote: the formatter's rewrite is said (09.59).
    let caps = match &call.tool {
        Tool::Shell { .. } => paragraphs([caps, formatted(&run.formatted)].into_iter().flatten()),
        _ => caps,
    };
    match &call.id {
        Some(id) => {
            let mut by_file: BTreeMap<String, Vec<String>> = files.iter().map(|f| (f.clone(), Vec::new())).collect();
            by_file.extend(run.by_file());
            effects.push(Effect::Hold(id.clone(), Held { at: ctx.fixed.now, files: by_file }));
            (Response::context(caps), effects)
        }
        None => {
            let text = run.text();
            let findings = (!text.is_empty()).then(|| ctx.fixed.budgets.edit_lines.apply(&text));
            (Response::context(paragraphs([findings, caps].into_iter().flatten())), effects)
        }
    }
}

/// What the agent is told of the rules not enforced (09.63), when this run changes it: the rules it judged leave
/// the list, the ones it could not judge join it with why. One line.
fn not_enforced(ctx: &Ctx<'_>, run: &RunSummary, effects: &mut Vec<Effect>) -> Option<String> {
    if run.enforced.is_empty() {
        return None;
    }
    let now = answered(ctx.scope.store.not_enforced(&run.enforced), effects).flatten()?;
    if now.is_empty() {
        return Some("Forge checks every rule again.".to_owned());
    }
    let each: Vec<String> = now.iter().map(|(rule, why)| format!("{rule} ({why})")).collect();
    Some(format!("Forge is not checking these rules now: {}.", each.join("; ")))
}

/// A file an edit tool wrote outside the repository, judged with the project's rules against its mirrored copy
/// (09.60).
fn outside_edit(ctx: &Ctx<'_>, call: &Call, written: &str, caps: Option<String>) -> Decision {
    let path = absolute_path(ctx, written);
    let key = path.to_string_lossy().into_owned();
    let view = TurnView::of(&ctx.state.turn);
    let file = Outside { path: &path, area: ctx.ports.outside_area(&path), previous: ctx.state.mirror.get(&key) };
    match ctx.ports.outside_edit(&file, view) {
        Ok(run) => {
            let (response, effects) = give(ctx, call, &[key], run, caps);
            Decision::of(response).with(effects)
        }
        Err(e) => Decision::of(Response::context(caps)).with([failed(&e, "The after-edit check could not run")]),
    }
}

/// PostToolUse / PostToolUseFailure (09.51, 09.55–09.63, 09.95, 05.60, 05.101–05.104).
pub(super) fn post_tool(ctx: &Ctx<'_>, call: &Call, ended: Ended) -> Decision {
    if matches!(&call.tool, Tool::Agent { kind: AgentKind::Reviewer }) {
        return if ctx.scope.holds_duties() {
            let settled = review::settled_by(&ctx.state.reviews, call.id.as_ref());
            Decision::of(Response::Context(if settled { texts::RETRY } else { texts::NO_VERDICT }.to_owned()))
        } else {
            Decision::none()
        };
    }
    let (caps, mut effects) = capability_effects(ctx.ports.trigger(&hook_call(ctx, Some(call))));
    let Some(project) = applied_project(ctx) else {
        return Decision::of(Response::context(caps)).with(effects);
    };
    let norms = super::norms::untold(ctx, &mut effects);
    let caps = paragraphs([norms, caps].into_iter().flatten());
    if let (Tool::Shell { command }, Ended::Ran) = (&call.tool, ended)
        && let Ok(line) = ctx.ports.line(command)
    {
        let loads = ctx.ports.loads(&line);
        if !loads.is_empty() {
            effects.push(Effect::CapabilityLog(loads));
        }
    }
    if let Tool::Edit { path: Some(p), .. } = &call.tool
        && repo_path(ctx, &project.root, p).is_none()
    {
        return outside_edit(ctx, call, p, caps).with(effects);
    }
    let (files, more) = changed_files(ctx, &project.root, call);
    effects.extend(more);
    let files = judged(ctx, files, &mut effects);
    if files.is_empty() {
        return Decision::of(Response::context(caps)).with(effects);
    }
    let turn = &ctx.state.turn;
    let cats = ctx.ports.catalogues(&files, turn.base(), &turn.catalogues());
    effects.extend(cats.notes.into_iter().map(Effect::Note));
    let caps = paragraphs([caps, catalogues(ctx, cats.texts, &mut effects)].into_iter().flatten());
    let approve = approvals(ctx, &project.root, call, ended);
    let mut view = TurnView::of(turn);
    for a in &approve {
        if let Effect::Approve { path, tests } = a {
            for t in tests {
                view.approved.approve(path, t);
            }
        }
    }
    effects.extend(approve);
    let run = match ctx.ports.after_edit(&files, view) {
        Ok(r) => r,
        Err(e) => {
            effects.push(failed(&e, "The after-edit check could not run"));
            return Decision::of(Response::context(caps)).with(effects);
        }
    };
    let (response, more) = give(ctx, call, &files, run, caps);
    Decision::of(response).with(effects).with(more)
}

/// The catalogue texts this turn had not given, now given (05.102).
fn catalogues(ctx: &Ctx<'_>, found: Vec<(String, String)>, effects: &mut Vec<Effect>) -> Option<String> {
    if found.is_empty() {
        return None;
    }
    let ids = found.iter().map(|(id, _)| id.clone()).collect();
    let given = answered(ctx.scope.store.turn(|t| t.claim_catalogues(ids)), effects)?;
    paragraphs(found.into_iter().filter(|(id, _)| given.contains(id)).map(|(_, text)| text))
}

/// What each formatter rewrote, one line per formatter: "`a.py` and `b.py` were formatted with ruff."
fn formatted(rewrote: &[(String, String)]) -> Option<String> {
    let mut by: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (path, tool) in rewrote {
        by.entry(tool).or_default().push(format!("`{path}`"));
    }
    let line = |(tool, paths): (&str, Vec<String>)| {
        let were = if paths.len() == 1 { "was" } else { "were" };
        format!("{} {were} formatted with {tool}.", and_list(&paths))
    };
    let lines: Vec<String> = by.into_iter().map(line).collect();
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
    let planned = ctx.ports.session_plan().is_ok_and(|s| !s.type_units.is_empty());
    if !planned || !types_run(ctx) {
        let collected = snapshots.into_iter().filter(|id| matches!(ctx.ports.bash(id), Some(BashSnap::Changed { .. })));
        return Decision::none().with(collected.map(|id| Effect::DropBash(id.clone())));
    }
    let mut effects = Vec::new();
    let mut files = Vec::new();
    for call in calls {
        match (&call.tool, snapshot_id(ctx, call)) {
            (Tool::Edit { path: Some(p), .. }, _) => files.extend(repo_path(ctx, &project.root, p)),
            (_, Some(id)) => {
                effects.push(Effect::DropBash(id.clone()));
                files.extend(ctx.ports.collected(id).unwrap_or_default());
            }
            _ => {}
        }
    }
    files.sort();
    files.dedup();
    let files = judged(ctx, files, &mut effects);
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
