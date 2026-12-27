//! Spec chapter 04, policies (04.87–04.126, 04.133, 04.134): the policy file, files and tools, commands, sandbox,
//! repeated calls, policy tests. What the hook decides is observed through the hook protocol after `forge apply`
//! (without a record no policy is active, 09.21); `via: settings` and sandbox entries in the settings files apply
//! writes; test-case semantics through `forge pack test --json`.
//!
//! Not observable: none.

mod commands;
mod file;
mod files;
mod repeated;

use forge_tests::{Value, json};

/// A policy refusing calls that `repeated` counts (the entry), with tests.
fn builds_policy(repeated: Value) -> Value {
    json!({
        "description": "Several builds in a row: read the last build's output before building again.",
        "deny": repeated,
        "tests": {"match": ["make build"], "no_match": ["ls"]},
    })
}
