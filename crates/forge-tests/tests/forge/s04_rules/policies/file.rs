//! The policy file (04.87–04.93).

use forge_tests::{Pack, Project, json};

use super::{applied, guard};
use crate::s02_packs::support::{assert_rejected, explain, status_text};

#[test]
fn s04_87_a_policy_holds_a_decision_kind_or_a_behaviour_alone() {
    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "no-deploy",
        guard("No deploys from a session.", "deny", json!({"name": ["deploy"]})),
    ));
    explain(&p, "acme/no-deploy");

    let p = Project::new();
    p.pack(&Pack::new("acme").policy("empty", json!({"description": "Nothing at all."})));
    assert_rejected(&p, "acme/policies/empty.yaml", "");

    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "mixed",
        json!({
            "description": "A behaviour with a guard beside it.",
            "behaviour": {"decision": "deny", "decides": [{"command": {"name": ["make"]}}]},
            "guards": [{"decision": "deny", "command": {"name": ["deploy"]}}],
            "tests": {"match": ["deploy"], "no_match": ["true"]},
        }),
    ));
    assert_rejected(&p, "acme/policies/mixed.yaml", "");
}

#[test]
fn s04_88_a_policy_is_active_where_its_pack_and_when_hold_and_is_decided_as_a_rule() {
    let policy = json!({
        "description": "Production is deployed by the release pipeline.",
        "when": {"files": ["deploy.cfg"]},
        "guards": [{"decision": "deny", "command": {"name": ["deploy"]}}],
        "tests": {"match": ["deploy"], "no_match": ["true"]},
    });

    let p = Project::new();
    p.pack(&Pack::new("acme").policy("no-deploy", policy.clone()));
    p.file("app.txt", "x\n").commit("init");
    applied(&p);
    let s = p.session();
    s.pre_tool(&s.bash("deploy")).not_refused();

    let p = Project::new();
    p.pack(&Pack::new("acme").policy("no-deploy", policy.clone()));
    p.file("deploy.cfg", "x\n").commit("init");
    applied(&p);
    let s = p.session();
    s.pre_tool(&s.bash("deploy")).denies("release pipeline");

    let p = Project::new();
    p.pack(&Pack::new("acme").policy("no-deploy", policy));
    p.file("deploy.cfg", "x\n");
    p.forge_yaml(json!({"decisions": {"acme/no-deploy": {"off": "we deploy by hand"}}}));
    p.commit("init");
    applied(&p);
    let s = p.session();
    s.pre_tool(&s.bash("deploy")).not_refused();
}

#[test]
fn s04_89_a_user_level_policy_applies_in_every_directory() {
    // The bundled `safety` pack is user level; its chmod-777 policy denies world-writable permissions.
    let p = Project::without_git();
    p.forge(["apply", "--user", "--yes"]).success();
    let s = p.session().user_level();
    s.pre_tool(&s.bash("chmod 777 uploads")).denies("world-writable");

    // The project-level hook outside a project judges no policy.
    let s = p.session();
    s.pre_tool(&s.bash("chmod 777 uploads")).no_opinion();
}

#[test]
fn s04_90_deny_wins_over_ask_and_the_reason_is_the_first_policy_in_id_order() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .policy("a-ask", guard("Deploys need the person's yes.", "ask", json!({"name": ["deploy"]})))
            .policy("b-deny", guard("Deploys go through the pipeline.", "deny", json!({"name": ["deploy"]})))
            .policy("c-deny", guard("Deploys are frozen this week.", "deny", json!({"name": ["deploy"]})))
            .policy("d-ask", guard("Releases need the person's yes.", "ask", json!({"name": ["release"]}))),
    );
    p.file("app.txt", "x\n").commit("init");
    applied(&p);
    let s = p.session();

    let deploy = s.pre_tool(&s.bash("deploy prod"));
    deploy.denies("Deploys go through the pipeline.");
    deploy.run.stdout_lacks("frozen");
    s.pre_tool(&s.bash("release v1")).asks("Releases need the person's yes.");
}

#[test]
fn s04_91_the_reason_is_the_entry_reason_else_the_description_with_the_decider_detail() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .policy(
                "with-reason",
                json!({
                    "description": "Deploys go through the pipeline.",
                    "guards": [{"decision": "deny", "command": {"name": ["deploy"]}, "reason": "Push a tag; the pipeline deploys it."}],
                    "tests": {"match": ["deploy"], "no_match": ["true"]},
                }),
            )
            .policy("described", guard("Releases are cut by the pipeline.", "deny", json!({"name": ["release"]})))
            .policy(
                "discard",
                json!({
                    "description": "Uncommitted work from before the task is never discarded.",
                    "guards": [{"decision": "deny", "command": {"name": ["git"], "sub": ["restore"]}, "decider": "pre-turn-changes"}],
                    "tests": {"match": ["git restore a.txt"], "no_match": ["true"]},
                }),
            ),
    );
    p.file("a.txt", "one\n").commit("init");
    applied(&p);
    p.file("a.txt", "the person's work\n");
    let s = p.session();
    s.prompt("tidy up the docs");

    let r = s.pre_tool(&s.bash("deploy prod"));
    assert_eq!(r.reason().as_deref(), Some("Push a tag; the pipeline deploys it."), "{r:?}");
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
            "guards": [{"decision": "deny", "command": {"name": ["deploy"]}}],
            "tests": {"match": ["deploy"], "no_match": ["true"]},
        }),
    ));
    assert_rejected(&p, "acme/policies/deny-review.yaml", "/review");

    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "ask-review",
        json!({
            "description": "Deploys need a yes.",
            "review": "Is this deploy what the user asked for?",
            "guards": [{"decision": "ask", "command": {"name": ["deploy"]}}],
            "tests": {"match": ["deploy"], "no_match": ["true"]},
        }),
    ));
    p.file("app.txt", "x\n").commit("init");
    applied(&p);
    let s = p.session().unattended();
    s.prompt("deploy the app");
    s.pre_tool(&s.bash("deploy prod")).denies("An independent review is needed before this call");
    let agent = s.call(
        "Agent",
        json!({"subagent_type": "quality-reviewer", "description": "Review", "prompt": "review it"}),
    );
    let r = s.pre_tool(&agent);
    let prompt = r.updated_input().unwrap_or_default()["prompt"].as_str().unwrap_or_default().to_string();
    assert!(prompt.contains("Is this deploy what the user asked for?"), "{r:?}");
}

#[test]
fn s04_93_os_notes_of_this_machine_are_said_by_apply_and_status() {
    let here = std::env::consts::OS;
    let other = if here == "linux" { "macos" } else { "linux" };
    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "sandbox",
        json!({
            "description": "Bash runs in the sandbox.",
            "sandbox": [{"key": "enabled", "value": true}],
            "os_notes": [
                {"os": here, "says": "The sandbox here cannot reach the local test database."},
                {"os": other, "says": "The sandbox there needs a helper installed."},
            ],
        }),
    ));
    p.file("app.txt", "x\n").commit("init");

    let apply = p.forge(["apply", "--yes"]);
    apply.success();
    apply.stderr_has("forge: note: ").stderr_has("cannot reach the local test database").stderr_lacks("needs a helper");
    let status = status_text(&p);
    assert!(status.contains("cannot reach the local test database"), "{status}");
    assert!(!status.contains("needs a helper"), "{status}");
}
