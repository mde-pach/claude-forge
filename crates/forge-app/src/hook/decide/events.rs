//! SessionStart, UserPromptSubmit, PostToolUse, PostToolBatch, capability triggers and Notification (spec 09).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use forge_capabilities::{CapabilityMemory, HookCall, MemoryStore};
use forge_core::output::{Note, NoteKind};
use forge_core::relpath::relative_to;
use forge_core::shell::quote;
use forge_core::text::{first, paragraphs, shortened};
use forge_guard::File;

use super::{Ctx, Decision, Effect, EnvFile, RepoSummary, Terminal, TypesEffect, answered, capability_effects, failed};
use crate::hook::budgets;
use crate::hook::error::HookError;
use crate::hook::event::{Call, Prompt, StartSource, ToolUseId};
use crate::hook::response::Response;
use crate::hook::scope::{Applied, Level, Project};
use crate::hook::turn::Opened;
use forge_project::{LayerGiven, Snapshot};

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

/// The repository facts SessionStart gives: the branch, the changed files and the last commits (09.24).
fn git_facts(s: &RepoSummary) -> String {
    let n = s.changed.len();
    let mut lines = vec![format!(
        "Git branch {}, {n} changed file{}{}",
        s.branch,
        if n == 1 { "" } else { "s" },
        if n > 0 { ":" } else { "." }
    )];
    lines.extend(
        shortened(&s.changed, budgets::START_PATHS, |n| format!("({n} more)")).iter().map(|l| format!("  {l}")),
    );
    if !s.commits.is_empty() {
        lines.push("Last commits:".to_owned());
        lines.extend(s.commits.iter().map(|c| format!("  {c}")));
    }
    lines.truncate(budgets::START_LINES);
    lines.join("\n")
}

/// How the session's commands reach the exposed tools and the personal layers (09.26, 09.27): exported to the
/// env file when there is one, else told; the type services started.
fn session_env(ctx: &Ctx<'_>, plan: &Snapshot, effects: &mut Vec<Effect>) -> Option<String> {
    let mut exports: Vec<String> = ctx
        .ports
        .launch_dirs(&plan.exposed)
        .iter()
        .map(|d| format!("export PATH={}:$PATH", quote(&d.to_string_lossy())))
        .collect();
    // 09.114: the project's environment activated, after the launchers so its own tools come first
    let activations = ctx.ports.activations();
    let (activated, said) = activations.lines(ctx.fixed.settings.env_file == EnvFile::Given);
    exports.extend(activated);
    let said = (!said.is_empty()).then(|| said.join("\n"));
    // 09.27: a personal layer is a variable when the tool reads one, else the option the agent passes.
    let mut options = Vec::new();
    for layer in ctx.ports.personal_layers() {
        match &layer.given {
            LayerGiven::Variable(var) => {
                exports.push(format!("export {var}={}", quote(&ctx.scope.root().join(&layer.file).to_string_lossy())));
            }
            LayerGiven::Option(arg) => options.push(format!("run {} with {arg} {}", layer.tool, layer.file)),
        }
    }
    let options = paragraphs([said, Some(options.join("\n"))].into_iter().flatten());
    let told = match ctx.fixed.settings.env_file {
        _ if exports.is_empty() => options,
        EnvFile::Given => {
            effects.push(Effect::Export(exports));
            options
        }
        EnvFile::Absent => {
            paragraphs([options, Some(format!("Run commands with:\n{}", exports.join("\n")))].into_iter().flatten())
        }
    };
    if !plan.type_units.is_empty() {
        effects.push(Effect::Types(TypesEffect::Start));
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
        lines.push(format!("Forge: and {} more ({} status)", waiting.len() - 2, forge_core::PROGRAM));
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// What a session plan that fails to build is called in its note.
const NO_PLAN: &str = "The session plan could not be built";

/// What the person and the agent are told while the session plan fails to build (09.22).
fn off(e: &HookError) -> String {
    let issues: Vec<String> = e.to_string().lines().map(str::to_owned).collect();
    let issues = shortened(&issues, budgets::START_PATHS, |n| format!("({n} more)"));
    format!("Forge is off in this project: no policy or check applies until this is fixed:\n{}", issues.join("\n"))
}

/// SessionStart (09.23–09.31, 09.113).
pub(super) fn session_start(ctx: &Ctx<'_>, source: StartSource) -> Decision {
    let launcher = ctx.fixed.settings.launcher_note.clone();
    if applied_project(ctx).is_none() {
        return Decision::of(Response::Told { context: None, message: launcher });
    }
    let mut effects = vec![Effect::Sweep];
    let mut waiting = ctx.ports.waiting_notes();
    let facts = match ctx.ports.summary() {
        Ok(s) => Some(git_facts(&s)),
        Err(e) => {
            effects.push(failed(&e, "SessionStart could not read the repository"));
            None
        }
    };
    let compacted = match source {
        StartSource::Compact => ctx.state.told.after_compaction(),
        StartSource::Other => None,
    };
    let (off, path_lines) = match ctx.ports.session_plan() {
        Ok(plan) => (None, session_env(ctx, plan, &mut effects)),
        Err(e) => {
            // said as what is wrong now, not again as a note that waits
            let note = e.note(NO_PLAN);
            waiting.retain(|n| (n.kind, &n.text) != (note.kind, &note.text));
            effects.push(Effect::Note(note));
            (Some(off(&e)), None)
        }
    };
    let message = paragraphs([launcher, off.clone(), session_line(waiting)].into_iter().flatten());
    let context = paragraphs([off, facts, path_lines, compacted].into_iter().flatten());
    Decision::of(Response::Told { context, message }).with(effects)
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
    let prompt = first(text, budgets::PROMPT_CHARS);
    let store = &ctx.scope.store;
    if answered(store.turn(|t| t.continued(prompt)), &mut effects) == Some(false) {
        open_turn(ctx, prompt, &mut effects);
    }
    if let Err(e) = ctx.ports.session_plan() {
        effects.push(failed(&e, NO_PLAN));
        let off = off(&e);
        return Decision::of(Response::Told { context: Some(off.clone()), message: Some(off) }).with(effects);
    }
    let (context, more) = capability_effects(ctx.ports.trigger(&hook_call(ctx, None)));
    Decision::of(Response::context(context)).with(effects).with(more)
}

/// A turn opens with `prompt` (09.33, 09.36, 09.37).
fn open_turn(ctx: &Ctx<'_>, prompt: &str, effects: &mut Vec<Effect>) {
    let store = &ctx.scope.store;
    // held until the turn is recorded: from then on the copies are the current turn's
    let (base, _held) = match ctx.ports.snapshot() {
        Ok(taken) => taken,
        Err(e) => {
            effects.push(failed(&e, "The turn's snapshot could not be taken"));
            answered(store.turn(|t| t.unopened(prompt)), effects);
            return;
        }
    };
    match answered(store.turn(|t| t.opened(prompt, base)), effects) {
        Some(Opened::New) => {
            effects.push(Effect::SweepBases);
            effects.push(Effect::ClearMirror);
            answered(store.change(CapabilityMemory::turn_opened), effects);
        }
        Some(Opened::Joined) => effects.push(Effect::SweepBases),
        None => {}
    }
}

/// The repository path of the file a call edits; `None` outside the repository. Through a symbolic link it is the path
/// the link leads to, when that is in the repository (08.70).
pub(super) fn repo_path(root: &Path, file: &File) -> Option<String> {
    file.places.iter().rev().find_map(|place| relative_to(root, place))
}

/// The path of a file a call edits outside the repository: the one a symbolic link leads to, where it is judged (08.70).
pub(super) fn outside_path(file: &File) -> Option<&Path> {
    file.places.last().map(PathBuf::as_path)
}

/// PostToolBatch (09.64, 09.65).
pub(super) fn batch_end(ctx: &Ctx<'_>, ids: &[ToolUseId]) -> Decision {
    if ids.is_empty() || !ctx.scope.applied() {
        return Decision::none();
    }
    let mut effects = Vec::new();
    let held = answered(ctx.scope.store.take_held(ids), &mut effects).unwrap_or_default();
    let mut last: BTreeMap<&str, &Vec<String>> = BTreeMap::new();
    for (file, lines) in held.iter().flat_map(|h| &h.files) {
        last.insert(file, lines);
    }
    let text: Vec<String> = last.values().flat_map(|l| l.iter().cloned()).collect();
    let response = if text.is_empty() {
        Response::NoOpinion
    } else {
        Response::Context(budgets::EDIT_LINES.apply(&text.join("\n")))
    };
    Decision::of(response).with(effects)
}

/// A capability trigger's own entry (09.99).
pub(super) fn trigger(ctx: &Ctx<'_>, call: Option<&Call>) -> Decision {
    if applied_project(ctx).is_none() {
        return Decision::none();
    }
    let (context, effects) = capability_effects(ctx.ports.trigger(&hook_call(ctx, call)));
    Decision::of(Response::context(context)).with(effects)
}

const ATTENTION: &str = "Claude Code needs your attention";

/// Notification (09.101).
pub(super) fn notification(ctx: &Ctx<'_>, message: &str) -> Decision {
    let msg: String = message.chars().filter(|c| !c.is_control()).take(budgets::NOTIFICATION_CHARS).collect();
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
