//! The policy file (04.87–04.93, 04.133).

use forge_tests::fixtures::{guard, ready};
use forge_tests::{LoadIssues, Pack, Project, json};

use super::here_and_other;

#[test]
fn s04_87_a_policy_refuses_asks_or_bounds_the_sandbox() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme").policy("no-deploy", guard("No deploys from a session.", "deny", "deploy", "deploy prod")),
    );
    p.explain("acme/no-deploy");

    let p = Project::new();
    p.pack(&Pack::new("acme").policy("empty", json!({"description": "Nothing at all."})));
    p.assert_refused("acme/policies/empty.yaml", "a policy holds deny, ask or sandbox");
}

#[test]
fn s04_88_a_policy_is_active_where_its_pack_and_when_hold_and_is_decided_as_a_rule() {
    let policy = json!({
        "description": "Production is deployed by the release pipeline.",
        "when": {"files": ["deploy.cfg"]},
        "deny": "deploy",
        "tests": {"match": ["deploy"], "no_match": ["true"]},
    });

    let p = ready(&[Pack::new("acme").policy("no-deploy", policy.clone())]);
    let s = p.session();
    s.pre_tool(&s.bash("deploy")).not_refused();

    let p = Project::new();
    p.pack(&Pack::new("acme").policy("no-deploy", policy.clone()));
    p.file("deploy.cfg", "x\n").commit("init");
    p.apply();
    let s = p.session();
    s.pre_tool(&s.bash("deploy")).denies("release pipeline");

    let p = Project::new();
    p.pack(&Pack::new("acme").policy("no-deploy", policy));
    p.file("deploy.cfg", "x\n");
    p.forge_yaml(json!({"decisions": {"acme/no-deploy": {"off": "we deploy by hand"}}}));
    p.commit("init");
    p.apply();
    let s = p.session();
    s.pre_tool(&s.bash("deploy")).not_refused();
}

#[test]
fn s04_90_deny_wins_over_ask_and_the_reason_is_the_first_policy_in_id_order() {
    let p = ready(&[Pack::new("acme")
        .policy("a-ask", guard("Deploys need the person's yes.", "ask", "deploy", "deploy prod"))
        .policy("b-deny", guard("Deploys go through the pipeline.", "deny", "deploy", "deploy prod"))
        .policy("c-deny", guard("Deploys are frozen this week.", "deny", "deploy", "deploy prod"))
        .policy("d-ask", guard("Releases need the person's yes.", "ask", "release", "release v1"))]);
    let s = p.session();

    let deploy = s.pre_tool(&s.bash("deploy prod"));
    deploy.denies("Deploys go through the pipeline.");
    deploy.run.stdout_lacks("frozen");
    s.pre_tool(&s.bash("release v1")).asks("Releases need the person's yes.");
}

#[test]
fn s04_91_the_reason_is_the_description_with_the_decider_detail() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .policy("described", guard("Releases are cut by the pipeline.", "deny", "release", "release v1"))
            .policy(
                "discard",
                json!({
                    "description": "Uncommitted work from before the task is never discarded.",
                    "deny": {"run": "forge/pre-turn-changes", "commands": "git restore"},
                    "tests": {"match": ["git restore a.txt"], "no_match": ["true"]},
                }),
            ),
    );
    p.file("a.txt", "one\n").commit("init");
    p.apply();
    p.file("a.txt", "the person's work\n");
    let s = p.session();
    s.prompt("tidy up the docs");

    let r = s.pre_tool(&s.bash("release v1"));
    assert_eq!(r.reason().as_deref(), Some("Releases are cut by the pipeline."), "{r:?}");
    let r = s.pre_tool(&s.bash("git restore a.txt"));
    r.denies("Uncommitted work from before the task is never discarded. Here: ");
    let reason = r.reason().unwrap_or_default();
    assert!(reason.contains("a.txt") && reason.ends_with('.'), "{r:?}");
    assert!(!reason.contains("acme/") && !reason.to_lowercase().contains("forge"), "{r:?}");
}

#[test]
fn s04_92_review_needs_an_ask_and_goes_to_the_reviewer() {
    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "deny-review",
        json!({
            "description": "No deploys.",
            "review": "Is this deploy what the user asked for?",
            "deny": "deploy",
            "tests": {"match": ["deploy"], "no_match": ["true"]},
        }),
    ));
    p.assert_refused_at("acme/policies/deny-review.yaml", "/review");

    let p = ready(&[Pack::new("acme").policy(
        "ask-review",
        json!({
            "description": "Deploys need a yes.",
            "review": "Is this deploy what the user asked for?",
            "ask": "deploy",
            "tests": {"match": ["deploy"], "no_match": ["true"]},
        }),
    )]);
    let s = p.session().unattended();
    s.prompt("deploy the app");
    s.pre_tool(&s.bash("deploy prod")).denies("An independent review is needed before this call");
    let agent =
        s.call("Agent", json!({"subagent_type": "quality-reviewer", "description": "Review", "prompt": "review it"}));
    let r = s.pre_tool(&agent);
    let prompt = r.updated_input().unwrap_or_default()["prompt"].as_str().unwrap_or_default().to_string();
    assert!(prompt.contains("Is this deploy what the user asked for?"), "{r:?}");
}

#[test]
fn s04_93_the_note_of_this_machine_is_said_by_apply_and_status() {
    let (here, other) = here_and_other();
    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "sandbox",
        json!({
            "description": "Bash runs in the sandbox.",
            "sandbox": [{"key": "enabled", "value": true}],
            "note": {
                here: "The sandbox here cannot reach the local test database.",
                other: "The sandbox there needs a helper installed.",
            },
        }),
    ));
    p.file("app.txt", "x\n").commit("init");

    let apply = p.forge(["apply", "--yes"]);
    apply.success();
    apply.stderr_has("forge: note: ").stderr_has("cannot reach the local test database").stderr_lacks("needs a helper");
    let status = p.status_text();
    assert!(status.contains("cannot reach the local test database"), "{status}");
    assert!(!status.contains("needs a helper"), "{status}");
}
