//! Spec chapter 04, policies (04.87–04.126): the policy file, permissions, command guards, sandbox, behaviours,
//! policy tests. Guards, hook permissions and behaviours are observed through the hook protocol after `forge apply`
//! (without a record no policy is active, 09.21); settings permissions and sandbox entries in the settings files apply
//! writes; test-case semantics through `forge pack test --json`.
//!
//! Not observable: none.

mod behaviours;
mod file;
mod guards;
mod permissions;

use forge_tests::{Value, json};

/// A behaviour policy around `behaviour`, with tests.
fn behaviour_policy(behaviour: Value) -> Value {
    json!({
        "description": "Several builds in a row: read the last build's output before building again.",
        "behaviour": behaviour,
        "tests": {"match": [[{"command": "make build"}]], "no_match": [[{"command": "ls"}]]},
    })
}

/// This machine's operating system, and another one (`os` conditions).
fn here_and_other() -> (&'static str, &'static str) {
    let here = std::env::consts::OS;
    (here, if here == "linux" { "macos" } else { "linux" })
}
