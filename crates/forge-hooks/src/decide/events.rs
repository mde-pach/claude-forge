//! SessionStart, UserPromptSubmit, PostToolUse, PostToolBatch, capability triggers and Notification (spec 09).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use forge_capabilities::HookCall;
use forge_core::output::{Note, NoteKind};
use forge_core::relpath::{normalize_lexically, relative_to};
use forge_core::world::env::Forced;

use super::{
    Ctx, Decision, Effect, EnvFile, Fresh, Outside, PersonalLayer, Rewake, Terminal, TestText, TurnView,
    TypesEffect, capability_effects, failed,
};
use crate::cache::ServerTool;
use crate::event::{Call, Ended, Prompt, StartSource, Tool, ToolUseId};
use crate::response::Response;
use crate::review::texts;
use crate::scope::{Applied, Level, Project};
use crate::store::{BashSnap, Held};
use crate::turn::{PromptStep, RunSummary, on_person_prompt};
use crate::wire::is_reviewer_type;

/// The project of a project-level entry, when it was applied (09.7, 09.21).
pub(super) fn applied_project<'a>(ctx: &Ctx<'a>) -> Option<&'a Project> {
    if ctx.scope.level == Level::User {
        return None;
    }
    ctx.scope
        .project
        .as_ref()
        .filter(|p| p.applied == Applied::Yes)
}

/// The capability trigger call of this hook call.
pub(super) fn hook_call<'a>(ctx: &Ctx<'a>, call: Option<&'a Call>) -> HookCall<'a> {
    HookCall {
        event: &ctx.env.claude_event,
        tool: call.map(|c| c.name.as_str()),
        input: &ctx.env.raw,
    }
}

fn join(parts: impl IntoIterator<Item = Option<String>>) -> Option<String> {
    let parts: Vec<String> = parts
        .into_iter()
        .flatten()
        .filter(|p| !p.trim().is_empty())
        .collect();
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

/// SessionStart (09.23–09.31).
pub(super) fn session_start(ctx: &Ctx<'_>, source: StartSource) -> Decision {
    let message = ctx.fixed.settings.launcher_note.clone();
    let Some(_) = applied_project(ctx) else {
        return Decision::of(Response::Start {
            context: None,
            message,
        });
    };
    let b = ctx.fixed.budgets;
    let mut effects = vec![Effect::Sweep];
    let facts = match ctx.ports.summary() {
        Ok(s) => {
            let n = s.changed.len();
            let mut lines = vec![format!(
                "Git branch {}, {n} changed file{}{}",
                s.branch,
                if n == 1 { "" } else { "s" },
                if n > 0 { ":" } else { "." }
            )];
            lines.extend(
                s.changed
                    .iter()
                    .take(b.start_paths)
                    .map(|p| format!("  {p}")),
            );
            if n > b.start_paths {
                lines.push(format!("  ({} more)", n - b.start_paths));
            }
            if !s.commits.is_empty() {
                lines.push("Last commits:".to_owned());
                lines.extend(s.commits.iter().map(|c| format!("  {c}")));
            }
            lines.truncate(b.start_lines);
            Some(lines.join("\n"))
        }
        Err(e) => {
            effects.push(failed(&e, "SessionStart could not read the repository"));
            None
        }
    };
    let compacted = match source {
        StartSource::Compact => ctx.state.told.after_compaction(),
        StartSource::Startup | StartSource::Resume | StartSource::Clear => None,
    };
    let mut path_lines = None;
    match ctx.ports.plan() {
        Ok(plan) => {
            let mut exports: Vec<String> = ctx
                .ports
                .path_dirs(&plan.exposed)
                .iter()
                .map(|d| format!("export PATH={}:$PATH", d.display()))
                .collect();
            // 09.27: a personal layer is a variable when the tool reads one, else the option the agent passes.
            let mut options = Vec::new();
            for layer in ctx.ports.personal_layers() {
                match layer {
                    PersonalLayer::Variable(var, path) => {
                        exports.push(format!("export {var}='{}'", path.display()));
                    }
                    PersonalLayer::Option(tool, arg, path) => {
                        options.push(format!("run {tool} with {arg} {path}"));
                    }
                }
            }
            if !options.is_empty() {
                path_lines = Some(options.join("\n"));
            }
            if !exports.is_empty() {
                match ctx.fixed.settings.env_file {
                    EnvFile::Given => effects.push(Effect::Export(exports)),
                    EnvFile::Absent => {
                        path_lines = join([
                            path_lines.take(),
                            Some(format!("Run commands with:\n{}", exports.join("\n"))),
                        ])
                    }
                }
            }
            if !plan.type_units.is_empty() {
                effects.push(Effect::Types(TypesEffect::Start(plan.type_units.clone())));
            }
        }
        Err(e) => effects.push(failed(&e, "The session plan could not be built")),
    }
    Decision::of(Response::Start {
        context: join([facts, path_lines, compacted]),
        message,
    })
    .with(effects)
}

/// UserPromptSubmit (09.32–09.40).
pub(super) fn prompt(ctx: &Ctx<'_>, prompt: &Prompt) -> Decision {
    let Prompt::Person(text) = prompt else {
        return Decision::none();
    };
    if applied_project(ctx).is_none() {
        return Decision::none();
    }
    let mut effects = Vec::new();
    let mut memory = ctx.state.told.clone();
    match on_person_prompt(ctx.state.turn.clone(), text, ctx.fixed.budgets, || {
        ctx.ports.snapshot()
    }) {
        PromptStep::Continued(turn) => effects.push(Effect::SetTurn(turn)),
        PromptStep::Opened { turn, replaced } => {
            if let Some(old) = replaced.filter(|o| turn.base().is_none_or(|b| b.id != o.id)) {
                effects.push(Effect::DropBase(old.id));
            }
            if let Some(base) = turn.base().filter(|b| !b.uncommitted.is_empty()) {
                effects.push(Effect::Types(TypesEffect::Changed(
                    base.uncommitted.keys().cloned().collect(),
                )));
            }
            effects.push(Effect::SetTurn(turn));
            effects.push(Effect::ClearMirror);
            memory = memory.turn_opened();
            effects.push(Effect::Told(memory.clone()));
        }
        PromptStep::NoSnapshot(turn, note) => {
            effects.extend([Effect::SetTurn(turn), Effect::Note(note)])
        }
    }
    let (context, more) = capability_effects(ctx.ports.trigger(&hook_call(ctx, None), &memory));
    Decision::of(Response::context(context))
        .with(effects)
        .with(more)
}

/// The changed files' repository paths: under `.forge/`, `.claude/` or `.git/` at any depth never (09.57).
fn collectable(path: &str) -> bool {
    const NEVER: &[&str] = &[".forge", ".claude", ".git"];
    !path.split('/').any(|seg| NEVER.contains(&seg))
}

/// A path a call names, absolute and normalised.
pub(super) fn absolute_path(ctx: &Ctx<'_>, written: &str) -> PathBuf {
    let p = PathBuf::from(written);
    normalize_lexically(&if p.is_absolute() {
        p
    } else {
        ctx.scope.cwd.join(p)
    })
}

/// A path a call names, as a repository path; `None` outside the repository.
pub(super) fn repo_path(ctx: &Ctx<'_>, root: &Path, written: &str) -> Option<String> {
    relative_to(root, &absolute_path(ctx, written))
}

/// Whether the files a shell or server edit call changed are kept for its `post-tool-types` (09.66): the plan has
/// a type check and `FORGE_EDIT_TYPECHECK` is not `never`.
fn kept_for_types(ctx: &Ctx<'_>) -> bool {
    ctx.fixed.settings.edit_typecheck != Forced::Never
        && ctx.ports.plan().is_ok_and(|p| !p.type_units.is_empty())
}

/// The id of a call whose changes a snapshot collects: a shell call, or a server's edit tool (09.55).
fn snapshot_id<'a>(ctx: &Ctx<'_>, call: &'a Call) -> Option<&'a ToolUseId> {
    let snapshotted = match &call.tool {
        Tool::Shell { .. } => true,
        Tool::Server { server, tool, .. } => matches!(
            ctx.ports.plan().map(|p| p.server_tool(server, tool)),
            Ok(ServerTool::Edit)
        ),
        _ => false,
    };
    call.id.as_ref().filter(|_| snapshotted)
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
    let before = match ctx.scope.store.bash(id) {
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
    let files = match ctx
        .ports
        .bash_tree(id, Fresh::After)
        .and_then(|after| ctx.ports.changed(&before, &after))
    {
        Ok(files) => files
            .into_iter()
            .filter(|f| root.join(f).is_file())
            .collect(),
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
    let mut files: Vec<String> = files
        .into_iter()
        .filter(|f| collectable(f) && !ctx.ports.excluded(f))
        .collect();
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
    if !ctx
        .ports
        .plan()
        .is_ok_and(|plan| plan.test_edits.iter().any(|r| r.at.covers(&path)))
    {
        return Vec::new();
    }
    match ctx
        .ports
        .test_edits(&path, TestText::OnDisk, ctx.state.turn.base())
    {
        Ok(Some(found)) if !found.tests.is_empty() => vec![Effect::Approve {
            tests: found.tests.into_iter().map(|t| t.key).collect(),
            path,
        }],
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
    let mut by_file: BTreeMap<String, Vec<String>> =
        files.iter().map(|f| (f.clone(), Vec::new())).collect();
    by_file.extend(run.by_file.clone());
    match &call.id {
        Some(id) => {
            effects.push(Effect::Hold(
                id.clone(),
                Held {
                    at: ctx.fixed.now,
                    files: by_file,
                },
            ));
            (Response::context(caps), effects)
        }
        None => {
            let findings =
                (!run.text.is_empty()).then(|| ctx.fixed.budgets.edit_lines.apply(&run.text));
            (Response::context(join([findings, caps])), effects)
        }
    }
}

/// A file an edit tool wrote outside the repository, judged with the project's rules against its mirrored copy
/// (09.60).
fn outside_edit(ctx: &Ctx<'_>, call: &Call, written: &str, caps: Option<String>) -> Decision {
    let path = absolute_path(ctx, written);
    let key = path.to_string_lossy().into_owned();
    let turn = &ctx.state.turn;
    let (advice, approved) = (turn.advice(), turn.approved());
    let view = TurnView {
        base: turn.base(),
        advice: &advice,
        approved: &approved,
    };
    let file = Outside {
        path: &path,
        area: ctx.ports.outside_area(&path),
        previous: ctx.state.mirror.get(&key),
    };
    match ctx.ports.outside_edit(&file, view) {
        Ok(run) => {
            let (response, effects) = give(ctx, call, &[key], &run, caps);
            Decision::of(response).with(effects)
        }
        Err(e) => Decision::of(Response::context(caps))
            .with([failed(&e, "The after-edit check could not run")]),
    }
}

/// PostToolUse / PostToolUseFailure (09.51, 09.55–09.63, 09.95, 05.60).
pub(super) fn post_tool(ctx: &Ctx<'_>, call: &Call, ended: Ended) -> Decision {
    if super::pre::is_reviewer(ctx) {
        return Decision::none();
    }
    let reviewer_call = matches!(&call.tool, Tool::Agent { subagent_type } if is_reviewer_type(subagent_type.as_deref()));
    if reviewer_call {
        return if ctx.scope.holds_duties() {
            Decision::of(Response::Context(texts::RETRY.to_owned()))
        } else {
            Decision::none()
        };
    }
    let (caps, mut effects) = capability_effects(
        ctx.ports
            .trigger(&hook_call(ctx, Some(call)), &ctx.state.told),
    );
    if ctx.scope.level == Level::User {
        return Decision::of(Response::context(caps)).with(effects);
    }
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
    let approve = approvals(ctx, &project.root, call, ended);
    let turn = &ctx.state.turn;
    let (advice, mut approved) = (turn.advice(), turn.approved());
    for a in &approve {
        if let Effect::Approve { path, tests } = a {
            for t in tests {
                approved.approve(path, t);
            }
        }
    }
    effects.extend(approve);
    let view = TurnView {
        base: turn.base(),
        advice: &advice,
        approved: &approved,
    };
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

/// The asynchronous type check after a call (09.66–09.68): the running type services' new errors in the files
/// the call changed wake the agent.
pub(super) fn post_tool_types(ctx: &Ctx<'_>, call: &Call) -> Decision {
    if super::pre::is_reviewer(ctx) {
        return Decision::none();
    }
    let Some(project) = applied_project(ctx) else {
        return Decision::none();
    };
    let snapshot = snapshot_id(ctx, call);
    let planned = ctx.ports.plan().is_ok_and(|p| !p.type_units.is_empty());
    if !planned || !types_run(ctx) {
        let collected = snapshot
            .filter(|id| matches!(ctx.scope.store.bash(id), Ok(Some(BashSnap::Changed { .. }))));
        return Decision::none().with(collected.map(|id| Effect::DropBash(id.clone())));
    }
    let mut effects = Vec::new();
    let files = match (&call.tool, snapshot) {
        (Tool::Edit { path: Some(p), .. }, _) => {
            repo_path(ctx, &project.root, p).into_iter().collect()
        }
        (_, Some(id)) => {
            effects.push(Effect::DropBash(id.clone()));
            match ctx.ports.collected(id) {
                Ok(files) => files.unwrap_or_default(),
                Err(e) => {
                    effects.push(failed(&e, "The files the call changed could not be read"));
                    Vec::new()
                }
            }
        }
        _ => Vec::new(),
    };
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

/// PostToolBatch (09.64, 09.65).
pub(super) fn batch_end(ctx: &Ctx<'_>, ids: &[ToolUseId]) -> Decision {
    let mut last: BTreeMap<&str, &Vec<String>> = BTreeMap::new();
    let mut held = Vec::new();
    for id in ids {
        if let Some(h) = ctx.state.held.get(id) {
            held.push(id.clone());
            for (file, lines) in &h.files {
                last.insert(file, lines);
            }
        }
    }
    if held.is_empty() {
        return Decision::none();
    }
    let text: Vec<String> = last.values().flat_map(|l| l.iter().cloned()).collect();
    let response = if text.is_empty() {
        Response::NoOpinion
    } else {
        Response::Context(ctx.fixed.budgets.edit_lines.apply(&text.join("\n")))
    };
    Decision::of(response).with([Effect::Release(held)])
}

/// A capability trigger's own entry (09.99).
pub(super) fn trigger(ctx: &Ctx<'_>, call: Option<&Call>) -> Decision {
    if applied_project(ctx).is_none() || super::pre::is_reviewer(ctx) {
        return Decision::none();
    }
    let (context, effects) =
        capability_effects(ctx.ports.trigger(&hook_call(ctx, call), &ctx.state.told));
    Decision::of(Response::context(context)).with(effects)
}

const ATTENTION: &str = "Claude Code needs your attention";

/// Notification (09.101).
pub(super) fn notification(ctx: &Ctx<'_>, message: &str) -> Decision {
    let msg: String = message
        .chars()
        .filter(|c| !c.is_control())
        .take(ctx.fixed.budgets.notification_chars)
        .collect();
    let msg = if msg.trim().is_empty() {
        ATTENTION.to_owned()
    } else {
        msg
    };
    let seq = match ctx.fixed.settings.terminal {
        Terminal::Osc9 => format!("\u{1b}]9;{msg}\u{7}"),
        Terminal::Osc777 => format!("\u{1b}]777;notify;Claude Code;{msg}\u{7}"),
    };
    Decision::of(Response::Terminal(seq))
}

/// A note of kind `machine`.
pub(super) fn machine(text: impl Into<String>) -> Effect {
    Effect::Note(Note::new(NoteKind::Machine, text))
}
