//! SessionStart, UserPromptSubmit, PostToolUse, PostToolBatch, capability triggers and Notification (spec 09).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use forge_capabilities::HookCall;
use forge_core::output::{Note, NoteKind};
use forge_core::relpath::{normalize_lexically, relative_to};

use super::{Ctx, Decision, Effect, EnvFile, PersonalLayer, Terminal, TypesEffect, capability_effects, failed};
use crate::hook::budgets::Budgets;
use crate::hook::cache::SessionPlan;
use crate::hook::event::{Call, Prompt, StartSource, ToolUseId};
use crate::hook::response::Response;
use crate::hook::scope::{Applied, Level, Project};
use crate::hook::snapshot::RepoSummary;
use crate::hook::turn::{PromptStep, on_person_prompt};

/// The project of a project-level entry, when it was applied (09.7, 09.21).
pub(super) fn applied_project<'a>(ctx: &Ctx<'a>) -> Option<&'a Project> {
    if ctx.scope.level == Level::User {
        return None;
    }
    ctx.scope.project.as_ref().filter(|p| p.applied == Applied::Yes)
}

/// The capability trigger call of this hook call.
pub(super) fn hook_call<'a>(ctx: &Ctx<'a>, call: Option<&'a Call>) -> HookCall<'a> {
    HookCall { event: &ctx.env.claude_event, tool: call.map(|c| c.name.as_str()), input: &ctx.env.raw }
}

pub(super) fn join(parts: impl IntoIterator<Item = Option<String>>) -> Option<String> {
    let parts: Vec<String> = parts.into_iter().flatten().filter(|p| !p.trim().is_empty()).collect();
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

/// The repository facts SessionStart gives: the branch, the changed files and the last commits (09.24).
fn git_facts(s: &RepoSummary, b: &Budgets) -> String {
    let n = s.changed.len();
    let mut lines = vec![format!(
        "Git branch {}, {n} changed file{}{}",
        s.branch,
        if n == 1 { "" } else { "s" },
        if n > 0 { ":" } else { "." }
    )];
    lines.extend(s.changed.iter().take(b.start_paths).map(|p| format!("  {p}")));
    if n > b.start_paths {
        lines.push(format!("  ({} more)", n - b.start_paths));
    }
    if !s.commits.is_empty() {
        lines.push("Last commits:".to_owned());
        lines.extend(s.commits.iter().map(|c| format!("  {c}")));
    }
    lines.truncate(b.start_lines);
    lines.join("\n")
}

/// How the session's commands reach the exposed tools and the personal layers (09.26, 09.27): exported to the
/// env file when there is one, else told; the type services started.
fn session_env(ctx: &Ctx<'_>, plan: &SessionPlan, effects: &mut Vec<Effect>) -> Option<String> {
    let mut exports: Vec<String> =
        ctx.ports.launch_dirs(&plan.exposed).iter().map(|d| format!("export PATH={}:$PATH", d.display())).collect();
    // 09.114: the project's environment activated, after the launchers so its own tools come first
    let activations = ctx.ports.activations();
    let (activated, said) = activations.lines();
    exports.extend(activated);
    if !activations.missing.is_empty() && ctx.fixed.settings.env_file == EnvFile::Given {
        effects.push(Effect::Await(activations.missing.iter().map(|(id, _)| id.clone()).collect()));
    }
    let said = (!said.is_empty()).then(|| said.join("\n"));
    // 09.27: a personal layer is a variable when the tool reads one, else the option the agent passes.
    let mut options = Vec::new();
    for layer in ctx.ports.personal_layers() {
        match layer {
            PersonalLayer::Variable(var, path) => exports.push(format!("export {var}='{}'", path.display())),
            PersonalLayer::Option(tool, arg, path) => options.push(format!("run {tool} with {arg} {path}")),
        }
    }
    let options = join([said, (!options.is_empty()).then(|| options.join("\n"))]);
    let told = match ctx.fixed.settings.env_file {
        _ if exports.is_empty() => options,
        EnvFile::Given => {
            effects.push(Effect::Export(exports));
            options
        }
        EnvFile::Absent => join([options, Some(format!("Run commands with:\n{}", exports.join("\n")))]),
    };
    if !plan.type_units.is_empty() {
        effects.push(Effect::Types(TypesEffect::Start(plan.type_units.clone())));
    }
    told
}

/// The session line (11.42): the newest two waiting notes (`not-applicable` aside), each with its next step, and how
/// many more wait; `None` when none waits.
fn session_line(notes: Vec<forge_core::output::Note>) -> Option<String> {
    let waiting: Vec<_> =
        notes.into_iter().rev().filter(|n| n.kind != forge_core::output::NoteKind::NotApplicable).collect();
    let mut lines = Vec::new();
    for n in waiting.iter().take(2) {
        lines.push(format!("Forge: {n}"));
        if let Some(step) = &n.next {
            lines.push(format!("  {step}"));
        }
    }
    if waiting.len() > 2 {
        lines.push(format!("Forge: and {} more (forge status)", waiting.len() - 2));
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// SessionStart (09.23–09.31, 09.113).
pub(super) fn session_start(ctx: &Ctx<'_>, source: StartSource) -> Decision {
    let launcher = ctx.fixed.settings.launcher_note.clone();
    if applied_project(ctx).is_none() {
        return Decision::of(Response::Start { context: None, message: launcher });
    }
    let message = join_lines([launcher, session_line(ctx.ports.waiting_notes())]);
    let mut effects = vec![Effect::Sweep];
    let facts = match ctx.ports.summary() {
        Ok(s) => Some(git_facts(&s, ctx.fixed.budgets)),
        Err(e) => {
            effects.push(failed(&e, "SessionStart could not read the repository"));
            None
        }
    };
    let compacted = match source {
        StartSource::Compact => ctx.state.told.after_compaction(),
        StartSource::Startup | StartSource::Resume | StartSource::Clear => None,
    };
    let path_lines = match ctx.ports.plan() {
        Ok(plan) => session_env(ctx, plan, &mut effects),
        Err(e) => {
            effects.push(failed(&e, "The session plan could not be built"));
            None
        }
    };
    Decision::of(Response::Start { context: join([facts, path_lines, compacted]), message }).with(effects)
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
    match on_person_prompt(ctx.state.turn.clone(), text, ctx.fixed.budgets, || ctx.ports.snapshot()) {
        PromptStep::Continued(turn) => effects.push(Effect::SetTurn(turn)),
        PromptStep::Opened { turn, replaced } => {
            if let Some(old) = replaced.filter(|o| turn.base().is_none_or(|b| b.id != o.id)) {
                effects.push(Effect::DropBase(old.id));
            }
            if let Some(base) = turn.base().filter(|b| !b.uncommitted.is_empty()) {
                effects.push(Effect::Types(TypesEffect::Changed(base.uncommitted.keys().cloned().collect())));
            }
            effects.push(Effect::SetTurn(turn));
            effects.push(Effect::ClearMirror);
            memory = memory.turn_opened();
            effects.push(Effect::Told(memory.clone()));
        }
        PromptStep::NoSnapshot(turn, note) => effects.extend([Effect::SetTurn(turn), Effect::Note(note)]),
    }
    let (context, more) = capability_effects(ctx.ports.trigger(&hook_call(ctx, None), &memory));
    Decision::of(Response::context(context)).with(effects).with(more)
}

/// A path a call names, absolute and normalised.
pub(super) fn absolute_path(ctx: &Ctx<'_>, written: &str) -> PathBuf {
    let p = PathBuf::from(written);
    normalize_lexically(&if p.is_absolute() { p } else { ctx.scope.cwd.join(p) })
}

/// A path a call names, as a repository path; `None` outside the repository.
pub(super) fn repo_path(ctx: &Ctx<'_>, root: &Path, written: &str) -> Option<String> {
    relative_to(root, &absolute_path(ctx, written))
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
    if applied_project(ctx).is_none() {
        return Decision::none();
    }
    let (context, effects) = capability_effects(ctx.ports.trigger(&hook_call(ctx, call), &ctx.state.told));
    Decision::of(Response::context(context)).with(effects)
}

const ATTENTION: &str = "Claude Code needs your attention";

/// Notification (09.101).
pub(super) fn notification(ctx: &Ctx<'_>, message: &str) -> Decision {
    let msg: String = message.chars().filter(|c| !c.is_control()).take(ctx.fixed.budgets.notification_chars).collect();
    let msg = if msg.trim().is_empty() { ATTENTION.to_owned() } else { msg };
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

/// The texts given, one after the other on their own lines; `None` when none is.
fn join_lines(parts: [Option<String>; 2]) -> Option<String> {
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join("\n"))
}
