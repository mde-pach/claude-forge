//! One trial per test case of every loaded rule, policy and capability: `claude-forge pack test --json` runs once
//! per build of the binary (spec 02.64–02.69), and each case it prints becomes a trial named
//! `<item>::<expect>[<case>]`, so `cargo nextest run -p forge-tests -E 'test(/python\/ruff/)'` selects a pack's
//! cases. A case whose tool is unavailable fails (02.67): nothing is skipped.

// Tests drive the real binary; see the fixture layer's crate root.
#![allow(clippy::disallowed_methods)]

use std::collections::HashSet;

use forge_tests::Project;
use forge_tests::pack_test;
use libtest_mimic::{Arguments, Failed, Trial};

fn main() {
    let args = Arguments::from_args();
    let trials = match forge_tests::paths::forge_bin().and_then(|_| pack_test::cases()) {
        Ok(cases) => {
            let mut trials = vec![Trial::test("smoke_version", smoke_version)];
            let mut seen = HashSet::new();
            for case in cases {
                // Two cases printed under one name still get a trial each.
                let mut name = case.name.clone();
                let mut n = 1;
                while !seen.insert(name.clone()) {
                    n += 1;
                    name = format!("{}#{n}", case.name);
                }
                trials.push(Trial::test(name, move || {
                    if case.passed {
                        Ok(())
                    } else {
                        Err(Failed::from(case.detail))
                    }
                }));
            }
            trials
        }
        // The binary is missing or `pack test` could not run: one failing trial says why.
        Err(why) => vec![Trial::test("pack_test", move || Err(Failed::from(why)))],
    };
    libtest_mimic::run(&args, trials).exit();
}

/// The binary under test runs at all: `claude-forge --version` exits 0 and names the program.
fn smoke_version() -> Result<(), Failed> {
    let p = Project::without_git();
    let run = p.forge(["--version"]);
    if run.code == 0 && run.stdout.contains("claude-forge") {
        Ok(())
    } else {
        Err(format!("{run:?}").into())
    }
}
