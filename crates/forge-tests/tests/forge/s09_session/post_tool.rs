//! 09 "PostToolUse and PostToolUseFailure", "PostToolBatch" and "Asynchronous type check": 09.55–09.68.

use std::fs;

use forge_tests::{HookResponse, Pack, Project, Session, json};

use super::support::*;

const FIX_TODO: &str = r#"
description: No TODO left in code.
enforce:
  - grep: {pattern: "TODO"}
fix:
  apply: {shell: "perl -pi -e 's/TODO/DONE/' {files}"}
tests:
  match: [{files: {app.py: "TODO\n"}}]
"#;

const SCRATCH_FIXME: &str = r#"
description: No FIXME in scratch files.
scope: {scratch: true}
enforce:
  - grep: {pattern: "FIXME"}
fix:
  apply: {shell: "perl -pi -e 's/FIXME/FIXED/' {files}"}
tests:
  match: [{files: {app.py: "FIXME\n"}}]
"#;

const FIXME_RULE: &str = r#"
description: No FIXME left in code.
enforce:
  - grep: {pattern: "FIXME"}
tests:
  match: [{files: {app.py: "FIXME\n"}}]
"#;

#[test]
fn s09_55_the_files_a_call_changed() {
    let p = ready(&[todo_pack()]);
    p.file("old.txt", "fine\n").commit("old");
    let s = p.session();
    s.prompt("write files");
    let c = s.bash_through(
        "printf 'TODO\\n' > a.txt && printf 'TODO\\n' > gone.txt && rm gone.txt && printf 'TODO\\n' >> old.txt",
    );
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
    p.role("deps", "description: installed packages\nfiles: [\"deps/**\"]\nmarks: [excluded]\n");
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
    // The judged files are cleaned up, so Stop's findings (capped per rule run, 08.51) are only the ones left over.
    for f in &judged {
        p.file(f, "clean\n");
    }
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

const SPACE_EQUALS: &str = r#"
description: Assignments have spaces around their equals sign.
enforce:
  - run:
      phase: format
      whole: {shell: "! grep -l 'x=1' {files}"}
      files: {shell: "perl -pi -e 's/x=1/x = 1/' {files}"}
tests:
  match: [{files: {app.py: "x=1\n"}}]
"#;

#[test]
fn s09_59_b_a_formatters_rewrite_is_said_after_a_bash_edit() {
    // after a Bash edit Claude Code says nothing of what a hook rewrote; after an Edit or Write it says it itself
    let p = ready(&[Pack::new("acme").rule("spaced", SPACE_EQUALS)]);
    let s = p.session();
    s.prompt("write files");

    let bash = s.bash_through("printf 'x=1\\n' > a.py && printf 'y\\n' > b.py");
    let write = s.write_through("c.py", "x=1\n");

    assert_eq!(p.read("a.py"), "x = 1\n", "the formatter did not run");
    bash.post.has_context("`a.py` was formatted with acme/spaced.");
    bash.post.context_lacks("b.py");
    assert_eq!(p.read("c.py"), "x = 1\n", "the formatter did not run");
    write.post.context_lacks("formatted");
}

#[test]
fn s09_60_outside_and_scratch_files() {
    let p = ready(&[Pack::new("acme").rule("no-todo", TODO_RULE).rule("scratch", SCRATCH_FIXME)]);
    let s = p.session();
    s.prompt("write notes elsewhere");
    let outside = p.home().join("notes/out.txt");
    let c = s.write_through(&outside.display().to_string(), "TODO\n");
    c.batch.has_context(&format!("{}:1 Advice: {TODO_MSG}", outside.display()));

    // written from the home directory, it is the same place (09.45); in a session of its own: advice is given once a turn
    let other = p.session().with_id("other");
    other.prompt("write notes at home");
    let call = other.call_without_id("Write", json!({"file_path": "~/notes/home.txt", "content": "TODO\n"}));
    other.pre_tool(&call).not_refused();
    let home = p.home().join("notes/home.txt");
    fs::write(&home, "TODO\n").expect("home file");
    other.post_tool(&call, json!({"type": "create"})).has_context(&format!("{}:1 Advice: {TODO_MSG}", home.display()));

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
    let call =
        s.call_without_id("Write", json!({"file_path": p.path("a.txt").display().to_string(), "content": "TODO\n"}));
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

/// A rule whose check fails (exit 3, a Forge failure, 08.33) while `broken` exists, saying why on stderr.
const BREAKS_RULE: &str = r#"
description: Text files are checked.
scope: {files: ["**/*.txt"]}
enforce:
  - run:
      phase: lint
      whole: {shell: "if [ -f broken ]; then echo 'config unreadable' >&2; exit 3; fi"}
tests:
  match: [{files: {a.txt: "x\n"}}]
"#;

#[test]
fn s09_63_b_the_agent_is_told_once_which_rules_are_not_enforced_and_when_they_are_again() {
    let p = ready(&[Pack::new("acme").rule("checked", BREAKS_RULE)]);
    p.file("broken", "").commit("broken");
    let s = p.session();
    s.prompt("write");

    let first = s.write_through("a.txt", "one\n");
    first.post.has_context("Forge is not checking these rules now: acme/checked (");
    first.post.has_context("config unreadable");
    s.write_through("b.txt", "two\n").post.context_lacks("Forge is not checking");

    fs::remove_file(p.path("broken")).expect("remove");
    s.write_through("c.txt", "three\n").post.has_context("Forge checks every rule again.");
    s.write_through("d.txt", "four\n").post.context_lacks("Forge checks every rule again.");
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

/// Edits shop.py with a type error and asks the asynchronous check until it answers something other than "no
/// opinion" (the service may still be loading), for at most `secs`.
fn wake(s: &Session, p: &Project, secs: u64) -> Option<HookResponse> {
    p.file("shop.py", "x: int = \"one\"\n");
    let call = s.write("shop.py", "x: int = \"one\"\n");
    let mut got = None;
    wait_until(secs, || {
        let r = s.post_tool_types(&[&call]);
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
    let p = forge_tests::fixtures::python_shop(&[("shop.py", "x: int = 1\n")]);
    let s = p.session();
    s.session_start("startup");
    let r = wake(&s, &p, 180).expect("the type check never woke the agent");
    r.wakes("The edited files have type errors:");
    assert!(r.run.stderr.contains("shop.py"), "{r:?}");
    assert!(r.run.stderr.lines().count() <= 21, "{r:?}");
    s.session_end("other");
}

#[test]
fn s09_66_c_a_batch_is_checked_once_its_calls_have_all_landed() {
    let p = forge_tests::fixtures::python_shop(&[("shop.py", "x: int = 1\n"), ("cart.py", "y: int = 1\n")]);
    let s = p.session();
    s.session_start("startup");
    wake(&s, &p, 180).expect("the type check never woke the agent");
    // Two calls of one batch: the first file's error stays, the second's is fixed by its own later edit.
    p.file("shop.py", "x: int = \"one\"\n");
    let broken = s.write("shop.py", "x: int = \"one\"\n");
    let cart_bad = s.write("cart.py", "y: int = \"one\"\n");
    p.file("cart.py", "y: int = 1\n");
    let cart_fixed = s.write("cart.py", "y: int = 1\n");

    let r = s.post_tool_types(&[&broken, &cart_bad, &cart_fixed]);

    r.wakes("The edited files have type errors:");
    assert!(r.run.stderr.contains("shop.py"), "{r:?}");
    assert!(!r.run.stderr.contains("cart.py"), "an error a later call of the batch fixed was reported: {r:?}");
    s.session_end("other");
}

#[test]
fn s09_66_b_a_project_checked_by_mypy_gets_no_errors_from_ty() {
    // mypy is the project's type checker: ty's service may run for Forge's own type questions, never to report errors.
    let p = Project::new();
    p.file(
        "pyproject.toml",
        "[project]\nname = \"shop\"\nversion = \"0\"\nrequires-python = \">=3.12\"\n\n\
         [project.optional-dependencies]\ndev = [\"mypy>=1.10\"]\n\n[tool.mypy]\nstrict = true\n",
    );
    p.file("shop.py", "x: int = 1\n").commit("init");
    p.apply();
    p.commit("apply");
    let s = p.session();
    s.session_start("startup");
    assert!(forge_tests::files::wait_until(30, || p.types_socket().is_some()), "ty's service did not start");
    assert!(wake(&s, &p, 30).is_none(), "ty's errors woke the agent in a mypy project");
    s.session_end("other");
}

#[test]
fn s09_67_the_type_check_never_starts_the_service() {
    let p = forge_tests::fixtures::python_shop(&[("shop.py", "x: int = 1\n")]);
    let s = p.session();
    p.file("shop.py", "x: int = \"one\"\n");
    let call = s.write("shop.py", "x: int = \"one\"\n");
    s.post_tool_types(&[&call]).no_opinion();
    // A service started in the background shows its socket within the wait.
    let started = forge_tests::files::wait_until(2, || p.types_socket().is_some());
    assert!(!started, "the type check started a type service");
}

#[test]
fn s09_68_unattended_sdk_sessions_and_the_typecheck_switch() {
    let p = forge_tests::fixtures::python_shop(&[("shop.py", "x: int = 1\n")]);
    let s = p.session();
    s.session_start("startup");
    // Wait for the service: an attended session is woken.
    wake(&s, &p, 180).expect("the type check never woke the agent");
    p.file("shop.py", "x: int = 1\n");

    let sdk = s.clone().unattended();
    let call = sdk.write("shop.py", "x: int = \"one\"\n");
    p.file("shop.py", "x: int = \"one\"\n");
    sdk.post_tool_types(&[&call]).no_opinion();
    s.clone().env("FORGE_EDIT_TYPECHECK", "never").post_tool_types(&[&call]).no_opinion();
    p.file("shop.py", "x: int = 1\n");
    let always = sdk.clone().env("FORGE_EDIT_TYPECHECK", "always");
    wake(&always, &p, 60).expect("FORGE_EDIT_TYPECHECK=always did not run the check");
    s.session_end("other");
}

#[test]
fn s09_107_a_concurrent_hooks_never_lose_each_others_updates() {
    let p = ready(&[todo_pack()]);
    let s = p.session();
    s.prompt("write files");
    let calls: Vec<_> = (0..6).map(|i| s.write(&format!("f{i}.txt"), "TODO\n")).collect();
    for (i, c) in calls.iter().enumerate() {
        s.pre_tool(c);
        p.file(&format!("f{i}.txt"), "TODO\n");
    }
    let posts: Vec<(&forge_tests::ToolCall, forge_tests::Value)> =
        calls.iter().map(|c| (c, json!({"type": "create"}))).collect();
    for r in s.post_tools_at_once(&posts) {
        r.run.success();
    }
    let refs: Vec<&forge_tests::ToolCall> = calls.iter().collect();
    let batch = s.batch_end(&refs);
    for i in 0..6 {
        batch.has_context(&format!("f{i}.txt:1"));
    }
}

/// A rule of `files` that cannot be checked while `broken` exists (exit 3, 08.33).
fn breaks_on(files: &str) -> String {
    format!(
        r#"
description: Text files are checked.
scope: {{files: {files}}}
enforce:
  - run:
      phase: lint
      whole: {{shell: "if [ -f broken ]; then echo 'config unreadable' >&2; exit 3; fi"}}
tests:
  match: [{{files: {{c.txt: "x\n"}}}}]
"#
    )
}

#[test]
fn s09_107_b_two_after_edit_runs_at_once_keep_both_rules_told_as_not_enforced() {
    let pack = Pack::new("acme").rule("left", breaks_on(r#"["a.txt", "c.txt"]"#));
    let p = ready(&[pack.rule("right", breaks_on(r#"["b.txt", "c.txt"]"#))]);
    p.file("broken", "").commit("broken");
    let s = p.session();
    s.prompt("write");
    let (a, b) = (s.write("a.txt", "one\n"), s.write("b.txt", "two\n"));
    for (c, rel) in [(&a, "a.txt"), (&b, "b.txt")] {
        s.pre_tool(c);
        p.file(rel, "x\n");
    }
    for r in s.post_tools_at_once(&[(&a, json!({"type": "create"})), (&b, json!({"type": "create"}))]) {
        r.has_context("Forge is not checking these rules now");
    }
    s.batch_end(&[&a, &b]);
    // Both runs' rules are remembered: a run judging neither again changes nothing the agent was told.
    s.write_through("c.txt", "three\n").post.context_lacks("Forge is not checking");
}

#[test]
fn s09_107_c_two_calls_decided_at_once_both_count() {
    // a behaviour refusing the third `make` in a row: two decided at once count as two
    let builds = json!({
        "description": "Several builds in a row.",
        "behaviour": {"count": [{"kind": "build", "limit": 3, "calls": [{"command": {"name": ["make"]}}]}], "decision": "deny"},
        "tests": {"match": [[{"command": "make"}, {"command": "make"}, {"command": "make"}]], "no_match": [[{"command": "ls"}]]},
    });
    let p = ready(&[Pack::new("acme").policy("builds", builds)]);
    let s = p.session();
    let make = |id: &str| json!({"tool_name": "Bash", "tool_input": {"command": "make build"}, "tool_use_id": id});
    for r in s.hooks_at_once(&[("pre-tool", "PreToolUse", make("a")), ("pre-tool", "PreToolUse", make("b"))]) {
        r.not_refused();
    }
    s.pre_tool(&s.bash("make build")).denies("Several builds in a row.");
}

/// A project of `n` files in the proportions of a real one: Python packages (two thirds), their docs, YAML configs
/// and shell scripts, under nested directories; applied and committed.
fn sized_project(n: usize) -> Project {
    let p = Project::new();
    p.file("pyproject.toml", "[project]\nname = \"shop\"\nversion = \"0\"\n");
    // As in a real project, most modules use what they define; one in a hundred has dead code a whole-project tool
    // reports, so the findings grow with the repository at a realistic rate.
    for i in 0..n {
        let (dir, file, text) = match i % 6 {
            0..4 if i % 100 == 0 => (
                format!("shop/p{}/m{}", i / 300, i / 20),
                format!("f{i}.py"),
                format!("def dead{i}() -> int:\n    return 1\n"),
            ),
            0..4 => (
                format!("shop/p{}/m{}", i / 300, i / 20),
                format!("f{i}.py"),
                "def f() -> int:\n    return 1\n\n\nprint(f())\n".to_owned(),
            ),
            4 => (format!("docs/d{}", i / 50), format!("page{i}.md"), "# Page\n\nText.\n".to_owned()),
            _ => (format!("deploy/c{}", i / 50), format!("conf{i}.yml"), "key: value\n".to_owned()),
        };
        p.file(&format!("{dir}/{file}"), &text);
    }
    p.file("shop/__init__.py", "").file("shop/edited.py", "def g() -> int:\n    return 1\n");
    p.commit("init");
    p.apply();
    p.commit("apply");
    p
}

/// Forge's own CPU time (the tools it ran aside) in the post-tool of one edit of `shop/edited.py`: the least of
/// three edits, each after the one before was carried through.
fn post_tool_cpu(p: &Project) -> u64 {
    let log = p.tmp().join("debug.log");
    let s = p.session().env("FORGE_DEBUG", &log.display().to_string());
    s.session_start("startup");
    (0..3)
        .map(|i| {
            let _ = fs::remove_file(&log);
            s.write_through("shop/edited.py", &format!("def g() -> int:\n    return {i}\n"));
            let text = fs::read_to_string(&log).expect("the debug log");
            text.lines()
                .map(|l| serde_json::from_str::<forge_tests::Value>(l).expect("a JSON line"))
                .find(|l| l["forge"][0] == "hook" && l["forge"][1] == "post-tool")
                .and_then(|l| l["cpu_ms"].as_u64())
                .expect("the post-tool's CPU time")
        })
        .min()
        .unwrap_or_default()
}

#[test]
#[cfg(unix)]
fn s09_112_a_hooks_own_work_after_an_edit_does_not_grow_with_the_repository() {
    let (small, large) = (sized_project(500), sized_project(5000));

    let (a, b) = (post_tool_cpu(&small), post_tool_cpu(&large));

    eprintln!("post-tool CPU: {a} ms at 500 files, {b} ms at 5000");
    // Ten times the files: Forge's own work stays within twice as much (listing the files is the only part that may
    // grow, and it is small).
    assert!(b <= 2 * a.max(25), "post-tool CPU: {a} ms at 500 files, {b} ms at 5000");
}

/// A pair: a changed `.py` file outside `tests/` needs a changed file under `tests/`.
const UNTESTED: &str = r#"
description: A change to code comes with a test.
scope:
  files: ['**/*.py', '!**/tests/**']
severity: advice
enforce:
  - files:
      pair:
        changed: {compare: {comments: true}}
        needs: [files: ["**/tests/**"]]
        report: once
      says: "UNTESTED {files}"
tests:
  match: [{files: {app.py: "x = 1\n"}}]
  no_match: [{files: {app.py: "x = 1\n", tests/test_app.py: "def test_x():\n    pass\n"}}]
"#;

#[test]
fn s09_59_c_a_check_across_the_changes_files_waits_for_stop() {
    let p = ready(&[Pack::new("acme").rule("untested", UNTESTED)]);
    p.file("app.py", "x = 1\n").file("tests/test_app.py", "def test_x():\n    assert True\n").commit("init");
    let s = p.session();
    s.prompt("change");
    let edit = s.edit("app.py", "x = 1", "x = 2");
    s.pre_tool(&edit);
    p.file("app.py", "x = 2\n");
    s.post_tool(&edit, json!({}));
    s.batch_end(&[&edit]).context_lacks("UNTESTED");
    let test = s.bash_through("printf '\\n\\ndef test_y():\\n    assert True\\n' >> tests/test_app.py");
    test.batch.context_lacks("UNTESTED");

    s.stop().context_lacks("UNTESTED");
}

#[test]
fn s09_59_d_stop_judges_a_check_across_the_changes_files() {
    let p = ready(&[Pack::new("acme").rule("untested", UNTESTED)]);
    p.file("app.py", "x = 1\n").file("tests/test_app.py", "def test_x():\n    assert True\n").commit("init");
    let s = p.session();
    s.prompt("change");
    s.write_through("app.py", "x = 2\n").batch.context_lacks("UNTESTED");

    let stop = s.stop();

    assert!(
        stop.run.stdout.contains("UNTESTED app.py"),
        "Stop does not report the untested change:\n{}",
        stop.run.stdout
    );
}

#[test]
fn s09_67_b_an_edit_in_a_unit_the_service_has_not_loaded_is_silent() {
    // a service no starter handed the unit (as after it restarted): the next Stop or check loads it, so the edit's
    // type check answers no opinion and leaves no forge-failure note
    let p = forge_tests::fixtures::python_shop(&[("shop.py", "x: int = 1\n")]);
    let mut serve = p.serve(["types"]);
    serve.types_socket();
    let s = p.session();
    p.file("shop.py", "x: int = \"one\"\n");
    let call = s.write("shop.py", "x: int = \"one\"\n");

    let r = s.post_tool_types(&[&call]);
    let failures = p.take_notes_of("forge-failure");
    serve.stop();

    r.no_opinion();
    assert!(failures.is_empty(), "{failures:#?}");
}
