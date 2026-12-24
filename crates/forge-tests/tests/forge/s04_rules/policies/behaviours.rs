//! Sandbox entries, behaviours and policy tests (04.116–04.126).

use forge_tests::fixtures::{PYPROJECT, deploy_guard, json_at, ready, strings_at};
use forge_tests::{LoadIssues, Pack, Project, Value, json};

use super::{behaviour_policy, here_and_other};

const REASON: &str = "Several builds in a row";

/// A committed project holding the behaviour policy `acme/builds` around `behaviour`, applied.
fn behaviour_project(behaviour: Value) -> Project {
    ready(&[Pack::new("acme").policy("builds", behaviour_policy(behaviour))])
}

/// `make` counted under `kind` up to `limit`.
fn makes(kind: &str, limit: u32) -> Value {
    json!({"kind": kind, "limit": limit, "calls": [{"command": {"name": ["make"]}}]})
}

fn sandbox_policy(entries: Value) -> Value {
    json!({"description": "Bash runs in the sandbox.", "sandbox": entries})
}

#[test]
fn s04_116_a_no_bundled_pack_turns_the_sandbox_on() {
    let p = Project::new();
    p.file("pyproject.toml", PYPROJECT);
    p.file("package.json", "{\"name\": \"web\", \"dependencies\": {\"react\": \"19.0.0\"}}\n");
    p.file("shop.py", "x = 1\n").commit("init");
    p.apply();

    // where a pack's `enabled` entry goes, as the next test shows
    let local = json_at(&p, ".claude/settings.local.json");
    assert!(local["sandbox"]["enabled"].is_null(), "{local:#}");
}

#[test]
fn s04_116_c_sandbox_entries_go_under_sandbox_merging_lists_and_the_deeper_pack_winning() {
    let (_, other) = here_and_other();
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
    p.apply();

    let settings = json_at(&p, ".claude/settings.local.json");
    let sandbox = &settings["sandbox"];
    assert_eq!(sandbox["enabled"], json!(false), "the deeper pack wins: {settings:#}");
    let mut domains = strings_at(sandbox, "network.allowedDomains");
    domains.sort();
    assert_eq!(domains, ["github.com", "pypi.org"], "{settings:#}");
    assert!(sandbox["network"].get("allowLocalBinding").is_none(), "{settings:#}");

    let p = Project::new();
    p.pack(&Pack::new("acme").policy("sandbox", sandbox_policy(json!([{"key": "enabled", "value": true}]))));
    p.pack(&Pack::new("beta").policy("sandbox", sandbox_policy(json!([{"key": "enabled", "value": false}]))));
    p.assert_refused_at("policies/sandbox.yaml", "/sandbox");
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
fn s04_119_b_the_call_reaching_a_limit_is_decided_when_two_are_counted_at_once() {
    let p = behaviour_project(json!({"count": [makes("build", 3)], "decision": "deny"}));
    let s = p.session();
    let make = |id: &str| json!({"tool_name": "Bash", "tool_input": {"command": "make build"}, "tool_use_id": id});
    for round in 0..3 {
        s.pre_tool(&s.bash("make build")).not_refused();
        // the second and the third in a row, at the same moment: the third is refused, and the counts restart
        let two = s.hooks_at_once(&[("pre-tool", "PreToolUse", make("a")), ("pre-tool", "PreToolUse", make("b"))]);
        let denied = two.iter().filter(|r| r.decision().as_deref() == Some("deny")).count();
        assert_eq!(denied, 1, "round {round}: {two:?}");
    }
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
    let run = p.pack_test(&["acme/builds"]);
    run.success();
    run.assert_cases_pass("acme/builds");
}

#[test]
fn s04_121_without_count_a_behaviour_decides_every_matching_call() {
    let p = behaviour_project(json!({"decision": "ask", "decides": [{"command": {"name": ["make"]}}]}));
    let s = p.session();
    s.pre_tool(&s.bash("make build")).asks(REASON);
    s.pre_tool(&s.bash("ls")).not_refused();

    let p = Project::new();
    p.pack(&Pack::new("acme").policy("builds", behaviour_policy(json!({"decision": "deny"}))));
    p.assert_refused_at("acme/policies/builds.yaml", "/behaviour");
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
    let run = p.pack_test(&["acme/builds"]);
    run.success();
    run.assert_cases_pass("acme/builds");
}

#[test]
fn s04_123_a_call_matcher_files_hold_when_the_call_names_a_matching_file() {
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
    p.apply();
    let s = p.session();
    s.pre_tool(&s.read("src/a.md")).not_refused();
    s.pre_tool(&s.bash("cat src/a.md")).not_refused();
    s.pre_tool(&s.read("nothing/a.md")).not_refused();
    s.pre_tool(&s.read("docs/a.md")).denies("Read the docs index");
    let s = p.session();
    s.pre_tool(&s.bash("cat docs/a.md")).denies("Read the docs index");
}

/// One file-pattern list everywhere (03 Formats): `!@role` takes the role's files out of a call matcher's `files`.
#[test]
fn s04_123_b_call_matcher_files_exclude_a_role_with_bang_at() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .role("acme-generated", json!({"description": "Generated code.", "files": ["gen/**"]}))
            .policy(
                "py",
                json!({
                    "description": "Edit the sources, not what is generated.",
                    "behaviour": {"decision": "deny", "decides": [{"tool": "Read", "files": ["**/*.py", "!@acme-generated"]}]},
                    "tests": {"match": [[{"tool": "Read", "input": {"file_path": "src/a.py"}}]], "no_match": [[{"command": "ls"}]]},
                }),
            ),
    );
    p.file("app.txt", "x\n").file("src/a.py", "a = 1\n").file("gen/b.py", "b = 1\n").commit("init");
    p.apply();
    let s = p.session();
    s.pre_tool(&s.read("gen/b.py")).not_refused();
    s.pre_tool(&s.read("src/a.py")).denies("Edit the sources");
}

/// An `@role` naming no loaded role is a load issue in a call matcher's `files`, as in every pattern list.
#[test]
fn s04_123_c_an_unknown_role_in_a_call_matcher_is_a_load_issue() {
    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "py",
        json!({
            "description": "Nothing to read here.",
            "behaviour": {"decision": "deny", "decides": [{"tool": "Read", "files": ["**/*.py", "!@acme-nowhere"]}]},
            "tests": {"match": [[{"tool": "Read", "input": {"file_path": "a.py"}}]], "no_match": [[{"command": "ls"}]]},
        }),
    ));
    let issue = p.assert_refused_at("acme/policies/py.yaml", "/behaviour/decides/0/files");
    assert!(issue.to_string().contains("acme-nowhere"), "{issue}");
}

#[test]
fn s04_123_c_files_hold_on_what_a_redirection_names_from_where_the_command_runs() {
    let p = behaviour_project(json!({
        "count": [{"kind": "log", "limit": 2, "calls": [{"command": {}, "files": ["out.log"]}]}],
        "decision": "deny",
    }));
    let s = p.session();
    s.pre_tool(&s.bash("echo x > other.log")).not_refused();
    s.pre_tool(&s.bash("echo x > out.log")).not_refused();
    s.pre_tool(&s.bash("cd sub && wc -l < ../out.log")).denies(REASON);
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

/// `acme` and `beta`, two packs at one depth, each setting the sandbox key `key`: to a value found on this machine,
/// and to `literal`; applied.
fn found_beside(key: &str, literal: Value) -> (Project, String) {
    let p = Project::new();
    p.pack(&Pack::new("acme").policy("found", sandbox_policy(json!([{"key": key, "value": "{docker-socket}"}]))));
    p.pack(&Pack::new("beta").policy("written", sandbox_policy(json!([{"key": key, "value": literal}]))));
    p.env("DOCKER_HOST", "unix:///tmp/found.sock");
    p.file("app.txt", "x\n").commit("init");
    let run = p.forge(["apply", "--yes"]);
    let said = run.success().output();
    (p, said)
}

#[test]
fn s04_116_b_a_found_value_beside_a_written_one_at_one_depth_is_settled_at_apply() {
    // two lists merge
    let (p, _) = found_beside("network.allowUnixSockets", json!(["/tmp/a.sock"]));
    let sandbox = &json_at(&p, ".claude/settings.local.json")["sandbox"];
    let sockets = strings_at(sandbox, "network.allowUnixSockets");
    assert!(["/tmp/a.sock", "/tmp/found.sock"].iter().all(|s| sockets.iter().any(|x| x == s)), "{sockets:?}");

    // a list and a value that is none: neither is written, and it is said
    let (p, said) = found_beside("network.allowLocalBinding", json!(true));
    let local = p.read_or_empty(".claude/settings.local.json");
    assert!(!local.contains("allowLocalBinding"), "{local}");
    let named = ["acme/found", "beta/written", "sandbox.network.allowLocalBinding"];
    assert!(named.iter().all(|n| said.contains(n)), "{said}");
}

#[test]
fn s04_117_a_value_found_on_this_machine_is_written_and_one_not_found_is_left_out_with_a_note() {
    let applied = |pack_data: Option<Value>, docker_host: Option<&str>| {
        let p = Project::new();
        let entry = json!([{"key": "network.allowUnixSockets", "value": "{docker-socket}"}]);
        p.pack(&Pack::new("acme").policy("found", sandbox_policy(entry)));
        if let Some(data) = pack_data {
            p.file(".forge/data/sandbox-values.yaml", &data.to_string());
        }
        if let Some(host) = docker_host {
            p.env("DOCKER_HOST", host);
        }
        p.file("app.txt", "x\n").commit("init");
        let said = p.forge(["apply", "--yes"]).success().output();
        (p, said)
    };

    let (p, _) = applied(None, Some("unix:///tmp/found.sock"));
    let sandbox = &json_at(&p, ".claude/settings.local.json")["sandbox"];
    assert!(strings_at(sandbox, "network.allowUnixSockets").contains(&"/tmp/found.sock".to_owned()), "{sandbox:#}");

    // this machine's own sockets are not looked at: the project's data names one place, where there is none
    let nowhere =
        json!({"docker-socket": {"sockets": [{"under": "HOME", "path": "none.sock"}], "missing": "no socket here"}});
    let (p, said) = applied(Some(nowhere), None);
    let local = p.read_or_empty(".claude/settings.local.json");
    assert!(!local.contains("allowUnixSockets"), "{local}");
    let note = "acme/found: sandbox.network.allowUnixSockets is left out: no socket here";
    assert!(said.contains(note), "{said}");
    p.forge(["status"]).success().stdout_has(note);
}

#[test]
fn s04_125_tests_are_required_except_for_sandbox_only_policies() {
    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "no-tests",
        json!({"description": "No deploys.", "guards": [{"decision": "deny", "command": {"name": ["deploy"]}}]}),
    ));
    p.assert_refused("acme/policies/no-tests.yaml", "a policy has tests, unless it is made only of sandbox entries");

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
                    "tests": {"match": ["Read(docs/a.md)"], "no_match": ["Read(docs/sub/a.md)", "Edit(docs/sub/a.md)", "Bash(cat docs/a.md)"]},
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
    let run = p.pack_test(&["acme/paths", "acme/fetches", "acme/ephemeral", "acme/builds"]);
    run.success();
    for item in ["acme/paths", "acme/fetches", "acme/ephemeral", "acme/builds"] {
        run.assert_cases_pass(item);
    }

    let run = p.pack_test(&["acme/wrong"]);
    run.exit(1);
    let cases = run.json_lines();
    assert!(
        cases.iter().any(|c| c["item"] == "acme/wrong" && c["expect"] == "match" && c["outcome"] != "pass"),
        "{run:?}"
    );
}
