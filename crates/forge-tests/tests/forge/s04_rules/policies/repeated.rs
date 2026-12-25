//! Sandbox entries, repeated calls and policy tests (04.116–04.126).

use forge_tests::fixtures::{PYPROJECT, deploy_guard, json_at, ready, strings_at};
use forge_tests::{LoadIssues, Pack, Project, Value, json};

use super::{builds_policy, here_and_other};

const REASON: &str = "Several builds in a row";

/// A committed project holding the policy `acme/builds`, which refuses what `entry` counts, applied.
fn builds_project(entry: Value) -> Project {
    ready(&[Pack::new("acme").policy("builds", builds_policy(entry))])
}

/// `make`, decided the `times`th time.
fn makes(times: u32) -> Value {
    json!({"times": times, "of": "make"})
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
fn s04_118_calls_are_counted_per_agent_each_in_the_first_list_holding_it() {
    let p = builds_project(json!({
        "repeated": [makes(2), {"times": 1, "of": "{make,cargo}"}],
    }));
    let s = p.session();
    // Counted in the first list only: the second (once) would decide it otherwise.
    s.pre_tool(&s.bash("make build")).not_refused();
    let sub = s.as_subagent("agent-1", "general-purpose");
    sub.pre_tool(&sub.bash("make build")).not_refused();
    s.pre_tool(&s.bash("make build")).denies(REASON);
}

#[test]
fn s04_119_the_call_reaching_a_count_or_the_total_is_decided_and_counts_restart() {
    let p = builds_project(json!({
        "repeated": [makes(5), {"of": "cargo"}],
        "total": 2,
    }));
    let s = p.session();
    s.pre_tool(&s.bash("make build")).not_refused();
    s.pre_tool(&s.bash("cargo build")).denies(REASON);
    s.pre_tool(&s.bash("cargo build")).not_refused();
    s.pre_tool(&s.bash("make build")).denies(REASON);
}

#[test]
fn s04_119_b_the_call_reaching_a_count_is_decided_when_two_are_counted_at_once() {
    let p = builds_project(json!({"repeated": makes(3)}));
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
fn s04_120_a_reset_call_or_a_long_time_restarts_the_counts() {
    let twice = json!({"repeated": makes(2), "reset_by": "git status", "forget_after": "30s"});
    let p = builds_project(twice.clone());
    let s = p.session();
    s.pre_tool(&s.bash("make build")).not_refused();
    s.pre_tool(&s.bash("git status")).not_refused();
    s.pre_tool(&s.bash("make build")).not_refused();
    s.pre_tool(&s.bash("make build")).denies(REASON);

    // A time longer than `forget_after` restarts them too.
    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "builds",
        json!({
            "description": "Several builds in a row: read the last build's output before building again.",
            "deny": twice,
            "tests": {
                "match": [{"calls": ["make build", "10s", "make build"]}],
                "no_match": [{"calls": ["make build", "31s", "make build"]}],
            },
        }),
    ));
    let run = p.pack_test(&["acme/builds"]);
    run.success();
    run.assert_cases_pass("acme/builds");
}

#[test]
fn s04_121_once_decides_every_call_of_the_list() {
    let mut asks = builds_policy(Value::Null);
    asks["ask"] = json!({"repeated": makes(1)});
    asks.as_object_mut().expect("a policy").remove("deny");
    let p = ready(&[Pack::new("acme").policy("builds", asks)]);
    let s = p.session();
    s.pre_tool(&s.bash("make build")).asks(REASON);
    s.pre_tool(&s.bash("ls")).not_refused();

    let p = Project::new();
    p.pack(&Pack::new("acme").policy("builds", builds_policy(json!({"repeated": {"of": "make"}}))));
    // no number of calls decides
    p.assert_refused_at("acme/policies/builds.yaml", "/deny/repeated");
}

#[test]
fn s04_122_after_deciding_a_policy_is_quiet() {
    let p = builds_project(json!({"repeated": makes(1), "quiet_for": "session"}));
    let s = p.session();
    s.pre_tool(&s.bash("make build")).denies(REASON);
    s.pre_tool(&s.bash("make build")).not_refused();
    s.pre_tool(&s.bash("make build")).not_refused();

    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "builds",
        json!({
            "description": "Several builds in a row: read the last build's output before building again.",
            "deny": {"repeated": makes(1), "quiet_for": "60s"},
            "tests": {
                "match": [{"calls": ["make build", "61s", "make build"]}],
                "no_match": [{"calls": ["make build", "30s", "make build"]}],
            },
        }),
    ));
    let run = p.pack_test(&["acme/builds"]);
    run.success();
    run.assert_cases_pass("acme/builds");
}

#[test]
fn s04_123_a_counted_call_on_files_is_one_that_names_a_matching_file() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .role("acme-empty", json!({"description": "Files nobody has.", "files": ["nothing/**"]}))
            .policy(
                "docs",
                json!({
                    "description": "Read the docs index instead of every page.",
                    "deny": {"repeated": {"times": 1, "of": [
                        {"tool": "Read", "read": "**/docs/*.md"},
                        {"command": "cat", "read": "**/docs/*.md"},
                    ]}},
                    "tests": {"match": ["Read(docs/a.md)", "cat docs/a.md"], "no_match": ["ls"]},
                }),
            )
            .policy(
                "empty-role",
                json!({
                    "description": "Nothing to read here.",
                    "deny": {"repeated": {"times": 1, "of": {"tool": "Read", "read": "@acme-empty"}}},
                    "tests": {"match": ["Read(nothing/a.md)"], "no_match": ["ls"]},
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

/// One file-pattern list everywhere (03 Formats): `!@role` takes the role's files out of a counted call's.
#[test]
fn s04_123_b_a_counted_calls_files_exclude_a_role_with_bang_at() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .role("acme-generated", json!({"description": "Generated code.", "files": ["gen/**"]}))
            .policy(
                "py",
                json!({
                    "description": "Edit the sources, not what is generated.",
                    "deny": {"repeated": {"times": 1, "of": {"tool": "Read", "read": ["**/*.py", "!@acme-generated"]}}},
                    "tests": {"match": ["Read(src/a.py)"], "no_match": ["ls"]},
                }),
            ),
    );
    p.file("app.txt", "x\n").file("src/a.py", "a = 1\n").file("gen/b.py", "b = 1\n").commit("init");
    p.apply();
    let s = p.session();
    s.pre_tool(&s.read("gen/b.py")).not_refused();
    s.pre_tool(&s.read("src/a.py")).denies("Edit the sources");
}

/// An `@role` naming no loaded role is a load issue in a counted call's files, as in every pattern list.
#[test]
fn s04_123_c_an_unknown_role_in_a_counted_call_is_a_load_issue() {
    let p = Project::new();
    p.pack(&Pack::new("acme").policy(
        "py",
        json!({
            "description": "Nothing to read here.",
            "deny": {"repeated": {"times": 1, "of": {"tool": "Read", "read": ["**/*.py", "!@acme-nowhere"]}}},
            "tests": {"match": ["Read(a.py)"], "no_match": ["ls"]},
        }),
    ));
    let issue = p.assert_refused_at("acme/policies/py.yaml", "/deny/repeated/of/read/1");
    assert!(issue.to_string().contains("acme-nowhere"), "{issue}");
}

#[test]
fn s04_123_d_files_hold_on_what_a_redirection_names_from_where_the_command_runs() {
    let p = builds_project(json!({
        "repeated": {"times": 2, "of": {"command": "*", "read": "out.log", "edit": "out.log"}},
    }));
    let s = p.session();
    s.pre_tool(&s.bash("echo x > other.log")).not_refused();
    s.pre_tool(&s.bash("echo x > out.log")).not_refused();
    s.pre_tool(&s.bash("cd sub && wc -l < ../out.log")).denies(REASON);
}

#[test]
fn s04_124_a_call_in_no_list_changes_nothing() {
    let p = builds_project(json!({"repeated": makes(2)}));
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
    p.pack(&Pack::new("acme").policy("no-tests", json!({"description": "No deploys.", "deny": "deploy"})));
    p.assert_refused("acme/policies/no-tests.yaml", "a policy has tests, unless it is made only of sandbox entries");

    let p = Project::new();
    p.pack(&Pack::new("acme").policy("sandbox", sandbox_policy(json!([{"key": "enabled", "value": true}]))));
    p.assert_loads();
}

#[test]
fn s04_126_a_case_is_a_call_as_the_agent_makes_it() {
    let p = Project::new();
    p.pack(
        &Pack::new("acme")
            .policy(
                "paths",
                json!({
                    "description": "These files are the person's.",
                    "deny": {"read": "docs/*.md"},
                    "tests": {"match": ["Read(docs/a.md)"], "no_match": ["Read(docs/sub/a.md)", "Edit(docs/sub/a.md)", "Bash(cat docs/a.md)"]},
                }),
            )
            .policy(
                "fetches",
                json!({
                    "description": "This site is not read.",
                    "deny": {"tool": "WebFetch(domain:example.com)", "via": "settings"},
                    "tests": {"match": ["WebFetch(domain:example.com)"], "no_match": ["WebFetch(domain:other.org)"]},
                }),
            )
            .policy(
                "ephemeral",
                json!({
                    "description": "Packages fetched on the fly need a yes.",
                    "ask": {"run": "forge/ephemeral-exec"},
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
                    "deny": {"repeated": makes(2)},
                    "tests": {
                        "match": [{"calls": ["make build", "Read(a.txt)", r#"Grep({"pattern": "x"})"#, "make build"]}],
                        "no_match": [{"calls": ["make build", "ls"]}],
                    },
                }),
            )
            .policy(
                "wrong",
                json!({
                    "description": "Production is deployed by the release pipeline.",
                    "deny": deploy_guard()["deny"].clone(),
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
