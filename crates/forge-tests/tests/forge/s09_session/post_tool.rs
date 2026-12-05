//! 09 "PostToolUse and PostToolUseFailure", "PostToolBatch" and "Asynchronous type check": 09.55–09.68.

use std::fs;
use std::process::{Child, Command, Stdio};

use forge_tests::{HookResponse, Pack, Project, Session, json};

use super::support::*;

const FIX_TODO: &str = r#"
description: No TODO left in code.
enforce:
  - grep: {pattern: "TODO"}
fix:
  apply: {shell: "perl -pi -e 's/TODO/DONE/' {files}"}
tests:
  match: ["TODO\n"]
"#;

const NO_MORE_HACKS: &str = r#"
description: No more HACK markers than before.
enforce:
  - grep: {mode: no-increase, pattern: "HACK"}
tests:
  match:
    - {head: {a.txt: "HACK\n"}, files: {a.txt: "HACK\nHACK\n"}}
"#;

const SCRATCH_FIXME: &str = r#"
description: No FIXME in scratch files.
scope: {scratch: true}
enforce:
  - grep: {pattern: "FIXME"}
fix:
  apply: {shell: "perl -pi -e 's/FIXME/FIXED/' {files}"}
tests:
  match: ["FIXME\n"]
"#;

const FIXME_RULE: &str = r#"
description: No FIXME left in code.
enforce:
  - grep: {pattern: "FIXME"}
tests:
  match: ["FIXME\n"]
"#;

#[test]
fn s09_55_the_files_a_call_changed() {
    let p = ready(&[todo_pack()]);
    p.file("old.txt", "fine\n").commit("old");
    let s = p.session();
    s.prompt("write files");
    let c = s.bash_through("printf 'TODO\\n' > a.txt && printf 'TODO\\n' > gone.txt && rm gone.txt && printf 'TODO\\n' >> old.txt");
    let context = c.batch.context().unwrap_or_default();
    assert!(context.contains(&format!("a.txt:1 {TODO_MSG}")), "{context}");
    assert!(context.contains(&format!("old.txt:2 {TODO_MSG}")), "{context}");
    assert!(!context.contains("gone.txt"), "{context}");

    let w = s.write_through("b.txt", "TODO\n");
    w.batch.has_context(&format!("b.txt:1 {TODO_MSG}"));
}

#[test]
fn s09_56_a_failed_bash_calls_changes_are_collected() {
    let p = ready(&[todo_pack()]);
    let s = p.session();
    s.prompt("write a file");
    let c = s.bash_through("printf 'TODO\\n' > a.txt; exit 3");
    c.batch.has_context(&format!("a.txt:1 {TODO_MSG}"));

    let call = s.bash("printf 'TODO\\n' > b.txt; sleep 100");
    s.pre_tool(&call).not_refused();
    p.file("b.txt", "TODO\n");
    s.post_tool_failure(&call, "Interrupted by user", true);
    s.batch_end(&[&call]).has_context(&format!("b.txt:1 {TODO_MSG}"));
}

#[test]
fn s09_57_forge_claude_git_and_excluded_files_are_never_collected() {
    let p = ready(&[todo_pack()]);
    p.role("deps", "description: installed packages\nfiles: [\"deps/**\"]\nexcluded: true\n");
    p.commit("role");
    let s = p.session();
    s.prompt("write files");
    let c = s.bash_through(
        "mkdir -p .forge/x sub/.claude deps sub/.git && printf 'TODO\\n' > .forge/x/n.txt && \
         printf 'TODO\\n' > sub/.claude/n.txt && printf 'TODO\\n' > deps/n.txt && printf 'TODO\\n' > sub/.git/n.txt",
    );
    c.batch.no_opinion();
    s.write_through(".claude/notes.txt", "TODO\n").batch.no_opinion();
}

#[test]
fn s09_58_at_most_20_files_are_judged_per_call() {
    let p = ready(&[todo_pack()]);
    let s = p.session();
    s.prompt("write many files");
    let c = s.bash_through("for i in $(seq 10 34); do printf 'TODO\\n' > f$i.txt; done");
    let context = c.batch.context().unwrap_or_default();
    let judged: Vec<String> = (10..35).map(|i| format!("f{i}.txt")).filter(|f| context.contains(f.as_str())).collect();
    assert!(judged.len() <= 20, "{} files judged: {judged:?}", judged.len());
    let stop = s.stop().context().unwrap_or_default();
    let all: Vec<String> = (10..35).map(|i| format!("f{i}.txt")).collect();
    assert!(
        all.iter().any(|f| stop.contains(f.as_str()) && !context.contains(f.as_str())),
        "Stop did not judge the files left over:\n{stop}"
    );
}

#[test]
fn s09_59_an_after_edit_run_judges_against_the_base_and_writes_fixes() {
    let p = ready(&[Pack::new("acme").rule("fix-todo", FIX_TODO).rule("hacks", NO_MORE_HACKS)]);
    p.file("a.txt", "HACK\n").commit("one hack");
    let s = p.session();
    // Before the first prompt, the base is HEAD.
    s.write_through("a.txt", "HACK\nHACK\n").batch.has_context("(1 -> 2)");

    s.prompt("tidy up");
    s.write_through("b.txt", "x TODO\n");
    assert_eq!(p.read("b.txt"), "x DONE\n", "the fix was not written at once");
}

#[test]
fn s09_60_outside_and_scratch_files() {
    let p = ready(&[Pack::new("acme").rule("no-todo", TODO_RULE).rule("scratch", SCRATCH_FIXME)]);
    let s = p.session();
    s.prompt("write notes elsewhere");
    let outside = p.home().join("notes/out.txt");
    let c = s.write_through(&outside.display().to_string(), "TODO\n");
    c.batch.has_context(&format!("{}:1 Advice: {TODO_MSG}", outside.display()));

    let scratch = p.tmp().join("scratch.txt");
    let c = s.write_through(&scratch.display().to_string(), "FIXME TODO\n");
    c.batch.has_context("No FIXME in scratch files.");
    c.batch.context_lacks(TODO_MSG);
    assert_eq!(fs::read_to_string(&scratch).expect("scratch"), "FIXME TODO\n", "a scratch file was rewritten");
}

#[test]
fn s09_61_a_call_with_an_id_holds_its_findings_for_the_batch() {
    let p = ready(&[todo_pack()]);
    let s = p.session();
    s.prompt("write");
    let call = s.write("a.txt", "TODO\n");
    s.pre_tool(&call);
    p.file("a.txt", "TODO\n");
    s.post_tool(&call, json!({"type": "create"})).no_opinion();
    s.batch_end(&[&call]).has_context(&format!("a.txt:1 {TODO_MSG}"));
}

#[test]
fn s09_62_a_call_without_an_id_gives_its_findings_at_once() {
    let p = ready(&[todo_pack()]);
    let s = p.session();
    s.prompt("write");
    let call = s.call_without_id("Write", json!({"file_path": p.path("a.txt").display().to_string(), "content": "TODO\n"}));
    s.pre_tool(&call);
    p.file("a.txt", "TODO\n");
    s.post_tool(&call, json!({"type": "create"})).has_context(&format!("a.txt:1 {TODO_MSG}"));
}

#[test]
fn s09_63_a_clean_run_gives_nothing() {
    let p = ready(&[todo_pack()]);
    let s = p.session();
    s.prompt("write");
    let c = s.write_through("a.txt", "all good\n");
    c.post.no_opinion();
    c.batch.no_opinion();
}

#[test]
fn s09_64_the_batch_gives_the_last_run_per_file_within_the_lines_budget() {
    let p = ready(&[Pack::new("acme").rule("no-todo", TODO_RULE).rule("no-fixme", FIXME_RULE)]);
    let s = p.session();
    s.prompt("write");
    let first = s.write("a.txt", "TODO\n");
    s.pre_tool(&first);
    p.file("a.txt", "TODO\n");
    s.post_tool(&first, json!({}));
    let second = s.write("a.txt", "x\n\nTODO\n");
    s.pre_tool(&second);
    p.file("a.txt", "x\n\nTODO\n");
    s.post_tool(&second, json!({}));
    let batch = s.batch_end(&[&first, &second]);
    batch.has_context(&format!("a.txt:3 {TODO_MSG}"));
    batch.context_lacks("a.txt:1 ");

    let many = "TODO FIXME\n".repeat(15);
    let c = s.write_through("b.txt", &many);
    let context = c.batch.context().unwrap_or_default();
    let lines: Vec<&str> = context.lines().filter(|l| !l.trim().is_empty()).collect();
    assert!(lines.len() <= 21, "{} lines:\n{context}", lines.len());
    let last = lines.last().copied().unwrap_or_default();
    assert!(last.starts_with('(') && last.ends_with("more lines)"), "no `(<n> more lines)` last:\n{context}");
}

#[test]
fn s09_65_a_batch_without_held_findings_says_nothing() {
    let p = ready(&[todo_pack()]);
    let s = p.session();
    s.prompt("read");
    let call = s.read("README.txt");
    s.batch_end(&[&call]).no_opinion();
}

/// A Python project whose type service runs for the session `s` started: `ty` checks it.
fn typed_project() -> Project {
    let p = Project::new();
    p.file("pyproject.toml", "[project]\nname = \"shop\"\nversion = \"0\"\nrequires-python = \">=3.12\"\n");
    p.file("shop.py", "x: int = 1\n");
    p.commit("init");
    apply(&p);
    p.commit("apply");
    p
}

/// Edits shop.py with a type error and asks the asynchronous check until it answers something other than "no
/// opinion" (the service may still be loading), for at most `secs`.
fn wake(s: &Session, p: &Project, secs: u64) -> Option<HookResponse> {
    p.file("shop.py", "x: int = \"one\"\n");
    let call = s.write("shop.py", "x: int = \"one\"\n");
    let mut got = None;
    wait_until(secs, || {
        let r = s.post_tool_types(&call, json!({"type": "update"}));
        let woke = r.run.code == 2;
        if woke {
            got = Some(r);
        }
        woke
    });
    got
}

#[test]
fn s09_66_the_type_check_wakes_the_agent_on_new_errors() {
    let p = typed_project();
    let s = p.session();
    s.session_start("startup");
    let r = wake(&s, &p, 180).expect("the type check never woke the agent");
    r.wakes("The edited files have type errors:");
    assert!(r.run.stderr.contains("shop.py"), "{r:?}");
    assert!(r.run.stderr.lines().count() <= 21, "{r:?}");
    s.session_end("other");
}

#[test]
fn s09_67_the_type_check_never_starts_the_service() {
    let p = typed_project();
    let s = p.session();
    p.file("shop.py", "x: int = \"one\"\n");
    let call = s.write("shop.py", "x: int = \"one\"\n");
    s.post_tool_types(&call, json!({"type": "update"})).no_opinion();
    std::thread::sleep(std::time::Duration::from_secs(2));
    let id = repo_id(p.root());
    let started = fs::read_dir(p.cache_root().join("types"))
        .map(|d| d.flatten().any(|e| e.file_name().to_string_lossy().starts_with(&id)))
        .unwrap_or(false);
    assert!(!started, "the type check started a type service");
}

#[test]
fn s09_68_unattended_sdk_sessions_and_the_typecheck_switch() {
    let p = typed_project();
    let s = p.session();
    s.session_start("startup");
    // Wait for the service: an attended session is woken.
    wake(&s, &p, 180).expect("the type check never woke the agent");
    p.file("shop.py", "x: int = 1\n");

    let sdk = s.clone().unattended();
    let call = sdk.write("shop.py", "x: int = \"one\"\n");
    p.file("shop.py", "x: int = \"one\"\n");
    sdk.post_tool_types(&call, json!({})).no_opinion();
    s.clone().env("FORGE_EDIT_TYPECHECK", "never").post_tool_types(&call, json!({})).no_opinion();
    p.file("shop.py", "x: int = 1\n");
    let always = sdk.clone().env("FORGE_EDIT_TYPECHECK", "always");
    wake(&always, &p, 60).expect("FORGE_EDIT_TYPECHECK=always did not run the check");
    s.session_end("other");
}

/// Starts `claude-forge hook <event>` with `input` on stdin, as a session's hook, without waiting for it.
fn spawn_hook(p: &Project, event: &str, input: String) -> Child {
    let mut cmd = Command::new(p.sandbox_bin().join("claude-forge"));
    cmd.args(["hook", event]).current_dir(p.root()).env_clear();
    for (k, v) in p.base_env() {
        cmd.env(k, v);
    }
    cmd.env("CLAUDE_PROJECT_DIR", p.root()).env("CLAUDE_ENV_FILE", p.env_file());
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("spawn hook");
    use std::io::Write;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes());
    }
    child
}

#[test]
fn s09_107_concurrent_hooks_never_lose_each_others_updates() {
    let p = ready(&[todo_pack()]);
    let s = p.session();
    s.prompt("write files");
    let calls: Vec<_> = (0..6).map(|i| s.write(&format!("f{i}.txt"), "TODO\n")).collect();
    for (i, c) in calls.iter().enumerate() {
        s.pre_tool(c);
        p.file(&format!("f{i}.txt"), "TODO\n");
    }
    let children: Vec<Child> = calls
        .iter()
        .map(|c| {
            let input = json!({
                "session_id": s.id(), "cwd": p.root().display().to_string(), "hook_event_name": "PostToolUse",
                "permission_mode": "default", "tool_name": c.name, "tool_input": c.input, "tool_use_id": c.id,
                "tool_response": {"type": "create"},
            });
            spawn_hook(&p, "post-tool", input.to_string())
        })
        .collect();
    for child in children {
        let out = child.wait_with_output().expect("hook");
        assert_eq!(out.status.code(), Some(0));
    }
    let refs: Vec<&forge_tests::ToolCall> = calls.iter().collect();
    let batch = s.batch_end(&refs);
    for i in 0..6 {
        batch.has_context(&format!("f{i}.txt:1"));
    }
}
