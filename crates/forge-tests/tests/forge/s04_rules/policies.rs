//! Spec chapter 04, policies (04.87–04.126): the policy file, permissions, command guards, sandbox, behaviours,
//! policy tests. Guards, hook permissions and behaviours are observed through the hook protocol after `forge apply`
//! (without a record no policy is active, 09.21); settings permissions and sandbox entries in the settings files apply
//! writes; test-case semantics through `forge pack test --json`.
//!
//! Not observable: none. Untestable as written: 04.117 (a `{<name>}` sandbox value needs a bundled `sandbox-value`
//! extension of the policy's own pack, and what it resolves to depends on the machine).

mod behaviours;
mod file;
mod guards;
mod permissions;

use forge_tests::{Project, Run, Value, json};

/// `forge apply --yes`, which must succeed: the record makes the project's policies active for the hooks.
#[track_caller]
fn applied(p: &Project) {
    p.forge(["apply", "--yes"]).success();
}

/// A policy with one guard entry deciding `decision` on `command`, its description `description`, with tests.
fn guard(description: &str, decision: &str, command: Value) -> Value {
    json!({
        "description": description,
        "guards": [{"decision": decision, "command": command}],
        "tests": {"match": ["deploy prod"], "no_match": ["true"]},
    })
}

/// The guard every test of the parsing behaviours uses: deny `deploy prod` (a command no pack models).
fn deploy_guard() -> Value {
    guard(
        "Production is deployed by the release pipeline, never from a session.",
        "deny",
        json!({"name": ["deploy"], "args_any": ["prod"]}),
    )
}

/// A policy whose one guard entry is decided by `decider`.
fn decider_policy(description: &str, decision: &str, decider: &str) -> Value {
    json!({
        "description": description,
        "guards": [{"decision": decision, "decider": decider}],
        "tests": {"match": ["npx cowsay"], "no_match": ["true"]},
    })
}

/// A behaviour policy around `behaviour`, with tests.
fn behaviour_policy(behaviour: Value) -> Value {
    json!({
        "description": "Several builds in a row: read the last build's output before building again.",
        "behaviour": behaviour,
        "tests": {"match": [[{"command": "make build"}]], "no_match": [[{"command": "ls"}]]},
    })
}

/// A JSON file of the project, parsed (an absent file is `null`).
#[track_caller]
fn json_file(p: &Project, rel: &str) -> Value {
    if !p.exists(rel) {
        return Value::Null;
    }
    serde_json::from_str(&p.read(rel)).unwrap_or_else(|e| panic!("{rel} is not JSON: {e}"))
}

/// The strings of a JSON array (none when it is not one).
fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
        .unwrap_or_default()
}

/// `forge pack test <ids> --json`.
fn pack_test(p: &Project, ids: &[&str]) -> Run {
    let mut args = vec!["pack", "test"];
    args.extend_from_slice(ids);
    args.push("--json");
    p.forge(args)
}

/// Whether a `pack test --json` line passed.
fn passed(case: &Value) -> bool {
    matches!(case["outcome"].as_str(), Some("pass" | "passed" | "ok"))
}

/// Asserts `item` has cases in the run and every one of them passed.
#[track_caller]
fn assert_cases_pass(run: &Run, item: &str) {
    let cases: Vec<Value> = run.json_lines().into_iter().filter(|c| c["item"] == item).collect();
    assert!(!cases.is_empty(), "no case of {item}\n{run:?}");
    let failed: Vec<&Value> = cases.iter().filter(|c| !passed(c)).collect();
    assert!(failed.is_empty(), "failing cases of {item}: {failed:#?}\n{run:?}");
}
