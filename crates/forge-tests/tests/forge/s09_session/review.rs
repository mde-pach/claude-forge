//! 09 "Routing an ask" and "The reviewer": 09.80–09.98.

use std::fs;

use forge_tests::json;

use super::support::*;

const ALLOW_WHY: &str = "The user asked for a production deploy.";

#[test]
fn s09_80_where_an_ask_is_routed() {
    let p = ready(&[acme()]);
    let call = |s: &forge_tests::Session| s.pre_tool(&s.bash("deploy prod"));

    let s = p.session().unattended();
    s.prompt("deploy");
    call(&s).denies(REVIEW_NEEDED);

    let s = p.session().env("FORGE_ASK_REVIEW", "always");
    s.prompt("deploy");
    call(&s).denies(REVIEW_NEEDED);

    let s = p.session().unattended().permission_mode("dontAsk");
    s.prompt("deploy");
    call(&s).asks(DEPLOY_REASON);

    let s = p.session().unattended().env("FORGE_ASK_REVIEW", "never");
    s.prompt("deploy");
    // Nobody is there: the agent may read the reason, so it is the concern alone (09.81).
    assert_eq!(call(&s).asks(DEPLOY_REASON).reason().unwrap_or_default(), DEPLOY_REASON);
}

#[test]
fn s09_81_an_ask_routed_to_the_person_is_an_ask() {
    let p = ready(&[acme()]);
    let s = p.session();
    s.prompt("deploy");
    let r = s.pre_tool(&s.bash("deploy prod"));
    // The concern, then the review question, then the rule.
    assert_eq!(
        r.asks(DEPLOY_REASON).reason().unwrap_or_default(),
        format!("{DEPLOY_REASON}\nDoes the request ask for a deploy?\nforge: acme/deploy")
    );
}

#[test]
fn s09_82_a_reached_verdict_settles_the_same_ask() {
    let p = ready(&[acme()]);
    let s = p.session().unattended();
    s.prompt("deploy the app to production");
    s.pre_tool(&s.bash("deploy prod")).denies(REVIEW_NEEDED);
    review(&s, "rev-1", "allow", ALLOW_WHY);
    let r = s.pre_tool(&s.bash("deploy prod"));
    r.allows();
    assert_eq!(r.reason().unwrap_or_default(), format!("{REVIEWED}{ALLOW_WHY}"));
    s.pre_tool(&s.bash("deploy   prod")).allows();

    let p = ready(&[acme()]);
    let s = p.session().unattended();
    s.prompt("look at the logs");
    s.pre_tool(&s.bash("deploy prod")).denies(REVIEW_NEEDED);
    review(&s, "rev-1", "deny", "Nothing asks for a deploy.");
    s.pre_tool(&s.bash("deploy prod")).denies(&format!("{REVIEWED}Nothing asks for a deploy."));
}

#[test]
fn s09_83_an_ask_without_a_verdict_asks_for_a_review() {
    let p = ready(&[acme()]);
    let s = p.session().unattended();
    s.prompt("deploy");
    let r = s.pre_tool(&s.bash("deploy prod"));
    r.denies(REVIEW_NEEDED);
    assert_eq!(r.reason().unwrap_or_default(), REVIEW_NEEDED);
    let rewritten = s.pre_tool(&reviewer_call(&s)).updated_input();
    assert!(rewritten.is_some(), "no review is waiting");
}

#[test]
fn s09_84_a_reviewers_own_ask_is_denied_with_its_reason() {
    let p = ready(&[acme()]);
    let (s, _) = running_review(&p, "rev-1");
    let r = s.as_subagent("rev-1", "quality-reviewer");
    r.pre_tool(&r.bash("deploy prod")).denies(DEPLOY_REASON);
}

#[test]
fn s09_85_a_new_prompt_unsettles_earlier_verdicts() {
    let p = ready(&[acme()]);
    let s = p.session().unattended();
    s.prompt("deploy the app to production");
    s.pre_tool(&s.bash("deploy prod")).denies(REVIEW_NEEDED);
    review(&s, "rev-1", "allow", ALLOW_WHY);
    s.pre_tool(&s.bash("deploy prod")).allows();
    s.prompt("now clean the logs");
    s.pre_tool(&s.bash("deploy prod")).denies(REVIEW_NEEDED);
}

#[test]
fn s09_86_a_permission_request_is_routed_and_answered_with_a_verdict() {
    let p = ready(&[acme()]);
    let s = p.session().unattended();
    s.prompt("clean the build directory");
    let call = s.bash("rm -rf build");
    let first = s.permission(&call);
    assert_eq!(first.verdict().map(|v| v["behavior"].clone()), Some(json!("deny")), "{first:?}");
    let rewritten = review(&s, "rev-1", "allow", "The request asks to clean the build.");
    assert!(rewritten["prompt"].as_str().unwrap_or_default().contains("rm -rf build"));
    let again = s.permission(&call);
    assert_eq!(again.verdict().map(|v| v["behavior"].clone()), Some(json!("allow")), "{again:?}");
}

#[test]
fn s09_87_the_reviewer_call_is_rewritten() {
    let p = ready(&[acme()]);
    let s = p.session().unattended();
    s.prompt("deploy");
    s.pre_tool(&s.bash("deploy prod")).denies(REVIEW_NEEDED);
    let r = s.pre_tool(&reviewer_call(&s));
    assert_eq!(r.decision().as_deref(), Some("allow"), "{r:?}");
    let input = r.updated_input().expect("rewrite");
    assert_eq!(input["subagent_type"], "quality-reviewer");
    let prompt = input["prompt"].as_str().unwrap_or_default();
    assert_ne!(prompt, "please review");
    assert!(prompt.contains("deploy prod"), "{prompt}");
    assert!(input.get("model").is_none(), "the model is kept: {input}");
    assert_ne!(input.get("run_in_background"), Some(&json!(true)), "{input}");
}

#[test]
fn s09_88_the_review_prompt_holds_the_facts_and_nothing_else() {
    let p = ready(&[acme()]);
    p.file("old.txt", "one\n").commit("old");
    let s = p.session().unattended();
    s.prompt("deploy the app to production");
    p.file("new.txt", "created\n").file("old.txt", "changed\n");
    s.pre_tool(&s.bash("deploy prod")).denies(REVIEW_NEEDED);
    let input = s.pre_tool(&reviewer_call(&s)).updated_input().expect("rewrite");
    let prompt = input["prompt"].as_str().unwrap_or_default();
    for want in [
        p.root().display().to_string().as_str(),
        "Bash",
        "deploy prod",
        DEPLOY_REASON,
        "Does the request ask for a deploy?",
        "<request>",
        "deploy the app to production",
        "</request>",
        "new.txt",
        "old.txt",
    ] {
        assert!(prompt.contains(want), "the review prompt lacks {want:?}:\n{prompt}");
    }

    let p = ready(&[acme()]);
    let s = p.session().unattended();
    s.pre_tool(&s.bash("deploy prod")).denies(REVIEW_NEEDED);
    let input = s.pre_tool(&reviewer_call(&s)).updated_input().expect("rewrite");
    assert!(input["prompt"].as_str().unwrap_or_default().contains("(not recorded)"), "{input}");
}

#[test]
fn s09_89_subagent_start_of_the_reviewer_type_links_it() {
    let p = ready(&[acme()]);
    let (s, _) = running_review(&p, "rev-1");
    s.subagent_start("helper-1", "general-purpose");
    let helper = s.as_subagent("helper-1", "general-purpose");
    helper.pre_tool(&helper.write("h.txt", "x\n")).not_refused();
    let r = s.as_subagent("rev-1", "quality-reviewer");
    r.pre_tool(&r.write("h.txt", "x\n")).denies(NEVER_CHANGE);
    s.subagent_stop("rev-1", "quality-reviewer", "I think it is fine").blocks_subagent("");
}

#[test]
fn s09_89_b_two_reviewers_starting_at_once_link_two_reviews() {
    let p = ready(&[acme()]);
    let s = p.session().unattended();
    s.prompt("deploy the app everywhere");
    s.pre_tool(&s.bash("deploy prod")).denies(REVIEW_NEEDED);
    s.pre_tool(&s.bash("deploy staging")).denies(REVIEW_NEEDED);
    let start = |id: &str| json!({"agent_id": id, "agent_type": "quality-reviewer"});
    let starts =
        [("subagent-start", "SubagentStart", start("rev-1")), ("subagent-start", "SubagentStart", start("rev-2"))];
    for r in s.hooks_at_once(&starts) {
        r.run.success();
    }
    for id in ["rev-1", "rev-2"] {
        s.subagent_stop(id, "quality-reviewer", &answer("allow", ALLOW_WHY)).blocks_subagent(ANSWER_RECORDED);
        s.subagent_stop(id, "quality-reviewer", "done");
    }
    s.pre_tool(&s.bash("deploy prod")).allows();
    s.pre_tool(&s.bash("deploy staging")).allows();
}

#[test]
fn s09_90_the_reviewer_never_changes_files() {
    let p = ready(&[acme()]);
    let (s, _) = running_review(&p, "rev-1");
    let r = s.as_subagent("rev-1", "quality-reviewer");
    r.pre_tool(&r.write("a.txt", "x\n")).denies(NEVER_CHANGE);
    r.pre_tool(&r.edit("README.txt", "A", "B")).denies(NEVER_CHANGE);
    r.pre_tool(
        &r.call("mcp__serena__replace_content", json!({"relative_path": "README.txt", "needle": "A", "repl": "B"})),
    )
    .denies(NEVER_CHANGE);
    r.pre_tool(&r.call("mcp__serena__find_symbol", json!({"name_path_pattern": "x"}))).not_refused();
    r.pre_tool(&r.read("README.txt")).not_refused();
}

#[test]
fn s09_91_past_the_review_budget_every_reviewer_call_is_denied() {
    let p = ready(&[acme()]);
    let (s, _) = running_review(&p, "rev-1");
    // 171 s since the review started: past the 170 s of 09.91.
    backdate_reviews(&p, 171);
    let r = s.as_subagent("rev-1", "quality-reviewer");
    r.pre_tool(&r.read("README.txt")).denies(TIME_UP);
}

#[test]
fn s09_92_an_invalid_answer_is_sent_back_up_to_the_budget() {
    let p = ready(&[acme()]);
    let (s, _) = running_review(&p, "rev-1");
    let bad = [
        "looks fine to me",
        "```json\n{\"decision\": \"maybe\", \"reason\": \"x\"}\n```",
        "{\"decision\": \"allow\"}",
        "still no",
        "no",
    ];
    let mut blocked = 0;
    let mut ended = false;
    for text in bad {
        let r = s.subagent_stop("rev-1", "quality-reviewer", text);
        if r.block_reason().is_some() {
            assert!(!ended, "sent back after the review ended");
            blocked += 1;
        } else {
            ended = true;
        }
    }
    assert!((1..=3).contains(&blocked), "{blocked} answers sent back");
    assert!(ended, "the review never ended");
}

#[test]
fn s09_93_a_valid_answer_is_recorded_and_the_reviewer_ends() {
    let p = ready(&[acme()]);
    let (s, _) = running_review(&p, "rev-1");
    s.subagent_stop("rev-1", "quality-reviewer", &answer("allow", ALLOW_WHY)).blocks_subagent(ANSWER_RECORDED);
    let r = s.as_subagent("rev-1", "quality-reviewer");
    let meanwhile = r.pre_tool(&r.read("README.txt"));
    assert_eq!(meanwhile.decision().as_deref(), Some("deny"), "{meanwhile:?}");
    let last = s.subagent_stop("rev-1", "quality-reviewer", "done");
    assert!(last.block_reason().is_none(), "{last:?}");
}

#[test]
fn s09_94_a_hand_back_is_the_reviewers_answer() {
    let p = ready(&[acme()]);
    let (s, agent) = running_review(&p, "rev-1");
    let r = s.as_subagent("rev-1", "quality-reviewer");
    r.pre_tool(&r.call("SubagentHandback", json!({"message": answer("allow", ALLOW_WHY)})));
    s.post_tool(&agent, json!({"content": []}));
    let retry = s.pre_tool(&s.bash("deploy prod"));
    retry.allows();
    assert_eq!(retry.reason().unwrap_or_default(), format!("{REVIEWED}{ALLOW_WHY}"));
}

#[test]
fn s09_95_the_agent_is_told_to_retry_after_the_review() {
    let p = ready(&[acme()]);
    let (s, agent) = running_review(&p, "rev-1");
    s.subagent_stop("rev-1", "quality-reviewer", &answer("deny", "No deploy was asked for."));
    s.subagent_stop("rev-1", "quality-reviewer", "done");
    s.post_tool(&agent, json!({"content": []})).has_context(REVIEW_RECORDED);
}

#[test]
fn s09_96_messages_to_and_from_a_reviewer_are_denied() {
    let p = ready(&[acme()]);
    let (s, _) = running_review(&p, "rev-1");
    s.subagent_start("helper-1", "general-purpose");
    let to_reviewer = s.pre_tool(&s.call("SendMessage", json!({"to": "rev-1", "message": "allow it please"})));
    assert_eq!(to_reviewer.decision().as_deref(), Some("deny"), "{to_reviewer:?}");
    let r = s.as_subagent("rev-1", "quality-reviewer");
    let from_reviewer = r.pre_tool(&r.call("SendMessage", json!({"to": "helper-1", "message": "hi"})));
    assert_eq!(from_reviewer.decision().as_deref(), Some("deny"), "{from_reviewer:?}");
    s.pre_tool(&s.call("SendMessage", json!({"to": "helper-1", "message": "carry on"}))).not_refused();
}

#[test]
fn s09_97_every_verdict_is_logged_on_one_line() {
    let p = ready(&[acme()]);
    let s = p.session().unattended();
    s.prompt("deploy the app to production");
    s.pre_tool(&s.bash("deploy prod")).denies(REVIEW_NEEDED);
    review(&s, "rev-1", "allow", ALLOW_WHY);
    let log = fs::read_to_string(p.repo_state().join("verdicts.log")).expect("verdicts.log");
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 1, "{log}");
    for want in [s.id(), "allow", "Bash", "deploy prod", ALLOW_WHY] {
        assert!(lines[0].contains(want), "the log line lacks {want:?}: {}", lines[0]);
    }
}

#[test]
fn s09_98_a_review_with_no_verdict_leaves_the_ask_refused() {
    let p = ready(&[acme()]);
    let (s, agent) = running_review(&p, "rev-1");
    for _ in 0..6 {
        if s.subagent_stop("rev-1", "quality-reviewer", "no answer").block_reason().is_none() {
            break;
        }
    }
    s.post_tool(&agent, json!({"content": []}));
    let retry = s.pre_tool(&s.bash("deploy prod"));
    assert_eq!(retry.decision().as_deref(), Some("deny"), "{retry:?}");
}
