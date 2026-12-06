//! One trial per test case of every loaded rule, policy and capability (spec 02.64–02.69): each case of
//! `claude-forge pack test --json` is a trial named `<item>::<expect>[<case>]`, so
//! `cargo t -E 'binary(packs) and test(/python\/ruff/)'` selects a pack's cases. A case whose tool is unavailable
//! fails (02.67): nothing is skipped.
//!
//! Listing names the cases from `pack dump` and starts their one run in the background, so the behaviour tests run
//! beside it; each trial waits for that run's result (see `forge_tests::pack_test`).

// Tests drive the real binary; see the fixture layer's crate root.
#![allow(clippy::disallowed_methods)]

use std::collections::HashMap;
use std::sync::Arc;

use forge_tests::Project;
use forge_tests::pack_test::{self, Case};
use libtest_mimic::{Arguments, Failed, Trial};

fn main() {
    if std::env::var_os(pack_test::RUNNER).is_some() {
        // The background run: run the cases once and keep their result.
        let _ = pack_test::cases();
        return;
    }
    let args = Arguments::from_args();
    // Listing names the cases from `pack dump` and starts their run; running a trial (nextest runs each in its own
    // process) waits for that run and takes the cases from its result.
    let cases = if args.list {
        pack_test::names().map(|names| {
            pack_test::start();
            (names, HashMap::new())
        })
    } else {
        pack_test::cases().map(|cases| {
            let names = cases.iter().map(|c| c.name.clone()).collect();
            (names, cases.into_iter().map(|c| (c.name.clone(), c)).collect())
        })
    };
    let trials = match cases {
        Ok((mut names, outcomes)) => {
            // A listed case the run printed no line for still runs, and fails.
            if let Some(asked) = args.filter.as_ref().filter(|a| args.exact && *a != "smoke_version")
                && !names.contains(asked)
            {
                names.push(asked.clone());
            }
            let outcomes: Arc<HashMap<String, Case>> = Arc::new(outcomes);
            let mut trials = vec![Trial::test("smoke_version", smoke_version)];
            trials.extend(names.into_iter().map(|name| {
                let outcomes = Arc::clone(&outcomes);
                let key = name.clone();
                Trial::test(name, move || match outcomes.get(&key) {
                    Some(case) if case.passed => Ok(()),
                    Some(case) => Err(Failed::from(case.detail.clone())),
                    None => Err(Failed::from(format!("`pack test --json` printed no line for {key}"))),
                })
            }));
            trials
        }
        // The binary is missing, or `pack dump` or `pack test` could not run: one failing trial says why.
        Err(why) => vec![Trial::test("pack_test", move || Err(Failed::from(why)))],
    };
    libtest_mimic::run(&args, trials).exit();
}

/// The binary under test runs at all: `claude-forge --version` exits 0 and names the program.
fn smoke_version() -> Result<(), Failed> {
    let p = Project::without_git();
    let run = p.forge(["--version"]);
    if run.code == 0 && run.stdout.contains("claude-forge") { Ok(()) } else { Err(format!("{run:?}").into()) }
}
