//! 09 "UserPromptSubmit and the turn": 09.32–09.38 (09.40: see the chapter's module).

use std::fs;

use forge_tests::serve::ask_socket;
use forge_tests::{Pack, json};

use super::support::*;

#[test]
fn s09_32_a_delivered_prompt_opens_no_turn() {
    let p = ready(&[todo_pack()]);
    p.file("a.txt", "TODO before any turn\n");
    let s = p.session();
    s.prompt("<task-notification>the build finished</task-notification>").no_opinion();
    s.prompt("<agent-message from=\"helper\">done</agent-message>").no_opinion();
    // No turn: Stop judges every uncommitted change, the file written before included.
    s.stop().blocks(&format!("a.txt:1 {TODO_MSG}"));
}

#[test]
fn s09_33_a_persons_prompt_opens_a_turn_from_a_snapshot() {
    let p = ready(&[todo_pack()]);
    p.file("a.txt", "TODO before the turn\n");
    let s = p.session();
    s.prompt("tidy the readme");
    // The tree is the turn's base: nothing changed in the turn.
    s.stop().no_opinion();
}

#[test]
fn s09_34_a_prompt_during_an_open_turn_continues_it() {
    let p = ready(&[todo_pack()]);
    let s = p.session();
    s.prompt("write the notes");
    p.file("b.txt", "TODO written in the turn\n");
    s.prompt("and keep them short");
    // The base stayed: the file written after the first prompt is the turn's change.
    s.stop().blocks(&format!("b.txt:1 {TODO_MSG}"));
}

#[test]
fn s09_34_b_two_prompts_at_once_are_both_in_the_turns_request() {
    let p = ready(&[Pack::new("acme").policy("deploy", DEPLOY_ASK)]);
    let s = p.session().unattended();
    let prompt = |text: &str| ("prompt", "UserPromptSubmit", json!({"prompt": text}));
    s.hooks_at_once(&[prompt("opening the first request"), prompt("opening the second request")]);
    s.hooks_at_once(&[prompt("then a third request"), prompt("then a fourth request")]);
    s.pre_tool(&s.bash("deploy prod")).denies(REVIEW_NEEDED);
    let rewritten = s.pre_tool(&reviewer_call(&s)).updated_input().expect("rewrite");
    let text = rewritten["prompt"].as_str().unwrap_or_default();
    for want in ["the first request", "the second request", "a third request", "a fourth request"] {
        assert!(text.contains(want), "{want:?} is not in the request: {text}");
    }
}

/// Text past the copy budget of 09.35 (1 MiB) holding no marker.
fn long_text() -> String {
    "a line of a large file\n".repeat(50_000)
}

#[test]
fn s09_35_a_a_large_file_the_turn_leaves_alone_is_not_its_change() {
    let p = ready(&[todo_pack()]);
    p.file("big.txt", &long_text()).commit("big");
    p.file("big.txt", &format!("{}TODO of the person\n", long_text()));
    p.file("new.txt", &format!("{}TODO of the person\n", long_text()));
    let s = p.session();
    s.prompt("write the notes");
    p.file("notes.txt", "fine\n");
    s.stop().no_opinion();
}

#[test]
fn s09_35_b_the_lines_a_large_file_had_before_the_turn_are_not_the_agents() {
    let p = ready(&[Pack::new("acme").rule("hacks", NO_MORE_HACKS)]);
    p.file("big.txt", &format!("{}HACK\n", long_text())).commit("big");
    p.file("big.txt", &format!("{}HACK\nHACK of the person\n", long_text()));
    let s = p.session();
    s.prompt("add a line");
    p.file("big.txt", &format!("{}HACK\nHACK of the person\none more line\n", long_text()));
    s.stop().no_opinion();
    let notes = p.take_note_texts();
    assert!(
        notes.iter().any(|n| n
            == "big.txt: uncommitted at the start of the turn and not copied then (too large, or it could not be read), so what this change added to it is unknown: nothing in it counts as added"),
        "{notes:#?}"
    );
}

#[test]
fn s09_35_e_a_large_file_the_turn_deletes_leaves_no_note_on_what_it_added() {
    let p = ready(&[Pack::new("acme").rule("hacks", NO_MORE_HACKS)]);
    p.file("big.txt", &long_text());
    let s = p.session();
    s.prompt("clean up");
    p.remove("big.txt").file("notes.txt", "fine\n");
    s.stop().no_opinion();
    let notes = p.take_note_texts();
    assert!(!notes.iter().any(|n| n.contains("big.txt")), "{notes:#?}");
}

#[test]
fn s09_35_f_a_file_that_cannot_be_read_is_named_and_the_rest_is_judged() {
    use std::os::unix::fs::PermissionsExt as _;
    let p = ready(&[todo_pack()]);
    p.file("secret.txt", "TODO of the person\n").file("mine.txt", "TODO of the person\n");
    fs::set_permissions(p.path("secret.txt"), fs::Permissions::from_mode(0o000)).expect("chmod");
    let s = p.session();
    s.prompt("write the notes");
    p.file("notes.txt", "TODO\n");
    let stop = s.stop();
    stop.blocks(&format!("notes.txt:1 {TODO_MSG}"));
    stop.context_lacks("mine.txt"); // the person's file: judged only if the turn had no base
    let notes = p.take_note_texts();
    assert_eq!(notes, ["secret.txt: it cannot be read, so it is not judged"]);
}

/// The names of the files the turn's base holds copies of.
fn copied(p: &forge_tests::Project) -> Vec<String> {
    let in_base = |f: &std::path::PathBuf| f.components().any(|c| c.as_os_str() == "bases");
    forge_tests::files::files_below(&p.state_root())
        .into_iter()
        .filter(in_base)
        .filter_map(|f| Some(f.file_name()?.to_string_lossy().into_owned()))
        .collect()
}

/// The directories of copies of the project's sessions.
fn base_dirs(p: &forge_tests::Project) -> Vec<std::path::PathBuf> {
    let mut dirs: Vec<std::path::PathBuf> = forge_tests::files::files_below(&p.state_root())
        .iter()
        .filter_map(|f| f.ancestors().find(|d| d.parent().is_some_and(|b| b.ends_with("bases"))))
        .map(std::path::Path::to_path_buf)
        .collect();
    dirs.sort();
    dirs.dedup();
    dirs
}

#[test]
fn s09_35_c_the_snapshot_leaves_out_ignored_files_and_other_worktrees() {
    let p = ready(&[Pack::new("acme").rule("marker", MARKER)]);
    p.file(".gitignore", "*.log\n").commit("ignore");
    let left_out = |text: &str| {
        p.file("ignored.log", text).file(".claude/worktrees/w/other.txt", text).file(".git/private.txt", text);
    };
    left_out("before");
    p.file("kept.txt", "small\n").file("large.txt", &long_text());
    let s = p.session();
    s.prompt("write");
    assert_eq!(copied(&p), ["kept.txt"]);

    // the tree is the base's: the stop is let through without a run (09.70)
    left_out("after");
    s.stop().no_opinion();
    assert!(!p.rule_state("acme/marker").join("runs").exists(), "a run was made for files the snapshot leaves out");

    p.file("kept.txt", "changed\n");
    s.stop().no_opinion();
    assert!(p.rule_state("acme/marker").join("runs").exists(), "no run was made for a changed file");
}

#[test]
fn s09_35_d_a_submodule_is_no_part_of_the_change_with_a_turn_or_without() {
    // its run is due when the library is in the change, and leaves a mark
    let rule = json!({
        "description": "The library stays.",
        "enforce": [{"run": {"phase": "lint", "whole": {"shell": "date >> {state_dir}/runs"}, "when_changed": ["lib"]}}],
        "scope": {"files": ["a.txt"]},
        "tests": {"match": [{"files": {"a.txt": "x\n"}}]}
    });
    let p = ready(&[Pack::new("acme").rule("library", rule)]);
    let judged = || p.rule_state("acme/library").join("runs").exists();
    let from = forge_tests::Project::new();
    from.file("lib.txt", "one\n").commit("lib");
    let url = from.root().display().to_string();
    p.git(["-c", "protocol.file.allow=always", "submodule", "add", "-q", &url, "lib"]);
    p.commit("lib");
    let move_lib = |text: &str| {
        p.file("lib/lib.txt", text);
        p.git(["-C", "lib", "commit", "-q", "-am", text]);
        p.file("lib/new.txt", text);
    };

    move_lib("two");
    p.session().stop().no_opinion();
    assert!(!judged(), "without a turn, the submodule is in the change");

    let s = p.session().with_id("with-a-turn");
    s.prompt("write the notes");
    move_lib("three");
    p.file("notes.txt", "fine\n");
    s.stop().no_opinion();
    assert!(!judged(), "with a turn, the submodule is in the change");
}

#[test]
fn s09_36_a_snapshot_that_cannot_be_taken_leaves_no_turn_and_a_note() {
    let p = ready(&[todo_pack()]);
    let r = p.with_broken_index(|| p.session().prompt("do something"));
    r.no_opinion();
    p.assert_note("forge-failure");
}

/// A rule whose run says it began, waits for the file `go` in its state directory, then looks for `TODO`.
const WAITS: &str = r#"
description: The run waits.
enforce:
  - run:
      phase: lint
      whole: {shell: "touch {state_dir}/began; while [ ! -f {state_dir}/go ]; do sleep 0.02; done; ! grep -n TODO first.txt /dev/null"}
tests:
  match: [{files: {first.txt: "TODO\n"}}]
"#;

#[test]
fn s09_36_b_opening_a_turn_drops_every_copy_but_its_own_and_those_a_run_reads() {
    let p = ready(&[Pack::new("acme").rule("waits", WAITS)]);
    p.file("first.txt", "of the person\n");
    let s = p.session();
    s.prompt("write the notes");
    s.stop().no_opinion(); // nothing changed: the turn ends without a run
    let judged = base_dirs(&p).remove(0);

    // the agent goes on, woken by a delivered prompt: its stop is judged against the turn that ended
    p.file("first.txt", "of the person\nTODO\n");
    let mut stop = s.hook_running("stop", "Stop", json!({"stop_hook_active": false}));
    let state = p.rule_state("acme/waits");
    stop.wait_for_file(&state.join("began"), 60);
    p.file("second.txt", "of the person\n");
    s.prompt("another request");
    let kept = judged.join("first.txt").is_file();
    fs::write(state.join("go"), "").expect("the run goes on");
    let stop = stop.finish();
    assert!(kept, "the copies the run reads were dropped: {:?}", copied(&p));
    assert!(stop.stdout.contains("first.txt:2"), "{stop:?}");

    // what the run left, and what a snapshot that failed left, go when the next turn opens
    let left = judged.with_file_name("left");
    fs::create_dir_all(&left).and_then(|()| fs::write(left.join("partial.txt"), "x")).expect("a partial snapshot");
    s.stop().no_opinion();
    p.file("third.txt", "of the person\n");
    s.prompt("a third request");
    let dirs = base_dirs(&p);
    assert!(matches!(&dirs[..], [own] if own.join("third.txt").is_file()), "{dirs:?}");
}

#[test]
fn s09_37_opening_a_turn_resets_the_stop_record() {
    let p = ready(&[todo_pack()]);
    let s = p.session();
    s.prompt("first task");
    p.file("a.txt", "TODO 1\n");
    s.stop().blocks("a.txt:1");
    p.file("a.txt", "TODO 2\n");
    s.stop_again().blocks("a.txt:1");
    p.file("a.txt", "TODO 3\n");
    s.stop_again().blocks("a.txt:1");
    p.file("a.txt", "TODO 4\n");
    s.stop_again().no_opinion(); // the stop-blocks budget: let through, the turn ends

    s.prompt("second task");
    p.file("c.txt", "TODO new\n");
    s.stop().blocks("c.txt:1");
}

#[test]
fn s09_38_the_turn_request_keeps_the_first_8000_characters_of_each_prompt() {
    let p = ready(&[Pack::new("acme").policy("deploy", DEPLOY_ASK)]);
    let s = p.session().unattended();
    let prompt = format!("{}TAIL-MARK", "a".repeat(8000));
    s.prompt(&prompt);
    s.prompt("second prompt kept too");
    s.pre_tool(&s.bash("deploy prod")).denies(REVIEW_NEEDED);
    let rewritten = s.pre_tool(&reviewer_call(&s)).updated_input().expect("rewrite");
    let text = rewritten["prompt"].as_str().unwrap_or_default();
    assert!(text.contains(&"a".repeat(8000)), "the prompt's first 8000 characters are not kept");
    assert!(!text.contains("TAIL-MARK"), "more than 8000 characters were kept");
    assert!(text.contains("second prompt kept too"), "the second prompt is not in the request");
}

#[test]
fn s09_39_opening_a_turn_tells_the_type_service_the_files_changed_since_the_last() {
    let p = python_shop(&[("b.py", "from shop import total\n\nx: int = total([1])\n")]);
    let s = p.session();
    s.session_start("startup");
    let mut sock = None;
    assert!(
        wait_until(60, || {
            sock = p.types_socket();
            sock.is_some()
        }),
        "the session started no type service"
    );
    let sock = sock.expect("just seen");
    let errors = |path: &str| {
        let ask = format!(r#"{{"op":"diagnostics","lang":"python","files":[{{"path":"{path}"}}]}}"#);
        ask_socket(&sock, &[&ask]).remove(0)
    };
    s.prompt("look around");
    // the question shows shop.py to the server
    assert_eq!(errors("shop.py")["diagnostics"], json!([]));
    assert_eq!(errors("b.py")["diagnostics"], json!([]));
    s.stop();

    // the person deletes it between two turns
    p.remove("shop.py");
    s.prompt("go on");
    let after = errors("b.py");
    s.session_end("other");

    assert_eq!(after["diagnostics"][0]["code"], "import-not-found", "{after:#}");
}
