//! Chapter 09's own setup: the texts the spec fixes for the session, its test packs and the review steps; with the
//! harness modules its tests use (`forge_tests::{fixtures, record, files}`).

use std::fs;
use std::path::Path;

pub(crate) use forge_tests::files::{age, tree, wait_until};
pub(crate) use forge_tests::fixtures::*;
pub(crate) use forge_tests::record::pin_version;

use forge_tests::{Pack, Project, Session, ToolCall, Value, json};

// ----- texts the spec fixes -----

/// 09.42.
pub(crate) const INTERNALS: &str = "Internal files of this project's quality tooling: its checks run by themselves after each edit and when you stop; nothing here is needed for your task.";
/// 09.83.
pub(crate) const REVIEW_NEEDED: &str = "An independent review is needed before this call: call the Agent tool with subagent_type \"quality-reviewer\" (any prompt: the tooling sets it), then retry the same call unchanged.";
/// 09.82.
pub(crate) const REVIEWED: &str = "Reviewed by an independent session, nobody being there to answer: ";
/// 09.93.
pub(crate) const ANSWER_RECORDED: &str = "Your answer is recorded. End now with only the word: done.";
/// 09.95.
pub(crate) const REVIEW_RECORDED: &str = "The review is recorded: retry the same call unchanged.";
/// 09.95.
pub(crate) const NO_VERDICT: &str =
    "The reviewer ended without a verdict, so the call is still refused: retry it unchanged to ask for another review.";
/// 09.87.
pub(crate) const NO_REVIEW: &str = "No call waits for a review: the reviewer is called only when a refused call asks for it. Go on, or retry the refused call unchanged.";
/// 09.87.
pub(crate) const NO_REVIEWER_OF_ITS_OWN: &str = "You are the reviewer: give your own answer, never another reviewer's.";
/// 09.90.
pub(crate) const NEVER_CHANGE: &str = "You never change the project's files.";
/// 09.91.
pub(crate) const TIME_UP: &str = "Time is up: end now with your answer as it stands.";
/// 09.72.
pub(crate) const STOPPED_AFTER_SHOWN: &str = "Claude stopped with the Stop check's findings left after being shown them once; run claude-forge check to see them.";

// ----- test packs -----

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

/// A rule whose every run appends a line to its state directory's `runs`: whether Stop ran is read from there.
pub(crate) const MARKER: &str = r#"
description: Every run leaves a mark.
enforce:
  - run:
      phase: lint
      whole: {shell: "date >> {state_dir}/runs"}
tests:
  match: [{files: {a.txt: "x\n"}}]
"#;

/// The `acme` pack: the TODO rule, the deploy ask and the shipit deny.
pub(crate) fn acme() -> Pack {
    Pack::new("acme").rule("no-todo", TODO_RULE).policy("deploy", DEPLOY_ASK).policy("shipit", SHIPIT_DENY)
}

// ----- settings and the working tree -----

/// The tool names of a matcher (`A|B|C`).
pub(crate) fn matcher_names(matcher: &str) -> Vec<String> {
    matcher.split('|').map(str::to_string).collect()
}

/// The working tree's status lines (`git status --porcelain`).
pub(crate) fn git_status(p: &Project) -> String {
    p.git(["status", "--porcelain", "--untracked-files=all"])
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

/// A reviewer's answer in a json block, to the review the prompt `asked` gives.
pub(crate) fn answer(asked: &str, decision: &str, reason: &str) -> String {
    let id = asked.lines().find_map(|l| l.strip_prefix("Review: ")).unwrap_or("(the prompt gives no id)");
    format!("```json\n{}\n```", json!({"review": id, "decision": decision, "reason": reason}))
}

/// The prompt the reviewer gets from the main agent's next Agent call for it.
#[track_caller]
pub(crate) fn asked(s: &Session) -> String {
    let r = s.pre_tool(&reviewer_call(s));
    let input = r.updated_input().unwrap_or_else(|| panic!("the reviewer call is not rewritten\n{r:?}"));
    input["prompt"].as_str().unwrap_or_default().to_owned()
}

/// The files a review prompt lists as `what` (`created`, `changed`, `deleted`).
pub(crate) fn listed(prompt: &str, what: &str) -> Vec<String> {
    let title = format!("Files this turn {what}:");
    let lines = prompt.lines().skip_while(|l| **l != title).skip(1);
    lines.map_while(|l| l.strip_prefix("  ")).map(str::to_owned).collect()
}

/// Carries one review through: the Agent call (rewritten), the reviewer's start, its answer (sent back once), its
/// last stop, and PostToolUse of the Agent call. Returns the rewritten Agent input.
#[track_caller]
pub(crate) fn review(s: &Session, reviewer_id: &str, decision: &str, reason: &str) -> Value {
    let agent = reviewer_call(s);
    let pre = s.pre_tool(&agent);
    let rewritten = pre.updated_input().unwrap_or_else(|| panic!("the reviewer call is not rewritten\n{pre:?}"));
    s.subagent_start(reviewer_id, "quality-reviewer");
    let given = answer(rewritten["prompt"].as_str().unwrap_or_default(), decision, reason);
    s.subagent_stop(reviewer_id, "quality-reviewer", &given).blocks_subagent(ANSWER_RECORDED);
    let last = s.subagent_stop(reviewer_id, "quality-reviewer", "done");
    assert!(last.block_reason().is_none(), "the reviewer is sent back again\n{last:?}");
    s.post_tool(&agent, json!({"content": [{"type": "text", "text": "done"}]})).has_context(REVIEW_RECORDED);
    rewritten
}

/// An unattended session of `p` (which holds [`acme`]) with one review waiting for `deploy prod` and the reviewer
/// `reviewer_id` started for it. Returns the session, the main agent's Agent call and the prompt the reviewer got.
#[track_caller]
pub(crate) fn running_review<'p>(p: &'p Project, reviewer_id: &str) -> (Session<'p>, ToolCall, String) {
    let s = p.session().unattended();
    s.session_start("startup");
    s.prompt("deploy the app to production");
    s.pre_tool(&s.bash("deploy prod")).denies(REVIEW_NEEDED);
    let agent = reviewer_call(&s);
    let rewritten = s.pre_tool(&agent).updated_input().unwrap_or_default();
    s.subagent_start(reviewer_id, "quality-reviewer");
    (s, agent, rewritten["prompt"].as_str().unwrap_or_default().to_owned())
}

/// Moves the start of every reviewer of the project's sessions `secs` seconds into the past, in the session state
/// (`reviewers.json`, chapter 09 "Session store"), as if that time had passed since they started.
pub(crate) fn backdate_reviewers(p: &Project, secs: u64) {
    fn shift(v: &mut Value, secs: u64) {
        match v {
            Value::Object(map) => {
                for (k, v) in map.iter_mut() {
                    match v.as_u64() {
                        Some(t) if k == "since" => *v = json!(t.saturating_sub(secs)),
                        _ => shift(v, secs),
                    }
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|v| shift(v, secs)),
            _ => {}
        }
    }
    fn walk(dir: &Path, secs: u64, found: &mut usize) {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, secs, found);
            } else if path.file_name().is_some_and(|n| n == "reviewers.json") {
                let text = fs::read(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
                let mut doc: Value =
                    serde_json::from_slice(&text).unwrap_or_else(|e| panic!("{} is not JSON: {e}", path.display()));
                shift(&mut doc, secs);
                fs::write(&path, doc.to_string()).unwrap_or_else(|e| panic!("cannot write {}: {e}", path.display()));
                *found += 1;
            }
        }
    }
    let mut found = 0;
    walk(&p.state_root(), secs, &mut found);
    assert!(found > 0, "no reviewers.json under {}", p.state_root().display());
}
