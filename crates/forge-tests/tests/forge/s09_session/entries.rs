//! 09 "Entries and dispatch" and "Levels": 09.1–09.15.

use forge_tests::{Project, json};

use super::support::*;

/// `(event, matcher, hook event, timeout, onFailure, asyncRewake)`; a generated matcher is `*`.
type Row = (String, Option<String>, String, Option<u64>, Option<String>, bool);

fn row(
    (event, matcher, hook_event, timeout, on_failure, rewake): (&str, Option<&str>, &str, u64, Option<&str>, bool),
) -> Row {
    (
        event.to_string(),
        matcher.map(str::to_string),
        hook_event.to_string(),
        Some(timeout),
        on_failure.map(str::to_string),
        rewake,
    )
}

/// The entries of `settings` other than capability triggers, generated matchers written `*`, sorted.
fn rows(settings: &forge_tests::Value, user: bool) -> Vec<Row> {
    let mut out: Vec<Row> = forge_entries(settings)
        .into_iter()
        .filter(|e| e.hook_event != "trigger")
        .map(|e| {
            assert_eq!(e.user, user, "the level of {e:?}");
            let generated = match (e.event.as_str(), e.hook_event.as_str()) {
                ("PreToolUse", _) => e.matcher.as_deref() != Some("Bash"),
                ("PostToolUse", _) => true,
                _ => false,
            };
            let matcher = if generated { Some("*".to_string()) } else { e.matcher.clone() };
            (e.event, matcher, e.hook_event, e.timeout, e.on_failure, e.async_rewake)
        })
        .collect();
    out.sort();
    out
}

#[test]
fn s09_1_apply_registers_exactly_the_hook_entries_of_its_level() {
    let p = ready(&[todo_pack()]);
    p.apply_user();

    let mut project = vec![
        row(("SessionStart", Some("startup|resume|clear|compact"), "session-start", 10, None, false)),
        row(("UserPromptSubmit", None, "prompt", 10, None, false)),
        row(("PreToolUse", Some("Bash"), "pre-tool", 180, Some("block"), false)),
        row(("PreToolUse", Some("*"), "pre-tool", 180, None, false)),
        row(("PostToolUse", Some("*"), "post-tool", 60, None, false)),
        row(("PostToolUseFailure", Some("Bash"), "post-tool", 60, None, false)),
        row(("PostToolBatch", None, "batch-end", 30, None, false)),
        row(("PostToolBatch", None, "post-tool-types", 300, None, true)),
        row(("Stop", None, "stop", 600, None, false)),
        row(("PermissionRequest", None, "permission", 180, None, false)),
        row(("SubagentStart", Some("quality-reviewer"), "subagent-start", 30, None, false)),
        row(("SubagentStop", Some("quality-reviewer"), "subagent-stop", 30, None, false)),
        row(("SessionEnd", None, "session-end", 10, None, false)),
    ];
    project.sort();
    assert_eq!(rows(&json_at(&p, ".claude/settings.json"), false), project);

    let mut user = vec![
        row(("PreToolUse", Some("Bash"), "pre-tool", 180, Some("block"), false)),
        row(("PreToolUse", Some("*"), "pre-tool", 180, None, false)),
        row(("PostToolUse", Some("*"), "post-tool", 30, None, false)),
        row(("PermissionRequest", None, "permission", 180, None, false)),
        row(("SubagentStart", Some("quality-reviewer"), "subagent-start", 30, None, false)),
        row(("SubagentStop", Some("quality-reviewer"), "subagent-stop", 30, None, false)),
        row(("Notification", Some("permission_prompt|idle_prompt"), "notification", 5, None, false)),
    ];
    user.sort();
    assert_eq!(rows(&user_settings(&p), true), user);
}

#[test]
fn s09_2_matchers_come_from_the_tool_kind_table() {
    let p = ready(&[todo_pack()]);
    let entries = forge_entries(&json_at(&p, ".claude/settings.json"));
    let matcher_of = |event: &str, hook_event: &str, not: Option<&str>| -> Vec<String> {
        let e = entries
            .iter()
            .find(|e| e.event == event && e.hook_event == hook_event && e.matcher.as_deref() != not)
            .unwrap_or_else(|| panic!("no {event} {hook_event} entry in {entries:#?}"));
        matcher_names(e.matcher.as_deref().unwrap_or_default())
    };
    let read = ["Read", "NotebookRead", "Grep", "Glob"];
    let edit = ["Edit", "Write", "MultiEdit", "NotebookEdit"];
    let agent = ["Agent", "Task"];

    let pre = matcher_of("PreToolUse", "pre-tool", Some("Bash"));
    for name in read.iter().chain(&edit).chain(&agent).chain(&["SubagentHandback", "SendMessage"]) {
        assert!(pre.iter().any(|m| m == name), "PreToolUse lacks {name}: {pre:?}");
    }
    let post = matcher_of("PostToolUse", "post-tool", None);
    for name in edit.iter().chain(&agent).chain(&["Bash"]) {
        assert!(post.iter().any(|m| m == name), "PostToolUse post-tool lacks {name}: {post:?}");
    }

    let known: Vec<&str> =
        ["Bash", "SubagentHandback", "SendMessage"].iter().chain(&read).chain(&edit).chain(&agent).copied().collect();
    for e in entries.iter().filter(|e| e.hook_event != "trigger" && e.event.contains("Tool")) {
        for name in matcher_names(e.matcher.as_deref().unwrap_or_default()).into_iter().filter(|n| !n.is_empty()) {
            assert!(known.contains(&name.as_str()) || name.starts_with("mcp__"), "{} lists {name} by hand", e.event);
        }
    }
}

#[test]
fn s09_3_a_server_tool_reaches_the_entries_of_its_kind() {
    // A Python project: Serena (the code pack's server) serves its language, so its tool is active.
    let p = Project::new();
    p.file("pyproject.toml", "[project]\nname = \"shop\"\nversion = \"0\"\n");
    p.file("shop.py", "print(1)\n");
    p.pack(&todo_pack());
    p.commit("init");
    p.apply();
    p.commit("apply");
    let entries = forge_entries(&json_at(&p, ".claude/settings.json"));
    let pre = entries
        .iter()
        .find(|e| e.event == "PreToolUse" && e.matcher.as_deref() != Some("Bash"))
        .and_then(|e| e.matcher.clone())
        .unwrap_or_default();
    assert!(pre.split('|').any(|m| m.starts_with("mcp__serena__")), "no Serena tool in the PreToolUse matcher: {pre}");

    let s = p.session();
    let state_file = p.state_root().join("notes.txt").display().to_string();
    s.pre_tool(&s.call("mcp__serena__read_file", json!({"relative_path": state_file}))).denies(INTERNALS);
    s.pre_tool(&s.read(&state_file)).denies(INTERNALS);
}

#[test]
fn s09_3_b_a_known_servers_tools_reach_the_entries_where_forge_does_not_set_it_up() {
    // no language of Serena's here: Forge adds no server, a person may
    let p = ready(&[acme()]);
    assert!(!p.path(".mcp.json").exists(), "Forge set a server up");
    let entries = forge_entries(&json_at(&p, ".claude/settings.json"));
    let reads = |event: &str, tool: &str| {
        let named = |m: &str| matcher_names(m).iter().any(|n| n == tool);
        entries.iter().any(|e| e.event == event && e.matcher.as_deref().is_some_and(named))
    };
    assert!(reads("PreToolUse", "mcp__serena__read_file"), "{entries:?}");
    assert!(reads("PostToolUse", "mcp__serena__replace_content"), "{entries:?}");
}

#[test]
fn s09_4_input_that_is_not_json_is_read_as_empty() {
    let p = ready(&[acme()]);
    let s = p.session();
    s.hook_raw("pre-tool", b"{this is not json".to_vec()).no_opinion();
    s.hook_raw("stop", Vec::new()).no_opinion();
}

#[test]
fn s09_5_a_missing_field_never_fails_a_hook() {
    let p = ready(&[acme()]);
    let s = p.session();
    s.hook("pre-tool", "PreToolUse", json!({"tool_name": "Bash"})).no_opinion();
    s.hook("pre-tool", "PreToolUse", json!({"tool_input": {"command": "shipit now"}})).no_opinion();
    s.hook("post-tool", "PostToolUse", json!({"tool_name": "Write"})).no_opinion();
    s.hook_raw("prompt", b"{}".to_vec()).no_opinion();
}

#[test]
fn s09_6_an_unknown_event_gets_no_opinion() {
    let p = ready(&[acme()]);
    p.session().hook("no-such-event", "SomethingNew", json!({"x": 1})).no_opinion();
}

#[test]
fn s09_7_a_project_hook_outside_any_project_says_nothing_and_writes_nothing() {
    let p = Project::new();
    p.file("a.txt", "x\n").commit("init");
    let s = p.session();
    s.session_start("startup").no_opinion();
    s.prompt("hello").no_opinion();
    s.pre_tool(&s.write("forge.lock", "x")).no_opinion();
    s.write_through("b.txt", "TODO\n").batch.no_opinion();
    s.stop().no_opinion();
    assert!(!p.repo_state().exists(), "state was written for a directory that is no project");
    assert_eq!(git_status(&p), "?? b.txt\n");
}

#[test]
fn s09_8_every_hook_exits_0() {
    let p = ready(&[acme()]);
    p.file("a.txt", "TODO\n");
    let s = p.session();
    let call = s.write("a.txt", "TODO\n");
    let codes = [
        s.session_start("startup").run.code,
        s.prompt("go").run.code,
        s.pre_tool(&s.bash("shipit now")).run.code,
        s.pre_tool(&s.bash("deploy prod")).run.code,
        s.post_tool(&call, json!({})).run.code,
        s.post_tool_failure(&s.bash("false"), "Exit code 1", false).run.code,
        s.batch_end(&[&call]).run.code,
        s.stop().run.code,
        s.permission(&s.bash("ls")).run.code,
        s.subagent_start("a1", "general-purpose").run.code,
        s.subagent_stop("a1", "general-purpose", "done").run.code,
        s.session_end("other").run.code,
        s.hook_raw("pre-tool", b"garbage".to_vec()).run.code,
    ];
    assert!(codes.iter().all(|c| *c == 0), "exit codes: {codes:?}");
}

#[test]
fn s09_9_the_reviewer_is_judged_by_refusals_and_guards_but_never_by_runs() {
    let p = ready(&[acme()]);
    let (s, _, _) = running_review(&p, "rev-1");
    let r = s.as_subagent("rev-1", "quality-reviewer");

    r.pre_tool(&r.read(&p.state_root().join("x").display().to_string())).denies(INTERNALS);
    r.pre_tool(&r.bash("claude-forge status")).denies(BY_HAND);
    r.pre_tool(&r.bash("shipit now")).denies(SHIPIT_REASON);

    p.file("scratch.txt", "TODO\n");
    let call = r.bash("printf 'TODO\\n' > scratch.txt");
    r.pre_tool(&call).not_refused();
    r.post_tool(&call, json!({"stdout": "", "stderr": "", "interrupted": false})).no_opinion();
    r.batch_end(&[&call]).no_opinion();
}

#[test]
fn s09_10_the_project_level_judges_the_policies_the_user_level_none() {
    let p = ready(&[acme()]);
    p.apply_user();
    let s = p.session();
    let u = s.clone().user_level();
    s.pre_tool(&s.bash("shipit now")).denies(SHIPIT_REASON);
    s.pre_tool(&s.bash("git reset --hard")).denies("git reset --hard");
    u.pre_tool(&u.bash("shipit now")).no_opinion();
    u.pre_tool(&u.bash("git reset --hard")).no_opinion();

    let elsewhere = Project::without_git();
    elsewhere.apply_user();
    let u = elsewhere.session().user_level();
    u.pre_tool(&u.bash("git reset --hard")).no_opinion();
}

#[test]
fn s09_12_with_the_user_level_the_internals_are_refused_once_by_it() {
    let p = ready(&[todo_pack()]);
    p.apply_user();
    let s = p.session();
    let call = s.write("forge.lock", "forge = \"0.0.1\"\n");
    s.clone().user_level().pre_tool(&call).denies(INTERNALS);
    s.pre_tool(&call).no_opinion();
}

#[test]
fn s09_13_without_the_user_level_the_project_refuses_the_internals() {
    let p = ready(&[todo_pack()]);
    let s = p.session();
    s.pre_tool(&s.write("forge.lock", "forge = \"0.0.1\"\n")).denies(INTERNALS);
}

#[test]
fn s09_14_with_the_user_level_a_permission_request_is_reviewed_by_it() {
    let p = ready(&[todo_pack()]);
    p.apply_user();
    let s = p.session().unattended();
    s.prompt("clean the build");
    let call = s.bash("rm -rf build");
    s.permission(&call).no_opinion();
    let user = s.clone().user_level().permission(&call);
    assert!(user.verdict().is_some(), "the user level gave no verdict\n{user:?}");
}

#[test]
fn s09_15_with_the_user_level_the_reviewer_is_handled_by_it_only() {
    // the project's ask is routed to a review; the user level carries the review, and the project reads its verdict
    let p = ready(&[acme()]);
    p.apply_user();
    let s = p.session().unattended();
    let u = s.clone().user_level();
    s.prompt("deploy the app to production");
    s.pre_tool(&s.bash("deploy prod")).denies(REVIEW_NEEDED);

    let agent = reviewer_call(&s);
    s.pre_tool(&agent).no_opinion();
    let rewritten = u.pre_tool(&agent).updated_input().expect("the user level did not rewrite the reviewer call");
    let given = answer(rewritten["prompt"].as_str().unwrap_or_default(), "allow", "asked for");
    s.subagent_start("rev-1", "quality-reviewer").no_opinion();
    u.subagent_start("rev-1", "quality-reviewer");
    s.subagent_stop("rev-1", "quality-reviewer", &given).no_opinion();
    u.subagent_stop("rev-1", "quality-reviewer", &given).blocks_subagent(ANSWER_RECORDED);
    u.subagent_stop("rev-1", "quality-reviewer", "done");
    let done = json!({"content": [{"type": "text", "text": "done"}]});
    s.post_tool(&agent, done.clone()).no_opinion();
    u.post_tool(&agent, done).has_context(REVIEW_RECORDED);

    let retry = s.pre_tool(&s.bash("deploy prod"));
    assert_eq!(retry.decision().as_deref(), Some("allow"), "{retry:?}");
    u.pre_tool(&u.bash("deploy prod")).no_opinion();
}
