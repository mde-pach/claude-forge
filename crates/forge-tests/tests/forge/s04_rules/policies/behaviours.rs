//! Sandbox entries, behaviours and policy tests (04.116–04.126).

use forge_tests::{Pack, Project, Value, json};

use super::{applied, assert_cases_pass, behaviour_policy, deploy_guard, json_file, pack_test, passed, strings};
use crate::s02_packs::support::assert_rejected;

const REASON: &str = "Several builds in a row";

/// A committed project holding the behaviour policy `acme/builds` around `behaviour`, applied.
fn behaviour_project(behaviour: Value) -> Project {
    let p = Project::new();
    p.pack(&Pack::new("acme").policy("builds", behaviour_policy(behaviour)));
    p.file("app.txt", "x\n").commit("init");
    applied(&p);
    p
}

/// `make` counted under `kind` up to `limit`.
fn makes(kind: &str, limit: u32) -> Value {
    json!({"kind": kind, "limit": limit, "calls": [{"command": {"name": ["make"]}}]})
}

fn sandbox_policy(entries: Value) -> Value {
    json!({"description": "Bash runs in the sandbox.", "sandbox": entries})
}

#[test]
fn s04_116_sandbox_entries_go_under_sandbox_merging_lists_and_the_deeper_pack_winning() {
    let here = std::env::consts::OS;
    let other = if here == "linux" { "macos" } else { "linux" };
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .policy(
                "sandbox",
                sandbox_policy(json!([
                    {"key": "enabled", "value": true},
                    {"key": "network.allowedDomains", "value": ["pypi.org"]},
                    {"key": "network.allowLocalBinding", "value": true, "os": other},
                ])),
            )
            .child(Pack::new("strict").policy("sandbox", sandbox_policy(json!([{"key": "enabled", "value": false}])))),
    );
    p.pack(
        &Pack::new("beta")
            .policy("sandbox", sandbox_policy(json!([{"key": "network.allowedDomains", "value": ["github.com"]}]))),
    );
    p.file("app.txt", "x\n").commit("init");
    applied(&p);

    let settings = json_file(&p, ".claude/settings.local.json");
    let sandbox = &settings["sandbox"];
    assert_eq!(sandbox["enabled"], json!(false), "the deeper pack wins: {settings:#}");
    let mut domains = strings(&sandbox["network"]["allowedDomains"]);
    domains.sort();
    assert_eq!(domains, ["github.com", "pypi.org"], "{settings:#}");
    assert!(sandbox["network"].get("allowLocalBinding").is_none(), "{settings:#}");

    let p = Project::new();
    p.pack(&Pack::new("acme").policy("sandbox", sandbox_policy(json!([{"key": "enabled", "value": true}]))));
    p.pack(&Pack::new("beta").policy("sandbox", sandbox_policy(json!([{"key": "enabled", "value": false}]))));
    assert_rejected(&p, "policies/sandbox.yaml", "/sandbox");
}

#[test]
fn s04_118_a_behaviour_counts_per_agent_and_a_call_counts_for_its_first_kind() {
    let p = behaviour_project(json!({
        "count": [makes("build", 2), {"kind": "any", "limit": 1, "calls": [{"command": {"name": ["make", "cargo"]}}]}],
        "decision": "deny",
    }));
    let s = p.session();
    // Counted as `build` only: `any` (limit 1) would decide it otherwise.
    s.pre_tool(&s.bash("make build")).not_refused();
    let sub = s.as_subagent("agent-1", "general-purpose");
    sub.pre_tool(&sub.bash("make build")).not_refused();
    s.pre_tool(&s.bash("make build")).denies(REASON);
}

#[test]
fn s04_119_the_call_reaching_a_limit_or_the_total_is_decided_and_counts_restart() {
    let p = behaviour_project(json!({
        "count": [makes("build", 5), {"kind": "cargo", "limit": 5, "calls": [{"command": {"name": ["cargo"]}}]}],
        "total": 2,
        "decision": "deny",
    }));
    let s = p.session();
    s.pre_tool(&s.bash("make build")).not_refused();
    s.pre_tool(&s.bash("cargo build")).denies(REASON);
    s.pre_tool(&s.bash("cargo build")).not_refused();
    s.pre_tool(&s.bash("make build")).denies(REASON);
}

#[test]
fn s04_120_a_reset_call_or_a_gap_restarts_the_counts() {
    let behaviour = json!({
        "count": [makes("build", 2)],
        "reset": [{"command": {"name": ["git"], "sub": ["status"]}}],
        "gap": 30,
        "decision": "deny",
    });
    let p = behaviour_project(behaviour.clone());
    let s = p.session();
    s.pre_tool(&s.bash("make build")).not_refused();
    s.pre_tool(&s.bash("git status")).not_refused();
    s.pre_tool(&s.bash("make build")).not_refused();
    s.pre_tool(&s.bash("make build")).denies(REASON);

    // A gap longer than `gap` restarts them too (the cases' `after`).
    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "builds",
        json!({
            "description": "Several builds in a row: read the last build's output before building again.",
            "behaviour": behaviour,
            "tests": {
                "match": [[{"command": "make build"}, {"command": "make build", "after": 10}]],
                "no_match": [[{"command": "make build"}, {"command": "make build", "after": 31}]],
            },
        }),
    ));
    let run = pack_test(&p, &["acme/builds"]);
    run.success();
    assert_cases_pass(&run, "acme/builds");
}

#[test]
fn s04_121_without_count_a_behaviour_decides_every_matching_call() {
    let p = behaviour_project(json!({"decision": "ask", "decides": [{"command": {"name": ["make"]}}]}));
    let s = p.session();
    s.pre_tool(&s.bash("make build")).asks(REASON);
    s.pre_tool(&s.bash("ls")).not_refused();

    let p = Project::new();
    p.pack(&Pack::new("acme").policy("builds", behaviour_policy(json!({"decision": "deny"}))));
    assert_rejected(&p, "acme/policies/builds.yaml", "/behaviour");
}

#[test]
fn s04_122_after_deciding_a_behaviour_is_quiet() {
    let p = behaviour_project(json!({"count": [makes("build", 1)], "decision": "deny", "quiet": "session"}));
    let s = p.session();
    s.pre_tool(&s.bash("make build")).denies(REASON);
    s.pre_tool(&s.bash("make build")).not_refused();
    s.pre_tool(&s.bash("make build")).not_refused();

    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "builds",
        json!({
            "description": "Several builds in a row: read the last build's output before building again.",
            "behaviour": {"count": [makes("build", 1)], "decision": "deny", "quiet": 60},
            "tests": {
                "match": [[{"command": "make build"}, {"command": "make build", "after": 61}]],
                "no_match": [[{"command": "make build"}, {"command": "make build", "after": 30}]],
            },
        }),
    ));
    let run = pack_test(&p, &["acme/builds"]);
    run.success();
    assert_cases_pass(&run, "acme/builds");
}

#[test]
fn s04_123_call_matcher_files_hold_when_the_call_names_a_matching_file() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .role("acme-empty", json!({"description": "Files nobody has.", "files": ["nothing/**"]}))
            .policy(
                "docs",
                json!({
                    "description": "Read the docs index instead of every page.",
                    "behaviour": {
                        "count": [{"kind": "docs", "limit": 1, "calls": [
                            {"tool": "Read", "files": ["**/docs/*.md"]},
                            {"command": {"name": ["cat"]}, "files": ["**/docs/*.md"]},
                        ]}],
                        "decision": "deny",
                    },
                    "tests": {"match": [[{"tool": "Read", "input": {"file_path": "docs/a.md"}}]], "no_match": [[{"command": "ls"}]]},
                }),
            )
            .policy(
                "empty-role",
                json!({
                    "description": "Nothing to read here.",
                    "behaviour": {"decision": "deny", "decides": [{"tool": "Read", "files": ["@acme-empty"]}]},
                    "tests": {"match": [[{"tool": "Read", "input": {"file_path": "nothing/a.md"}}]], "no_match": [[{"command": "ls"}]]},
                }),
            ),
    );
    p.file("app.txt", "x\n").file("docs/a.md", "# A\n").commit("init");
    applied(&p);
    let s = p.session();
    s.pre_tool(&s.read("src/a.md")).not_refused();
    s.pre_tool(&s.bash("cat src/a.md")).not_refused();
    s.pre_tool(&s.read("nothing/a.md")).not_refused();
    s.pre_tool(&s.read("docs/a.md")).denies("Read the docs index");
    let s = p.session();
    s.pre_tool(&s.bash("cat docs/a.md")).denies("Read the docs index");
}

#[test]
fn s04_124_a_call_matching_no_kind_changes_nothing() {
    let p = behaviour_project(json!({"count": [makes("build", 2)], "decision": "deny"}));
    let s = p.session();
    s.pre_tool(&s.bash("make build")).not_refused();
    s.pre_tool(&s.bash("ls")).not_refused();
    s.pre_tool(&s.bash("ls -la")).not_refused();
    s.pre_tool(&s.bash("make build")).denies(REASON);
}

#[test]
fn s04_125_tests_are_required_except_for_sandbox_only_policies() {
    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "no-tests",
        json!({"description": "No deploys.", "guards": [{"decision": "deny", "command": {"name": ["deploy"]}}]}),
    ));
    assert_rejected(&p, "acme/policies/no-tests.yaml", "");

    let p = Project::new();
    p.pack(&Pack::new("acme").policy("sandbox", sandbox_policy(json!([{"key": "enabled", "value": true}]))));
    p.assert_loads();
}

#[test]
fn s04_126_permission_guard_and_behaviour_cases_are_judged_each_their_way() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .policy(
                "paths",
                json!({
                    "description": "These files are the person's.",
                    "permissions": [{"decision": "deny", "rule": "Read(docs/*.md)", "via": "hook"}],
                    "tests": {"match": ["Read(docs/a.md)"], "no_match": ["Read(docs/sub/a.md)", "Edit(docs/a.md)"]},
                }),
            )
            .policy(
                "fetches",
                json!({
                    "description": "This site is not read.",
                    "permissions": [{"decision": "deny", "rule": "WebFetch(domain:example.com)"}],
                    "tests": {"match": ["WebFetch(domain:example.com)"], "no_match": ["WebFetch(domain:other.org)"]},
                }),
            )
            .policy(
                "ephemeral",
                json!({
                    "description": "Packages fetched on the fly need a yes.",
                    "guards": [{"decision": "ask", "decider": "ephemeral-exec"}],
                    "tests": {
                        "match": ["npx cowsay hi"],
                        "no_match": [{"command": "npx cowsay hi", "files": {"node_modules/.bin/cowsay": ""}}],
                    },
                }),
            )
            .policy(
                "builds",
                json!({
                    "description": "Several builds in a row: read the last build's output before building again.",
                    "behaviour": {"count": [makes("build", 2)], "decision": "deny"},
                    "tests": {
                        "match": [[{"command": "make build"}, {"tool": "Read", "input": {"file_path": "a.txt"}}, {"command": "make build"}]],
                        "no_match": [[{"command": "make build"}, {"command": "ls"}]],
                    },
                }),
            )
            .policy(
                "wrong",
                json!({
                    "description": "Production is deployed by the release pipeline.",
                    "guards": deploy_guard()["guards"].clone(),
                    "tests": {"match": ["ls"], "no_match": ["true"]},
                }),
            ),
    );

    // Another tool's case is its specifier, compared as written (04.126).
    let run = pack_test(&p, &["acme/paths", "acme/fetches", "acme/ephemeral", "acme/builds"]);
    run.success();
    for item in ["acme/paths", "acme/fetches", "acme/ephemeral", "acme/builds"] {
        assert_cases_pass(&run, item);
    }

    let run = pack_test(&p, &["acme/wrong"]);
    run.exit(1);
    let cases = run.json_lines();
    assert!(cases.iter().any(|c| c["item"] == "acme/wrong" && c["expect"] == "match" && !passed(c)), "{run:?}");
}
