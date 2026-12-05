//! Helpers the chapter 09–12 modules share. They are local to these modules (the fixture layer in `src/` is not
//! theirs to change); each is small and reads only what a person could read on disk or from the binary.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use forge_tests::{HookResponse, Pack, Project, Session, ToolCall, Value, json};

// ----- texts the spec fixes -----

/// 09.42.
pub(crate) const INTERNALS: &str = "Internal files of this project's quality tooling: its checks run by themselves after each edit and when you stop; nothing here is needed for your task.";
/// 09.46, 11.30.
pub(crate) const BY_HAND: &str =
    "This project's checks run by themselves after each edit and when you stop; they are not run by hand.";
/// 09.83.
pub(crate) const REVIEW_NEEDED: &str = "An independent review is needed before this call: call the Agent tool with subagent_type \"quality-reviewer\" (any prompt: the tooling sets it), then retry the same call unchanged.";
/// 09.82.
pub(crate) const REVIEWED: &str = "Reviewed by an independent session, nobody being there to answer: ";
/// 09.93.
pub(crate) const ANSWER_RECORDED: &str = "Your answer is recorded. End now with only the word: done.";
/// 09.95.
pub(crate) const REVIEW_RECORDED: &str = "The review is recorded: retry the same call unchanged.";
/// 09.90.
pub(crate) const NEVER_CHANGE: &str = "You never change the project's files.";
/// 09.91.
pub(crate) const TIME_UP: &str = "Time is up: end now with your answer as it stands.";
/// 09.72.
pub(crate) const STOPPED_AFTER_SHOWN: &str = "Claude stopped with the Stop check's findings left after being shown them once; run forge check to see them.";
/// 10.5.
pub(crate) const STOPPED: &str = "forge: stopped. Re-run with --force to overwrite, or move the files away.";
/// 10.7.
pub(crate) const RERUN_YES: &str = "Re-run with --yes to confirm non-interactively.";

// ----- test packs -----

/// A rule finding every line holding `TODO`: `<path>:<line> No TODO left in code.`
pub(crate) const TODO_RULE: &str = r#"
description: No TODO left in code.
enforce:
  - grep: {pattern: "TODO"}
tests:
  match: ["x = 1  # TODO\n"]
  no_match: ["x = 1\n"]
"#;
/// The agent text of a `TODO` finding, after its location.
pub(crate) const TODO_MSG: &str = "No TODO left in code.";

/// An advice rule finding every line holding `NOTE`.
pub(crate) const NOTE_RULE: &str = r#"
description: Notes are better kept in the tracker.
severity: advice
enforce:
  - grep: {pattern: "NOTE"}
tests:
  match: ["x = 1  # NOTE\n"]
"#;
pub(crate) const NOTE_MSG: &str = "Notes are better kept in the tracker.";

/// A guard asking before `deploy`, with a review question.
pub(crate) const DEPLOY_ASK: &str = r#"
description: Deploying needs a yes.
review: Does the request ask for a deploy?
guards:
  - decision: ask
    command: {name: [deploy]}
    reason: Deploying to production needs a yes.
tests:
  match: ["deploy prod"]
  no_match: ["ls"]
"#;
pub(crate) const DEPLOY_REASON: &str = "Deploying to production needs a yes.";

/// A guard denying `shipit`.
pub(crate) const SHIPIT_DENY: &str = r#"
description: Shipping is done by the release pipeline.
guards:
  - decision: deny
    command: {name: [shipit]}
    reason: Shipping is done by the release pipeline, not by hand.
tests:
  match: ["shipit now"]
  no_match: ["ls"]
"#;
pub(crate) const SHIPIT_REASON: &str = "Shipping is done by the release pipeline, not by hand.";

/// The `acme` pack: the TODO rule.
pub(crate) fn todo_pack() -> Pack {
    Pack::new("acme").rule("no-todo", TODO_RULE)
}

/// The `acme` pack: the TODO rule, the deploy ask and the shipit deny.
pub(crate) fn acme() -> Pack {
    Pack::new("acme")
        .rule("no-todo", TODO_RULE)
        .policy("deploy", DEPLOY_ASK)
        .policy("shipit", SHIPIT_DENY)
}

// ----- projects -----

/// A committed project holding `packs`, applied (`forge apply --yes`), with everything apply wrote committed, so the
/// working tree is clean.
pub(crate) fn ready(packs: &[Pack]) -> Project {
    let p = Project::new();
    p.file("README.txt", "A test project.\n");
    for pack in packs {
        p.pack(pack);
    }
    p.commit("init");
    apply(&p);
    p.commit("apply");
    p
}

/// `forge apply --yes`, which must succeed.
#[track_caller]
pub(crate) fn apply(p: &Project) {
    p.forge(["apply", "--yes"]).success();
}

/// `forge apply --user --yes`, which must succeed.
#[track_caller]
pub(crate) fn apply_user(p: &Project) {
    p.forge(["apply", "--user", "--yes"]).success();
}

// ----- files -----

/// A JSON file below the project root.
#[track_caller]
pub(crate) fn json_at(p: &Project, rel: &str) -> Value {
    read_json(&p.path(rel))
}

/// A JSON file anywhere.
#[track_caller]
pub(crate) fn read_json(path: &Path) -> Value {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{} is not JSON: {e}\n{text}", path.display()))
}

/// The user level's `settings.json`.
#[track_caller]
pub(crate) fn user_settings(p: &Project) -> Value {
    read_json(&p.user_claude_dir().join("settings.json"))
}

/// The strings of the array at the dotted `path` of `value` (empty when absent).
pub(crate) fn strings_at(value: &Value, path: &str) -> Vec<String> {
    let mut v = value;
    for key in path.split('.') {
        match v.get(key) {
            Some(next) => v = next,
            None => return Vec::new(),
        }
    }
    v.as_array()
        .map(|items| items.iter().filter_map(|i| i.as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}

/// The matcher groups of `hooks.<event>` in a settings value.
pub(crate) fn hook_groups(settings: &Value, event: &str) -> Vec<Value> {
    settings["hooks"][event].as_array().cloned().unwrap_or_default()
}

/// One hook command as Forge writes it: its event, matcher, hook event, user flag, timeout and options.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Entry {
    pub(crate) event: String,
    pub(crate) matcher: Option<String>,
    pub(crate) hook_event: String,
    pub(crate) user: bool,
    pub(crate) timeout: Option<u64>,
    pub(crate) on_failure: Option<String>,
    pub(crate) async_rewake: bool,
    pub(crate) command: String,
}

/// Every hook command of `settings` that runs Forge (`claude-forge hook …`).
pub(crate) fn forge_entries(settings: &Value) -> Vec<Entry> {
    let mut out = Vec::new();
    let Some(events) = settings["hooks"].as_object() else {
        return out;
    };
    for (event, groups) in events {
        for group in groups.as_array().into_iter().flatten() {
            for hook in group["hooks"].as_array().into_iter().flatten() {
                let command = hook["command"].as_str().unwrap_or_default().to_string();
                let Some((user, hook_event)) = hook_event_of(&command) else {
                    continue;
                };
                out.push(Entry {
                    event: event.clone(),
                    matcher: group["matcher"].as_str().map(str::to_string),
                    hook_event,
                    user,
                    timeout: hook["timeout"].as_u64(),
                    on_failure: hook["onFailure"].as_str().map(str::to_string),
                    async_rewake: hook["asyncRewake"].as_bool().unwrap_or(false),
                    command,
                });
            }
        }
    }
    out
}

/// `(user level, hook event)` of a wrapper command ending `exec claude-forge hook [--user] <event>'`.
pub(crate) fn hook_event_of(command: &str) -> Option<(bool, String)> {
    let at = command.rfind("exec claude-forge hook ")?;
    let rest = command[at + "exec claude-forge hook ".len()..].trim_end_matches('\'').trim();
    match rest.strip_prefix("--user ") {
        Some(event) => Some((true, event.trim().to_string())),
        None => Some((false, rest.to_string())),
    }
}

/// The script inside a wrapper command `sh -c '<script>'`.
#[track_caller]
pub(crate) fn wrapper_script(command: &str) -> String {
    let inner = command
        .strip_prefix("sh -c '")
        .and_then(|s| s.strip_suffix('\''))
        .unwrap_or_else(|| panic!("not a wrapper command: {command}"));
    inner.to_string()
}

/// The tool names of a matcher (`A|B|C`).
pub(crate) fn matcher_names(matcher: &str) -> Vec<String> {
    matcher.split('|').map(str::to_string).collect()
}

// ----- records -----

/// One `[[table]]` entry of a record: its key → value text (quotes removed).
pub(crate) type RecordEntry = BTreeMap<String, String>;

/// The `[[table]]` entries of a record file, in order: `(table, entry)`.
pub(crate) fn record_entries(text: &str) -> Vec<(String, RecordEntry)> {
    let mut out: Vec<(String, RecordEntry)> = Vec::new();
    let mut current: Option<usize> = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix("[[").and_then(|l| l.strip_suffix("]]")) {
            out.push((name.to_string(), RecordEntry::new()));
            current = Some(out.len() - 1);
        } else if line.starts_with('[') {
            current = None;
        } else if let (Some(i), Some((k, v))) = (current, line.split_once(" = ")) {
            let v = v.trim();
            let v = v.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(v);
            out[i].1.insert(k.trim().to_string(), v.replace("\\\"", "\""));
        }
    }
    out
}

/// The entries of table `table` in the record file at `path` (empty when the file is absent).
pub(crate) fn record_table(path: &Path, table: &str) -> Vec<RecordEntry> {
    let text = fs::read_to_string(path).unwrap_or_default();
    record_entries(&text).into_iter().filter(|(t, _)| t == table).map(|(_, e)| e).collect()
}

/// The `path`s of the owned files a record lists.
pub(crate) fn recorded_files(path: &Path) -> Vec<String> {
    record_table(path, "files").into_iter().filter_map(|e| e.get("path").cloned()).collect()
}

/// The project's machine record, `<state>/<repo-id>/record.toml`.
pub(crate) fn machine_record(p: &Project) -> PathBuf {
    repo_state(p).join("record.toml")
}

/// Sets the lock's `forge = "<version>"` (the launcher's key, 12.21), adding the key when absent.
pub(crate) fn pin_version(p: &Project, version: &str) {
    let path = p.path("forge.lock");
    let text = fs::read_to_string(&path).unwrap_or_default();
    let mut done = false;
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        if !done && line.trim_start().starts_with("forge = ") {
            lines.push(format!("forge = \"{version}\""));
            done = true;
        } else {
            lines.push(line.to_string());
        }
    }
    if !done {
        lines.insert(0, format!("forge = \"{version}\""));
    }
    fs::write(&path, lines.join("\n") + "\n").unwrap_or_else(|e| panic!("cannot write forge.lock: {e}"));
}

// ----- state -----

/// The repo id of a root (12 Definitions): the first 16 hex digits of the sha256 of its physical path.
pub(crate) fn repo_id(root: &Path) -> String {
    let physical = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    sha256_hex(physical.display().to_string().as_bytes())[..16].to_string()
}

/// `<state>/<repo-id>/` of the project.
pub(crate) fn repo_state(p: &Project) -> PathBuf {
    p.state_root().join(repo_id(p.root()))
}

/// The session store of `session` (09.103).
pub(crate) fn session_store(p: &Project, session: &str) -> PathBuf {
    repo_state(p).join("sessions").join(session)
}

/// The sha256 of `bytes`, lowercase hex, computed by the system's `sha256sum` or `shasum`.
pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    use std::io::Write;
    use std::process::Stdio;
    for (prog, args) in [("sha256sum", vec![]), ("shasum", vec!["-a", "256"])] {
        let Ok(mut child) = Command::new(prog)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
        else {
            continue;
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(bytes);
        }
        let out = child.wait_with_output().expect("sha256 tool");
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(hex) = text.split_whitespace().next() {
            return hex.to_string();
        }
    }
    panic!("neither sha256sum nor shasum is available");
}

/// The sha256 of a file's bytes.
#[track_caller]
pub(crate) fn file_sha256(path: &Path) -> String {
    sha256_hex(&fs::read(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display())))
}

// ----- trees -----

/// Every file below `dir` (relative path → bytes), skipping the relative prefixes in `skip`.
pub(crate) fn tree(dir: &Path, skip: &[&str]) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    walk(dir, dir, skip, &mut out);
    out
}

fn walk(root: &Path, dir: &Path, skip: &[&str], out: &mut BTreeMap<String, Vec<u8>>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let rel = path.strip_prefix(root).unwrap_or(&path).display().to_string();
        if skip.iter().any(|s| rel == *s || rel.starts_with(&format!("{s}/"))) {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            walk(root, &path, skip, out);
        } else if meta.file_type().is_symlink() {
            let target = fs::read_link(&path).map(|t| t.display().to_string()).unwrap_or_default();
            out.insert(rel, format!("-> {target}").into_bytes());
        } else {
            out.insert(rel, fs::read(&path).unwrap_or_default());
        }
    }
}

/// The modification times of every file below `dir` (relative path → mtime).
pub(crate) fn mtimes(dir: &Path, skip: &[&str]) -> BTreeMap<String, std::time::SystemTime> {
    tree(dir, skip)
        .into_keys()
        .filter_map(|rel| {
            let t = fs::symlink_metadata(dir.join(&rel)).and_then(|m| m.modified()).ok()?;
            Some((rel, t))
        })
        .collect()
}

/// Sets the modification time of `path` to 2020-01-01 (`touch -t`).
pub(crate) fn age(path: &Path) {
    let ok = Command::new("touch")
        .args(["-t", "202001010000"])
        .arg(path)
        .status()
        .is_ok_and(|s| s.success());
    assert!(ok, "cannot age {}", path.display());
}

/// Polls `f` every 250 ms for at most `secs` seconds; whether it ever held.
pub(crate) fn wait_until(secs: u64, mut f: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        if f() {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// The working tree's status lines (`git status --porcelain`).
pub(crate) fn git_status(p: &Project) -> String {
    p.git(["status", "--porcelain", "--untracked-files=all"])
}

/// The text of every note `forge status --json` reports (and clears).
pub(crate) fn note_texts(p: &Project) -> Vec<String> {
    p.take_notes()
        .iter()
        .map(|n| n["text"].as_str().unwrap_or_default().to_string())
        .collect()
}

// ----- the session -----

/// The main agent's Agent call for the reviewer.
pub(crate) fn reviewer_call(s: &Session) -> ToolCall {
    s.call(
        "Agent",
        json!({
            "subagent_type": "quality-reviewer",
            "description": "review",
            "prompt": "please review",
            "model": "opus",
            "run_in_background": true,
        }),
    )
}

/// A reviewer's answer in a json block.
pub(crate) fn answer(decision: &str, reason: &str) -> String {
    format!("```json\n{}\n```", json!({"decision": decision, "reason": reason}))
}

/// Carries one review through: the Agent call (rewritten), the reviewer's start, its answer (sent back once), its
/// last stop, and PostToolUse of the Agent call. Returns the rewritten Agent input.
#[track_caller]
pub(crate) fn review(s: &Session, reviewer_id: &str, decision: &str, reason: &str) -> Value {
    let agent = reviewer_call(s);
    let pre = s.pre_tool(&agent);
    let rewritten = pre.updated_input().unwrap_or_else(|| panic!("the reviewer call is not rewritten\n{pre:?}"));
    s.subagent_start(reviewer_id, "quality-reviewer");
    s.subagent_stop(reviewer_id, "quality-reviewer", &answer(decision, reason))
        .blocks_subagent(ANSWER_RECORDED);
    let last = s.subagent_stop(reviewer_id, "quality-reviewer", "done");
    assert!(last.block_reason().is_none(), "the reviewer is sent back again\n{last:?}");
    s.post_tool(&agent, json!({"content": [{"type": "text", "text": "done"}]}))
        .has_context(REVIEW_RECORDED);
    rewritten
}

/// An unattended session of `p` (which holds [`acme`]) with one review waiting for `deploy prod` and the reviewer
/// `reviewer_id` linked to it (running). Returns the session and the main agent's Agent call.
#[track_caller]
pub(crate) fn running_review<'p>(p: &'p Project, reviewer_id: &str) -> (Session<'p>, ToolCall) {
    let s = p.session().unattended();
    s.session_start("startup");
    s.prompt("deploy the app to production");
    s.pre_tool(&s.bash("deploy prod")).denies(REVIEW_NEEDED);
    let agent = reviewer_call(&s);
    s.pre_tool(&agent);
    s.subagent_start(reviewer_id, "quality-reviewer");
    (s, agent)
}

/// The PreToolUse answer's raw JSON (panics when there is none).
#[track_caller]
pub(crate) fn output(r: &HookResponse) -> Value {
    r.json().unwrap_or_else(|| panic!("no output\n{r:?}"))
}

/// The lines of an agent text that name a finding of `rel` (`<rel>:<line> …`).
pub(crate) fn lines_about(text: &str, rel: &str) -> usize {
    text.lines().filter(|l| l.starts_with(&format!("{rel}:"))).count()
}
