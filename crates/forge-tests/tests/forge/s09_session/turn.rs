//! 09 "UserPromptSubmit and the turn": 09.32–09.38 (09.35, 09.39 and 09.40: see the chapter's module).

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

#[test]
fn s09_36_a_snapshot_that_cannot_be_taken_leaves_no_turn_and_a_note() {
    let p = ready(&[todo_pack()]);
    let r = p.with_broken_index(|| p.session().prompt("do something"));
    r.no_opinion();
    p.assert_note("forge-failure");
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
