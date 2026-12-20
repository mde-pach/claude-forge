//! 09 "Stop": 09.69–09.79.

use std::fs;

use forge_tests::{Pack, Project};

use super::support::*;

/// A rule whose every run appends a line to its state directory's `runs`: whether Stop ran is read from there.
const MARKER: &str = r#"
description: Every run leaves a mark.
enforce:
  - run:
      phase: lint
      whole: {shell: "date >> {state_dir}/runs"}
tests:
  match: [{files: {a.txt: "x\n"}}]
"#;

fn marked() -> Pack {
    Pack::new("acme").rule("no-todo", TODO_RULE).rule("notes", NOTE_RULE).rule("marker", MARKER)
}

/// How many runs the marker rule saw.
fn runs(p: &Project) -> usize {
    fs::read_to_string(p.rule_state("acme/marker").join("runs")).map(|t| t.lines().count()).unwrap_or(0)
}

#[test]
fn s09_69_a_fresh_stop_resets_the_block_count() {
    let p = ready(&[marked()]);
    let s = p.session();
    s.prompt("write");
    p.file("a.txt", "TODO 1\n");
    s.stop().blocks("a.txt:1");
    p.file("a.txt", "TODO 2\n");
    s.stop_again().blocks("a.txt:1");
    p.file("a.txt", "TODO 3\n");
    s.stop().blocks("a.txt:1"); // not a continuation: the count restarts at 1
    p.file("a.txt", "TODO 4\n");
    s.stop_again().blocks("a.txt:1");
    p.file("a.txt", "TODO 5\n");
    s.stop_again().blocks("a.txt:1");
}

#[test]
fn s09_70_an_unchanged_tree_stops_without_a_run() {
    let p = ready(&[marked()]);
    p.file("a.txt", "TODO from before\n");
    let s = p.session();
    s.prompt("look around");
    s.stop().no_opinion();
    assert_eq!(runs(&p), 0, "Stop ran on the turn's base");
}

#[test]
fn s09_71_a_tree_that_passed_stops_without_a_run() {
    let p = ready(&[marked()]);
    let s = p.session();
    s.prompt("write");
    p.file("b.txt", "fine\n");
    s.stop().no_opinion();
    let after_first = runs(&p);
    assert!(after_first >= 1, "the first stop did not run");
    s.stop().no_opinion();
    assert_eq!(runs(&p), after_first, "the passed tree was run again");
}

#[test]
fn s09_72_a_failed_tree_shown_once_is_let_through_with_a_note() {
    let p = ready(&[marked()]);
    let s = p.session();
    s.prompt("write");
    p.file("a.txt", "TODO\n");
    s.stop().blocks("a.txt:1");
    s.stop_again().no_opinion();
    assert!(p.take_note_texts().iter().any(|t| t == STOPPED_AFTER_SHOWN), "no note: {STOPPED_AFTER_SHOWN}");
}

#[test]
fn s09_73_the_stop_blocks_budget_lets_the_stop_through() {
    let p = ready(&[marked()]);
    let s = p.session();
    s.prompt("write");
    for i in 1..=3 {
        p.file("a.txt", &format!("TODO {i}\n"));
        let r = if i == 1 { s.stop() } else { s.stop_again() };
        r.blocks("a.txt:1");
    }
    p.file("a.txt", "TODO 4\n");
    s.stop_again().no_opinion();
    let want = "The Stop check failed 3 times in one turn, so Claude was let stop with the failures left; run claude-forge check to see them.";
    assert!(p.take_note_texts().iter().any(|t| t == want), "no note: {want}");
}

#[test]
fn s09_74_errors_block_advice_blocks_once_clean_passes() {
    let p = ready(&[marked()]);
    let s = p.session();
    s.prompt("write");
    p.file("a.txt", "TODO\n").file("b.txt", "NOTE\n");
    let r = s.stop();
    r.blocks(&format!("a.txt:1 {TODO_MSG}"));
    r.blocks(&format!("b.txt:1 Advice: {NOTE_MSG}"));
    let text = r.context().unwrap_or_default();
    assert!(
        text.find("a.txt:1").unwrap_or(usize::MAX) < text.find("b.txt:1").unwrap_or(0),
        "errors not first:\n{text}"
    );

    // The advice was given with the errors: advice is given once per turn (08.6), so the advice-only tree passes.
    p.file("a.txt", "done\n");
    s.stop_again().no_opinion();

    // Advice only: it blocks once, then the same tree is let through.
    s.prompt("next");
    p.file("d.txt", "NOTE\n");
    s.stop().blocks(&format!("d.txt:1 Advice: {NOTE_MSG}"));
    s.stop_again().no_opinion();

    // Anything else is let through.
    s.prompt("last");
    p.file("c.txt", "fine\n");
    s.stop().no_opinion();
}

#[test]
fn s09_75_a_run_that_fails_lets_the_stop_through_with_a_note() {
    let p = ready(&[marked()]);
    let s = p.session();
    s.prompt("write");
    p.file("a.txt", "TODO\n");
    let r = p.with_broken_index(|| s.stop());
    r.no_opinion();
    p.assert_note("forge-failure");
}

#[test]
fn s09_76_a_blocked_stop_keeps_the_turn_a_passed_one_ends_it() {
    let p = ready(&[marked()]);
    let s = p.session();
    s.prompt("write");
    p.file("a.txt", "TODO\n");
    s.stop().blocks("a.txt:1");
    // Still open: a prompt continues it, so a file written now is part of its change.
    p.file("c.txt", "TODO too\n");
    s.prompt("also this");
    p.file("a.txt", "done\n");
    s.stop_again().blocks("c.txt:1");
    p.file("c.txt", "done\n");
    s.stop_again().no_opinion();
    // Ended: the next prompt opens a turn whose base holds what is there now.
    p.file("d.txt", "TODO written between turns\n");
    s.prompt("next task");
    s.stop().no_opinion();
}

#[test]
fn s09_77_without_a_turn_snapshot_stop_runs_on_every_uncommitted_change() {
    let p = ready(&[marked()]);
    p.file("a.txt", "TODO\n");
    p.session().stop().blocks(&format!("a.txt:1 {TODO_MSG}"));
}

#[test]
fn s09_78_stop_never_judges_files_outside_the_repository() {
    let p = ready(&[marked()]);
    let s = p.session();
    s.prompt("write elsewhere");
    let outside = p.home().join("out.txt");
    s.write_through(&outside.display().to_string(), "TODO\n");
    s.stop().context_lacks("out.txt");
}

#[test]
fn s09_79_a_commit_made_in_the_turn_is_part_of_its_change() {
    let p = ready(&[marked()]);
    let s = p.session();
    s.prompt("write and commit");
    p.file("a.txt", "TODO\n").commit("add a");
    s.stop().blocks(&format!("a.txt:1 {TODO_MSG}"));
}

#[test]
fn s09_29_b_stop_loads_every_type_unit_so_a_members_where_question_is_answered() {
    // two projects side by side, each a unit of its own; the service runs with neither loaded, as after it idled
    // or crashed and a starter restarted it: Stop launches the starter, which loads every type unit of the plan
    let p = Project::new();
    p.pack(&Pack::new("t").rule(
        "no-str-upper",
        forge_tests::json!({
            "description": "No upper() on strings.",
            "scope": {"language": "python"},
            "enforce": [{"ast-grep": {"rule": {"pattern": "$S.upper()"}, "where": {"S": {"type": {"name": "str"}}}}}],
            "tests": {"match": [{"files": {"app.py": "x = 'a'.upper()\n"}}], "no_match": [{"files": {"app.py": "x = 1\n"}}]}
        }),
    ));
    for unit in ["a", "b"] {
        p.file(&format!("{unit}/pyproject.toml"), &format!("[project]\nname = \"{unit}\"\nversion = \"0\"\n"));
        p.file(&format!("{unit}/app.py"), "x = 1\n");
    }
    p.commit("init");
    p.apply();
    p.commit("apply");
    let mut serve = p.serve(["types"]);
    serve.types_socket();
    let s = p.session();
    s.prompt("upper-case b");
    p.file("b/app.py", "x = 'b'.upper()\n");

    let r = s.stop();
    s.session_end("other");
    serve.stop();

    r.blocks("No upper() on strings");
}
