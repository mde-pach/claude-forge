//! SessionStart, UserPromptSubmit, PostToolUse, the typecheck, Stop, Notification, SessionEnd.

use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime};

use forge_core::{Note, NoteKind, Report};
use forge_engine::{DiagFile, Lang};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::checker::{StopOutcome, StopStatus};
use crate::input::HookInput;
use crate::proc::{GIT_CAP, git};
use crate::snapshot::{self, BashSnapshots};
use crate::{Output, Project, Runtime, engine, state, testedit};

// ---- SessionStart

/// This person's files of their own rules' settings at the root (`.forge/local/tools/<file>`):
/// the variables to set for the tools that read one (`TY_CONFIG_FILE`), and, for the others,
/// the option to pass (`ruff with --config .forge/local/tools/ruff.toml`).
fn local_tools(root: &std::path::Path) -> (Vec<(String, std::path::PathBuf)>, Vec<String>) {
    let dir = root.join(".forge/local/tools");
    let (mut exported, mut told) = (Vec::new(), Vec::new());
    if !dir.is_dir() {
        return (exported, told);
    }
    let adapters = forge_packs::adapter::Adapters::of(root);
    for e in adapters.entries() {
        let Some(a) = adapters.get(&e.tool) else {
            continue;
        };
        let Some(fc) = &a.forge_config else { continue };
        let (Some(arg), file) = (&fc.local_arg, dir.join(fc.file())) else {
            continue;
        };
        if !file.is_file() {
            continue;
        }
        match &fc.local_env {
            Some(var) => exported.push((var.clone(), file)),
            None => told.push(format!(
                "{} with {arg} .forge/local/tools/{}",
                a.tool,
                fc.file()
            )),
        }
    }
    (exported, told)
}

pub fn session_start(rt: &Runtime, input: &HookInput) -> Output {
    // the person must act on a pinned version that is not there (synchronous hook: shown to them)
    let system: Vec<String> = rt
        .launcher_notes
        .iter()
        .filter(|n| matches!(n, forge_launcher::Note::VersionUnavailable { .. }))
        .map(ToString::to_string)
        .collect();
    let Some(p) = rt.project(input) else {
        return with_system(Output::silent(), &system);
    };
    let mut context = session_context(&p.root);
    // after a compaction, the current turn's capabilities again (§20.5)
    if input.source.as_deref() == Some("compact")
        && let Some(caps) = crate::capabilities::after_compaction(rt, &p)
    {
        if !context.is_empty() {
            context.push_str("\n\n");
        }
        context.push_str(&caps);
    }
    let cache = p.rules(&rt.home);
    let mut notes = Vec::new();
    // Forge's tools on the agent's PATH where their adapters' `session_path` holds (the cache
    // decided it from the root's facts)
    if let (Some(c), Some(file)) = (&cache, &rt.env.env_file) {
        if !c.path_tools.is_empty() {
            if let Err(e) = forge_tools::append_path_export(file, &rt.home.path_dir()) {
                notes.push(Note::new(
                    NoteKind::Setup,
                    format!(
                        "Could not put Forge's {} on the session's PATH ({}: {e}).",
                        c.path_tools.join(", "),
                        file.display()
                    ),
                ));
            }
        }
    }
    // this person's own rules' settings (§11.1): the agent's plain run of the tool reads them as
    // Forge's does, by the variable the tool reads, else by the option it is told to pass
    let (exported, told) = local_tools(&p.root);
    if let Some(file) = &rt.env.env_file {
        for (name, value) in &exported {
            if let Err(e) = forge_tools::append_export(file, name, value) {
                notes.push(Note::new(
                    NoteKind::Setup,
                    format!(
                        "Could not set {name} in the session ({}: {e}).",
                        file.display()
                    ),
                ));
            }
        }
    }
    let told: Vec<String> = told
        .into_iter()
        .chain(
            exported
                .iter()
                .filter(|_| rt.env.env_file.is_none())
                .map(|(name, value)| format!("{name}={}", value.display())),
        )
        .collect();
    if !told.is_empty() {
        if !context.is_empty() {
            context.push_str("\n\n");
        }
        context.push_str(&format!(
            "The person enforces rules of their own on this repository: run the tools as Forge does, {}.",
            told.join(", ")
        ));
    }
    if let Some(c) = &cache {
        let starting = forge_engine::socket_addr(&rt.home.engine_socket(&p.id))
            .with_extension("sock.lock")
            .exists();
        if let Some(client) = engine::running(&rt.home, &p.id, Duration::from_millis(200)) {
            let _ = client.register(&p.session);
        } else if !c.typed.is_empty() && rt.env.engine && !starting {
            let r = forge_engine::spawn_detached(
                Command::new(&rt.exe)
                    .args(["engine", "start", "--root"])
                    .arg(&p.root)
                    .args(["--session", &p.session])
                    .current_dir(&p.root),
            );
            if let Err(e) = r {
                notes.push(Note::new(
                    NoteKind::ForgeFailure,
                    format!("The types engine could not be started: {e}."),
                ));
            }
        }
    }
    sweep(&p);
    p.note(&notes);
    let mut out = serde_json::Map::new();
    if !context.is_empty() {
        out.insert(
            "hookSpecificOutput".into(),
            json!({"hookEventName": "SessionStart", "additionalContext": context}),
        );
    }
    if !system.is_empty() {
        out.insert("systemMessage".into(), json!(system.join("\n")));
    }
    if out.is_empty() {
        Output::silent()
    } else {
        Output::json(serde_json::Value::Object(out))
    }
}

fn with_system(o: Output, system: &[String]) -> Output {
    if system.is_empty() {
        o
    } else {
        Output::json(json!({"systemMessage": system.join("\n")}))
    }
}

/// At most 20 lines: the branch, the changed files (10), the last commits (5).
fn session_context(root: &Path) -> String {
    let mut lines = Vec::new();
    let st = snapshot::status_paths_only(root);
    if let Some((branch, head, paths)) = st {
        let branch = branch.unwrap_or_else(|| match &head {
            Some(h) => format!("(detached at {})", &h[..h.len().min(7)]),
            None => "(no commits yet)".into(),
        });
        let n = paths.len();
        lines.push(format!(
            "Git branch {branch}, {n} changed file{}{}",
            if n == 1 { "" } else { "s" },
            if n > 0 { ":" } else { "." }
        ));
        for f in paths.iter().take(10) {
            lines.push(format!("  {f}"));
        }
        if n > 10 {
            lines.push(format!("  ({} more)", n - 10));
        }
    }
    if let Some(log) = git(root, &["log", "-5", "--format=%h %s"], GIT_CAP) {
        let log = String::from_utf8_lossy(&log);
        let commits: Vec<&str> = log.lines().filter(|l| !l.is_empty()).collect();
        if !commits.is_empty() {
            lines.push("Last commits:".into());
            for c in commits {
                lines.push(format!("  {}", c.chars().take(72).collect::<String>()));
            }
        }
    }
    lines.truncate(20);
    lines.join("\n")
}

/// Old snapshots: this session's Bash snapshots older than a day, other sessions untouched for
/// three days.
fn sweep(p: &Project) {
    BashSnapshots::new(&p.root, &p.session_dir, &p.state).cleanup(Some(Duration::from_secs(86400)));
    let Ok(rd) = std::fs::read_dir(p.session_dir.parent().unwrap_or(&p.state)) else {
        return;
    };
    let now = SystemTime::now();
    for e in rd.flatten() {
        if e.path() == p.session_dir {
            continue;
        }
        let old = e.metadata().and_then(|m| m.modified()).is_ok_and(|t| {
            now.duration_since(t).unwrap_or_default() > Duration::from_secs(3 * 86400)
        });
        if old {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

// ---- UserPromptSubmit

/// Claude Code's own messages, delivered to the agent as prompts: a subagent's report
/// (`<agent-message`) and a background task's end (`<task-notification>`). Neither is the
/// person's request, nor a new turn.
const DELIVERED_TAGS: [&str; 2] = ["<agent-message", "<task-notification>"];

/// The saved prompt's length cap, in characters.
const PROMPT_MAX: usize = 8000;

pub fn prompt(rt: &Runtime, input: &HookInput) -> Output {
    if input.prompt.as_deref().is_some_and(|t| {
        let t = t.trim_start();
        DELIVERED_TAGS.iter().any(|tag| t.starts_with(tag))
    }) {
        return Output::silent();
    }
    let Some(p) = rt.project(input) else {
        return Output::silent();
    };
    if !state::ensure_dir(&p.session_dir) {
        return Output::silent();
    }
    let st = snapshot::status(&p.root);
    // A message that reaches Claude before it stopped (one the person queued while it worked, or
    // one sent after an interrupt, which runs no Stop) continues the turn: its work since the
    // turn began is still unchecked, so the snapshot and the Stop count stay, and the message is
    // added to the request.
    let open = p.snapshot().is_some_and(|t| !t.join(TURN_ENDED).is_file());
    if open {
        if let Some(prompt) = &input.prompt {
            let file = p.session_dir.join("prompt");
            let mut all = std::fs::read_to_string(&file).unwrap_or_default();
            all.push_str("\n\n");
            all.push_str(prompt);
            let cut: String = all.chars().take(PROMPT_MAX).collect();
            state::write_atomic(&file, cut.as_bytes());
        }
    } else {
        match &st {
            Some(st) => {
                snapshot::write_turn(&p.root, &p.turn_dir(), st);
            }
            None => {
                let _ = std::fs::remove_dir_all(p.turn_dir());
            }
        }
        let _ = std::fs::remove_file(p.session_dir.join("blocks"));
        crate::outside::new_turn(&p);
        if let Some(prompt) = &input.prompt {
            let cut: String = prompt.chars().take(PROMPT_MAX).collect();
            state::write_atomic(&p.session_dir.join("prompt"), cut.as_bytes());
        }
    }
    // the engine resyncs what changed outside Claude's edits since the last prompt
    if let (Some(st), Some(client)) = (
        &st,
        engine::running(&rt.home, &p.id, Duration::from_millis(200)),
    ) {
        let head_file = p.state.join("engine-head");
        let new = st.head.clone().unwrap_or_default();
        let mut paths: Vec<String> = st.dirty.keys().cloned().collect();
        if let Some(old) = state::read_trim(&head_file).filter(|o| *o != new && !new.is_empty()) {
            if let Some(out) = git(&p.root, &["diff", "--name-only", "-z", &old, &new], GIT_CAP) {
                paths.extend(
                    out.split(|b| *b == 0)
                        .filter(|s| !s.is_empty())
                        .map(|s| String::from_utf8_lossy(s).into_owned()),
                );
            }
        }
        if !paths.is_empty() {
            let _ = client.changed(&paths);
        }
        state::write_atomic(&head_file, new.as_bytes());
    }
    match crate::capabilities::on_prompt(rt, input, &p, !open) {
        Some(context) => Output::json(json!({
            "hookSpecificOutput": {"hookEventName": "UserPromptSubmit", "additionalContext": context}
        })),
        None => Output::silent(),
    }
}

// ---- PostToolUse

/// The files the tool call changed (repository-relative), for the edit-time checks.
fn changed_files(rt: &Runtime, input: &HookInput, p: &Project) -> Vec<String> {
    let cwd = rt.cwd(input);
    if let Some(rel) = mcp_edit(input) {
        // its pending tests were approved: it ran
        if let Some(rel) = rel.and_then(|f| p.rel(&p.root.join(f).to_string_lossy(), &cwd)) {
            testedit::post(p, input, &rel);
        }
    }
    let tool = if mcp_edit(input).is_some() {
        "Bash"
    } else {
        input.tool()
    };
    match tool {
        "Bash" => {
            let Some(key) = input.tool_key() else {
                return Vec::new();
            };
            let snaps = BashSnapshots::new(&p.root, &p.session_dir, &p.state);
            let Some(before) = state::read_trim(&snaps.tree_file(&key)) else {
                return Vec::new();
            };
            let files = if before == "skipped" {
                Vec::new()
            } else {
                match snaps.tree(&key, false, rt.env.snapshot_cap) {
                    Some(after) => snaps
                        .changed(&before, &after, &p.excluded(&rt.home))
                        .into_iter()
                        .filter(|f| p.root.join(f).is_file())
                        .collect(),
                    None => Vec::new(),
                }
            };
            let mut list = files.join("\n");
            list.push('\n');
            state::write_atomic(&snaps.files_file(&key), list.as_bytes());
            snaps.drop_key(&key);
            files
        }
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
            let path = input
                .input_str("file_path")
                .or_else(|| input.input_str("notebook_path"));
            let Some(rel) = path.and_then(|f| p.rel(f, &cwd)) else {
                return Vec::new();
            };
            testedit::post(p, input, &rel);
            // Forge's own directories; the checker's change leaves out installed dependencies
            if !p.root.join(&rel).is_file() || snapshot::excluded(&rel, &Default::default()) {
                return Vec::new();
            }
            vec![rel]
        }
        _ => Vec::new(),
    }
}

/// The absolute paths a call wrote: an Edit's, Write's or NotebookEdit's file, a Bash command's
/// redirection targets.
fn written_paths(rt: &Runtime, input: &HookInput) -> Vec<PathBuf> {
    let cwd = rt.cwd(input);
    match input.tool() {
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => input
            .input_str("file_path")
            .or_else(|| input.input_str("notebook_path"))
            .map(|f| {
                let p = Path::new(f);
                if p.is_absolute() {
                    p.to_path_buf()
                } else {
                    cwd.join(p)
                }
            })
            .into_iter()
            .collect(),
        "Bash" => input
            .command()
            .map(|c| crate::outside::bash_targets(rt, c, &cwd))
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// An MCP server's tool that edits (§17.8): checked like a Bash command, from the snapshot taken
/// before it; with the one file it names, if any.
fn mcp_edit(input: &HookInput) -> Option<Option<&str>> {
    use forge_packs::mcp::{Kind, tool_of};
    let (server, tool) = tool_of(input.tool())?;
    match server.mcp.kind(tool) {
        Kind::Edit => Some(server.mcp.path_arg().and_then(|k| input.input_str(k))),
        Kind::MultiEdit => Some(None),
        _ => None,
    }
}

/// Most files one edit-time run checks; the Stop check covers the rest.
const EDIT_FILES_MAX: usize = 20;

/// A moment of `lifecycle/moments.yaml` other than the prompt (§20.5): what it keeps is kept, and
/// the capabilities selected for what it holds are this hook's context.
pub fn moment(rt: &Runtime, input: &HookInput) -> Output {
    let Some(p) = rt.project(input) else {
        return Output::silent();
    };
    if crate::agents::who(input) == crate::agents::Who::Reviewer {
        return Output::silent();
    }
    match crate::capabilities::on_moment(rt, input, &p) {
        Some(text) => Output::json(json!({
            "hookSpecificOutput": {
                "hookEventName": input.hook_event_name.as_deref().unwrap_or(""),
                "additionalContext": text
            }
        })),
        None => Output::silent(),
    }
}

pub fn post_tool_use(rt: &Runtime, input: &HookInput) -> Output {
    let Some(p) = rt.project(input) else {
        return Output::silent();
    };
    // Forge's reviewer changes nothing to check
    if crate::agents::who(input) == crate::agents::Who::Reviewer {
        return Output::silent();
    }
    let event = match input.hook_event_name.as_deref() {
        Some("PostToolUseFailure") => "PostToolUseFailure",
        _ => "PostToolUse",
    };
    // when the command started: its snapshot was written just before it ran
    let since = (input.tool() == "Bash")
        .then(|| input.tool_key())
        .flatten()
        .and_then(|k| {
            let snaps = BashSnapshots::new(&p.root, &p.session_dir, &p.state);
            std::fs::metadata(snaps.tree_file(&k))
                .and_then(|m| m.modified())
                .ok()
        });
    let mut files = changed_files(rt, input, &p);
    // packs that became active (packaging files created during the session): their context,
    // once, after the findings
    let fresh = new_pack_context(rt, &p);
    let answer = |findings: String| -> Output {
        let mut text = findings;
        if let Some((ctx, paths)) = &fresh {
            if !text.is_empty() {
                text.push_str("\n\n");
            }
            text.push_str(ctx);
            mark_context_shown(rt, &p, paths);
        }
        if text.is_empty() {
            return Output::silent();
        }
        Output::json(json!({
            "hookSpecificOutput": {"hookEventName": event, "additionalContext": text}
        }))
    };
    // files the agent wrote outside the repository: the project's rules apply to them too
    // (a command's: those it names, then those it changed in the session's scratch directories)
    let mut outside: Vec<PathBuf> = written_paths(rt, input)
        .into_iter()
        .filter(|a| crate::outside::applies(rt, &p, a))
        .collect();
    if let Some(since) = since {
        let named: Vec<PathBuf> = outside
            .iter()
            .map(|f| std::fs::canonicalize(f).unwrap_or_else(|_| f.clone()))
            .collect();
        let changed = crate::outside::changed_since(rt, &p, since);
        if changed.cut {
            p.note(&[crate::outside::cut_note()]);
        }
        for f in changed.files {
            if !named.contains(&f) {
                outside.push(f);
            }
        }
    }
    if files.is_empty() && outside.is_empty() {
        return answer(String::new());
    }
    let mut report = Report::default();
    if !files.is_empty() {
        files.truncate(EDIT_FILES_MAX);
        let snap = p.snapshot();
        report = std::panic::catch_unwind(AssertUnwindSafe(|| {
            rt.checker.post_edit(&p.root, &files, snap.as_deref())
        }))
        .unwrap_or_else(|_| failure("the checks after an edit stopped unexpectedly"));
    }
    if !outside.is_empty() {
        outside.truncate(EDIT_FILES_MAX);
        let mut more = std::panic::catch_unwind(AssertUnwindSafe(|| {
            crate::outside::post_edit(rt, &p, &outside)
        }))
        .unwrap_or_else(|_| failure("the checks after an edit stopped unexpectedly"));
        report.findings.append(&mut more.findings);
        report.notes.append(&mut more.notes);
    }
    p.note(&report.notes);
    // given when the batch of calls ends, as the files are then (batch.rs)
    let checked: Vec<String> = files
        .iter()
        .cloned()
        .chain(outside.iter().map(|a| a.display().to_string()))
        .collect();
    if let Some(id) = input.tool_use_id.as_deref()
        && crate::batch::hold(&p, id, checked, report.findings.clone())
    {
        return answer(String::new());
    }
    answer(report.agent_text(20))
}

/// The end of a batch of tool calls: the findings held for its calls (batch.rs).
pub fn post_tool_batch(rt: &Runtime, input: &HookInput) -> Output {
    let Some(p) = rt.project(input) else {
        return Output::silent();
    };
    let ids: Vec<String> = input
        .tool_calls
        .iter()
        .filter_map(|c| c.get("tool_use_id").and_then(serde_json::Value::as_str))
        .map(str::to_string)
        .collect();
    let text = crate::batch::release(&p, &ids).agent_text(20);
    if text.is_empty() {
        return Output::silent();
    }
    Output::json(json!({
        "hookSpecificOutput": {"hookEventName": "PostToolBatch", "additionalContext": text}
    }))
}

// ---- Context of packs that became active

/// What the session's context bookkeeping holds (`<session>/context.json`): the key of the
/// repository state last looked at, and the rules files already shown.
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct ContextSeen {
    key: String,
    shown: Vec<String>,
}

fn context_seen(p: &Project) -> ContextSeen {
    std::fs::read(p.session_dir.join("context.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// The context the agent has not seen, and what it was given that no longer holds. First, for
/// the rules files the lock records (what the agent was given at apply): a pack no longer active
/// ("This project no longer uses <pack>."), an item whose `when` no longer holds ("This no
/// longer applies: <item>"). Then the rules files of the packs active now that the lock does not
/// record (the rules files were rendered before those packs became active), as "This project now
/// uses <pack>:" and the pack's items. Each is given once per session; the repository's files are
/// never rewritten. None when nothing is new, or the state is unchanged since the last look (the
/// packaging files, the lock).
fn new_pack_context(rt: &Runtime, p: &Project) -> Option<(String, Vec<String>)> {
    let cache = p.rules(&rt.home)?;
    let key = format!(
        "{}|{}|{}",
        cache.rule_set,
        cache.lock_meta,
        cache.facts_key.as_deref().unwrap_or("")
    );
    let mut seen = context_seen(p);
    if seen.key == key {
        return None;
    }
    let name = |pack: &str| pack.rsplit('/').next().unwrap_or(pack).to_string();
    // (what is shown, its key in `seen.shown`)
    let mut retracted: Vec<(String, String)> = Vec::new();
    let mut fresh: Vec<(String, String)> = Vec::new();
    for c in rt.checker.rules_context(&p.root) {
        if !cache.rules_files.contains(&c.path) {
            if !c.text.trim().is_empty() {
                let text = format!(
                    "This project now uses {}:\n{}",
                    name(&c.pack),
                    c.text.trim_end()
                );
                fresh.push((text, c.path));
            }
            continue;
        }
        if c.inactive {
            retracted.push((
                format!("This project no longer uses {}.", name(&c.pack)),
                format!("{}#inactive", c.path),
            ));
        }
        for item in &c.gone {
            let hash: String = Sha256::digest(item.as_bytes())[..8]
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            retracted.push((
                format!("This no longer applies: {item}"),
                format!("{}#{hash}", c.path),
            ));
        }
    }
    let new: Vec<(String, String)> = retracted
        .into_iter()
        .chain(fresh)
        .filter(|(_, k)| !seen.shown.contains(k))
        .collect();
    if new.is_empty() {
        seen.key = key;
        if state::ensure_dir(&p.session_dir)
            && let Ok(b) = serde_json::to_vec(&seen)
        {
            state::write_atomic(&p.session_dir.join("context.json"), &b);
        }
        return None;
    }
    let text = new
        .iter()
        .map(|(t, _)| t.as_str())
        .collect::<Vec<_>>()
        .join("\n\n");
    Some((text, new.into_iter().map(|(_, k)| k).collect()))
}

/// Records `paths` as shown in this session.
fn mark_context_shown(rt: &Runtime, p: &Project, paths: &[String]) {
    let mut seen = context_seen(p);
    seen.shown.extend(paths.iter().cloned());
    if let Some(cache) = p.rules(&rt.home) {
        seen.key = format!(
            "{}|{}|{}",
            cache.rule_set,
            cache.lock_meta,
            cache.facts_key.as_deref().unwrap_or("")
        );
    }
    if state::ensure_dir(&p.session_dir)
        && let Ok(b) = serde_json::to_vec(&seen)
    {
        state::write_atomic(&p.session_dir.join("context.json"), &b);
    }
}

fn failure(what: &str) -> Report {
    Report {
        findings: Vec::new(),
        notes: vec![Note::new(NoteKind::ForgeFailure, format!("Forge: {what}."))],
    }
}

// ---- PostToolUse typecheck (asyncRewake)

/// The types engine whose edit-time check an edited file's language runs (the packs' language
/// table, indexed at build time: `types.edits`).
fn lang_of(path: &str) -> Option<Lang> {
    forge_packs::language::engine_of_path(path).map(Lang::new)
}

/// Whether Claude Code runs this asyncRewake hook in the foreground: `claude -p` with a prompt
/// (entrypoint `sdk-cli`) and no streaming input on an ancestor's command line. Every edit would
/// then wait for the typecheck; the Stop check runs it once instead. Kept per session.
fn rewake_blocks(rt: &Runtime, p: &Project) -> bool {
    match rt.env.edit_typecheck.as_deref() {
        Some("always") => return false,
        Some("never") => return true,
        _ => {}
    }
    if rt.env.entrypoint.as_deref() != Some("sdk-cli") {
        return false;
    }
    let cache = p.session_dir.join("rewake");
    match state::read_trim(&cache).as_deref() {
        Some("blocks") => return true,
        Some("runs") => return false,
        _ => {}
    }
    let ps = |pid: u32, field: &str| -> Option<String> {
        let out = Command::new("ps")
            .args(["-o", &format!("{field}="), "-p", &pid.to_string()])
            .output()
            .ok()?;
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    };
    let mut pid = std::os::unix::process::parent_id();
    let mut streams = false;
    for _ in 0..12 {
        if pid <= 1 {
            break;
        }
        let args = ps(pid, "args").unwrap_or_default();
        let a = format!(" {args} ");
        if a.contains(" --input-format stream-json ")
            || a.contains(" --input-format=stream-json ")
            || a.contains(" --sdk-url")
        {
            streams = true;
            break;
        }
        pid = ps(pid, "ppid").and_then(|s| s.parse().ok()).unwrap_or(0);
    }
    state::write_atomic(&cache, if streams { b"runs\n" } else { b"blocks\n" });
    !streams
}

pub fn typecheck(rt: &Runtime, input: &HookInput) -> Output {
    let Some(p) = rt.project(input) else {
        return Output::silent();
    };
    if crate::agents::who(input) == crate::agents::Who::Reviewer {
        return Output::silent();
    }
    if rewake_blocks(rt, &p) {
        return Output::silent();
    }
    let cwd = rt.cwd(input);
    let files: Vec<String> = if input.tool() == "Bash" || mcp_edit(input).is_some() {
        let Some(key) = input.tool_key() else {
            return Output::silent();
        };
        let snaps = BashSnapshots::new(&p.root, &p.session_dir, &p.state);
        let list = snaps.files_file(&key);
        // PostToolUse, run alongside, writes the files the command changed
        let until = Instant::now() + Duration::from_secs(60);
        while !list.is_file() && snaps.tree_file(&key).is_file() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        let text = std::fs::read_to_string(&list).unwrap_or_default();
        let _ = std::fs::remove_file(&list);
        text.lines()
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect()
    } else {
        match input.input_str("file_path").and_then(|f| p.rel(f, &cwd)) {
            Some(f) => vec![f],
            None => Vec::new(),
        }
    };
    let Some(cache) = p.rules(&rt.home) else {
        return Output::silent();
    };
    let deps = forge_check::scope::GlobList::new(&cache.excluded);
    let files: Vec<String> = files
        .into_iter()
        .filter(|f| !snapshot::excluded(f, &deps))
        .collect();
    let relocked = relock(&p, &cache, &files);
    let mut by_lang: Vec<(Lang, Vec<String>)> = Vec::new();
    for f in files {
        let Some(l) = lang_of(&f) else { continue };
        if !cache.typecheck.contains(&l) {
            continue;
        }
        match by_lang.iter_mut().find(|(x, _)| *x == l) {
            Some((_, v)) => v.push(f),
            None => by_lang.push((l, vec![f])),
        }
    }
    let client = if by_lang.is_empty() {
        None
    } else {
        engine::running(&rt.home, &p.id, Duration::from_secs(120))
    };
    let by_lang = if client.is_some() {
        by_lang
    } else {
        Vec::new()
    };
    let mut lines: Vec<String> = Vec::new();
    let mut notes = Vec::new();
    for (lang, files) in by_lang {
        // no base copy: every error of an edited file counts, old or new (§10.4)
        let diag_files: Vec<DiagFile> = files
            .iter()
            .map(|f| DiagFile {
                path: f.clone(),
                base: None,
            })
            .collect();
        let Some(client) = &client else { break };
        match client.diagnostics(&lang, &diag_files, false) {
            Ok(d) => lines.extend(d.iter().map(|d| d.concise())),
            Err(forge_engine::EngineError::Loading) => {}
            Err(e) => notes.push(Note::new(
                NoteKind::ForgeFailure,
                format!("The {lang} typecheck after an edit did not run: {e}."),
            )),
        }
    }
    // a declared dependency the environment lacks is not the edit's error (§10.4)
    if !lines.is_empty() {
        let formats = forge_packs::diagnostics::of(&forge_packs::adapter::Adapters::builtin());
        let (kept, missing) = forge_check::missing::split(&p.root, &lines.join("\n"), &formats);
        if !missing.is_empty() {
            notes.push(forge_check::missing::missing_note(&missing, ""));
            lines = kept.lines().map(str::to_owned).collect();
        }
    }
    p.note(&notes);
    let mut text = String::new();
    if !lines.is_empty() {
        let n = lines.len();
        lines.truncate(20);
        if n > 20 {
            lines.push(format!("({} more)", n - 20));
        }
        text.push_str(&format!(
            "The edited files have type errors:\n{}\n",
            lines.join("\n")
        ));
    }
    if let Some(r) = relocked {
        text.push_str(&format!("{r}\n"));
    }
    if text.is_empty() {
        return Output::silent();
    }
    Output {
        stdout: String::new(),
        stderr: text,
        code: 2,
    }
}

/// After an edit, the active rules' `after_edit` actions (§8.7): a derived file (a lock) kept in
/// sync instead of reported (§10.5). Each runs when the edit changed one of its files and its
/// `exists` files are there (creating a lock is setup: `forge apply`), its `check` fails and its
/// `run` succeeds; a manifest that does not resolve is left to the Stop check, which reports the
/// tool's error. Nor does one run when the edit gave its `unless_added` manifest a dependency
/// name its base copy lacks: at Stop the lock is updated only after the new-dependency checks
/// (`supply-chain/new-pypi-dep-exists`), so a name that does not exist or is too new is never
/// resolved.
fn relock(p: &Project, cache: &crate::rules::HookCache, files: &[String]) -> Option<String> {
    let mut said = Vec::new();
    for a in &cache.after_edit {
        let changed = files.iter().any(|f| {
            a.changed
                .iter()
                .any(|g| forge_packs::glob::glob_match(g, f))
        });
        if !changed
            || !a.exists.iter().all(|f| p.root.join(f).is_file())
            || a.unless_added
                .as_ref()
                .is_some_and(|m| adds_dependency(p, m))
        {
            continue;
        }
        let run = |argv: &[String]| {
            let Some((cmd, args)) = argv.split_first() else {
                return false;
            };
            Command::new(cmd)
                .args(args)
                .current_dir(&p.root)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        };
        if run(&a.check) || !run(&a.run) {
            continue;
        }
        said.push(a.says.clone());
    }
    (!said.is_empty()).then(|| said.join("\n"))
}

/// Whether the manifest `file` declares a dependency name its copy at the start of the turn does
/// not (every name, when the file is new).
fn adds_dependency(p: &Project, file: &str) -> bool {
    let names = |path: &Path| {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|t| forge_detect::deps::parse_manifest(file, &t))
            .map(|v| forge_detect::deps::declared(file, &v))
            .unwrap_or_default()
    };
    let now = names(&p.root.join(file));
    if now.is_empty() {
        return false;
    }
    let tmp = p.session_dir.join(format!("relock.{}", std::process::id()));
    let before = base_copy(p, file, &tmp)
        .map(|b| names(&b))
        .unwrap_or_default();
    let _ = std::fs::remove_dir_all(&tmp);
    now.keys().any(|k| !before.contains_key(k))
}

/// `file` as it was at the start of the turn, copied under `tmp`; None when it is new.
fn base_copy(p: &Project, file: &str, tmp: &Path) -> Option<PathBuf> {
    let dst = tmp.join(file);
    state::ensure_dir(dst.parent()?);
    let mut rev = "HEAD".to_string();
    if let Some(s) = p.snapshot() {
        let dirty = std::fs::read_to_string(s.join("dirty")).unwrap_or_default();
        if let Some(h) = dirty
            .lines()
            .find_map(|l| l.split_once('\t').filter(|(q, _)| *q == file).map(|x| x.1))
        {
            if h == "-" {
                return None;
            }
            return std::fs::copy(s.join("files").join(file), &dst)
                .ok()
                .map(|_| dst);
        }
        if let Some(h) = state::read_trim(&s.join("head")) {
            rev = h;
        }
    }
    let bytes = git(
        &p.root,
        &["cat-file", "blob", &format!("{rev}:{file}")],
        GIT_CAP,
    )?;
    std::fs::write(&dst, bytes).ok().map(|_| dst)
}

// ---- Stop

/// Blocks in one turn after which the stop is let through.
const MAX_BLOCKS: u32 = 3;

/// In the turn snapshot: Claude stopped, so the next prompt starts a new turn.
const TURN_ENDED: &str = "ended";

pub fn stop(rt: &Runtime, input: &HookInput) -> Output {
    // the project's files only: what the agent wrote outside it was checked as it wrote it, and
    // is not what the task delivers (§8.6)
    let out = stop_check(rt, input);
    // a stop that is let through ends the turn
    if out.stdout.is_empty()
        && out.code == 0
        && let Some(t) = rt.project(input).and_then(|p| p.snapshot())
    {
        state::write_atomic(&t.join(TURN_ENDED), b"");
    }
    out
}

fn stop_check(rt: &Runtime, input: &HookInput) -> Output {
    let Some(p) = rt.project(input) else {
        return Output::silent();
    };
    if !state::ensure_dir(&p.session_dir) {
        return Output::silent();
    }
    let counter = p.session_dir.join("blocks");
    if !input.stop_hook_active {
        // not a continuation of a blocked stop: a new count
        let _ = std::fs::remove_file(&counter);
    }
    let Some(st) = snapshot::status(&p.root) else {
        return Output::silent();
    };
    let snap = p.snapshot();
    let hash = st.tree_hash();
    let (pass, fail) = match &snap {
        Some(s) => {
            if snapshot::turn_ids(s).is_some_and(|(_, tree)| tree == hash) {
                // nothing changed since the prompt: whatever is dirty is not this turn's work
                return Output::silent();
            }
            (s.join("pass"), s.join("fail"))
        }
        None => (
            p.session_dir.join("last-pass"),
            p.session_dir.join("last-fail"),
        ),
    };
    let read = |f: &Path| state::read_trim(f);
    let reason_file = fail.with_extension("reason");
    if read(&pass).as_deref() == Some(hash.as_str()) {
        return Output::silent();
    }
    let same_failure = read(&fail).as_deref() == Some(hash.as_str());
    let count: u32 = read(&counter).and_then(|c| c.parse().ok()).unwrap_or(0);
    if count >= MAX_BLOCKS {
        let _ = std::fs::remove_file(&counter);
        p.note(&[Note::new(
            NoteKind::Environment,
            format!("The Stop check failed {MAX_BLOCKS} times in one turn, so Claude was let stop with the failures left; run `forge check` to see them."),
        )]);
        return Output::silent();
    }
    let block = |text: String| -> Output {
        state::write_atomic(&counter, (count + 1).to_string().as_bytes());
        // a pack that became active: its context, which the findings may follow from
        let reason = match new_pack_context(rt, &p) {
            Some((ctx, paths)) => {
                mark_context_shown(rt, &p, &paths);
                format!("{ctx}\n\n{}", cap(&text))
            }
            None => cap(&text),
        };
        crate::stop_continue(&reason)
    };
    if same_failure && reason_file.is_file() {
        // Claude was shown these findings and stopped again without changing anything: it chose
        // to leave them (the user may have asked for that code). Blocking again with the same
        // reason only costs turns; the person is told what was left.
        let _ = std::fs::remove_file(&counter);
        p.note(&[Note::new(
            NoteKind::Environment,
            "Claude stopped with the Stop check's findings left after being shown them once; run `forge check` to see them.",
        )]);
        return Output::silent();
    }
    let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| {
        rt.checker.stop(&p.root, snap.as_deref())
    }))
    .unwrap_or_else(|_| StopOutcome {
        report: failure("the Stop check stopped unexpectedly"),
        status: StopStatus::Pass,
    });
    p.note(&outcome.report.notes);
    // the tree as the checks left it (formatters may have run)
    let now = snapshot::status(&p.root).map_or(hash, |s| s.tree_hash());
    let text = cap(&outcome.report.agent_text(40));
    let has_findings = !outcome.report.findings.is_empty();
    match outcome.status {
        StopStatus::Fail if outcome.report.fails() => {
            state::write_atomic(&fail, now.as_bytes());
            state::write_atomic(&reason_file, text.as_bytes());
            block(text)
        }
        StopStatus::AdviceOnly if has_findings => {
            // advice is given once: the same tree then passes
            state::write_atomic(&pass, now.as_bytes());
            let _ = std::fs::remove_file(&fail);
            block(text)
        }
        _ => {
            // passed, or failed with nothing for the agent (Forge's own failures never block)
            state::write_atomic(&pass, now.as_bytes());
            for f in [&fail, &reason_file, &counter] {
                let _ = std::fs::remove_file(f);
            }
            Output::silent()
        }
    }
}

/// A Stop reason: at most 40 lines and 6000 characters.
fn cap(text: &str) -> String {
    let mut out = String::new();
    for (i, l) in text.lines().enumerate() {
        if i >= 40 || out.len() + l.len() + 1 > 6000 {
            break;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(l);
    }
    out
}

// ---- Notification

pub fn notify(rt: &Runtime, input: &HookInput) -> Output {
    let msg: String = input
        .message
        .as_deref()
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect();
    let msg = if msg.trim().is_empty() {
        "Claude Code needs your attention".to_string()
    } else {
        msg
    };
    let seq = match rt.env.term_program.as_deref() {
        Some("iTerm.app" | "WezTerm") => format!("\u{1b}]9;{msg}\u{7}"),
        _ => format!("\u{1b}]777;notify;Claude Code;{msg}\u{7}"),
    };
    Output::json(json!({ "terminalSequence": seq }))
}

// ---- SessionEnd

pub fn session_end(rt: &Runtime, input: &HookInput) -> Output {
    let Some(p) = rt.project(input) else {
        return Output::silent();
    };
    if let Some(c) = engine::running(&rt.home, &p.id, Duration::from_secs(2)) {
        let _ = c.unregister(&p.session);
    }
    let _ = std::fs::remove_dir_all(p.session_dir.join("bash"));
    Output::silent()
}
