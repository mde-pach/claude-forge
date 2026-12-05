//! SessionStart, UserPromptSubmit, PostToolUse, PostToolBatch, capability triggers and Notification (spec 09).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use forge_capabilities::HookCall;
use forge_core::output::{Note, NoteKind};
use forge_core::relpath::{normalize_lexically, relative_to};

use super::{
    Ctx, Decision, Effect, EnvFile, Fresh, Terminal, TypesEffect, capability_effects, failed,
};
use crate::cache::ServerTool;
use crate::event::{Call, Ended, Prompt, StartSource, Tool, ToolUseId};
use crate::response::Response;
use crate::review::texts;
use crate::scope::{Applied, Level, Project};
use crate::store::{BashSnap, Held};
use crate::turn::{PromptStep, on_person_prompt};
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
            let exports: Vec<String> = ctx
                .ports
                .path_dirs(&plan.exposed)
                .iter()
                .map(|d| format!("export PATH={}:$PATH", d.display()))
                .collect();
            if !exports.is_empty() {
                match ctx.fixed.settings.env_file {
                    EnvFile::Given => effects.push(Effect::Export(exports)),
                    EnvFile::Absent => {
                        path_lines = Some(format!("Run commands with:\n{}", exports.join("\n")))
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
            if let Some(base) = turn.base() {
                effects.push(Effect::Types(TypesEffect::Changed(
                    base.uncommitted.keys().cloned().collect(),
                )));
            }
            effects.push(Effect::SetTurn(turn));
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

/// A path a call names, as a repository path; `None` outside the repository.
fn repo_path(ctx: &Ctx<'_>, root: &Path, written: &str) -> Option<String> {
    let p = PathBuf::from(written);
    let abs = if p.is_absolute() {
        p
    } else {
        ctx.scope.cwd.join(p)
    };
    relative_to(root, &normalize_lexically(&abs))
}

/// The files a call changed (09.55, 09.56).
fn changed_files(ctx: &Ctx<'_>, root: &Path, call: &Call) -> (Vec<String>, Vec<Effect>) {
    let mut effects = Vec::new();
    let from_snapshot = |effects: &mut Vec<Effect>, id: &ToolUseId| -> Vec<String> {
        effects.push(Effect::DropBash(id.clone()));
        let before = match ctx.scope.store.bash(id) {
            Ok(Some(BashSnap::Before { tree })) => tree,
            Ok(Some(BashSnap::Skipped) | None) => return Vec::new(),
            Err(e) => {
                effects.push(failed(&e, "The call's snapshot could not be read"));
                return Vec::new();
            }
        };
        match ctx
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
        }
    };
    let files = match &call.tool {
        Tool::Edit { path: Some(p) } => repo_path(ctx, root, p).into_iter().collect(),
        Tool::Shell { .. } => call
            .id
            .as_ref()
            .map(|id| from_snapshot(&mut effects, id))
            .unwrap_or_default(),
        Tool::Server { server, tool, .. } => {
            match ctx.ports.plan().map(|p| p.server_tool(server, tool)) {
                Ok(ServerTool::Edit) => call
                    .id
                    .as_ref()
                    .map(|id| from_snapshot(&mut effects, id))
                    .unwrap_or_default(),
                _ => Vec::new(),
            }
        }
        _ => Vec::new(),
    };
    (files, effects)
}

/// PostToolUse / PostToolUseFailure (09.55–09.63, 09.95, 05.60).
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
    if let (Tool::Shell { command }, Ended::Ran) = (&call.tool, ended)
        && let Ok(line) = ctx.ports.line(command)
    {
        let loads = ctx.ports.loads(&line);
        if !loads.is_empty() {
            effects.push(Effect::CapabilityLog(loads));
        }
    }
    let (files, more) = changed_files(ctx, &project.root, call);
    effects.extend(more);
    let mut files: Vec<String> = files
        .into_iter()
        .filter(|f| collectable(f) && !ctx.ports.excluded(f))
        .collect();
    files.truncate(ctx.fixed.budgets.edit_files);
    if files.is_empty() {
        return Decision::of(Response::context(caps)).with(effects);
    }
    let turn = &ctx.state.turn;
    let run = match ctx.ports.after_edit(&files, turn.base(), &turn.advice()) {
        Ok(r) => r,
        Err(e) => {
            effects.push(failed(&e, "The after-edit check could not run"));
            return Decision::of(Response::context(caps)).with(effects);
        }
    };
    effects.extend(run.notes.iter().cloned().map(Effect::Note));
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
            Decision::of(Response::context(caps)).with(effects)
        }
        None => {
            let findings =
                (!run.text.is_empty()).then(|| ctx.fixed.budgets.edit_lines.apply(&run.text));
            Decision::of(Response::context(join([findings, caps]))).with(effects)
        }
    }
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
