//! One trial per test case of every loaded rule, policy and capability (spec 02.64–02.69): each case of
//! `claude-forge pack test --json` is a trial named `<item>::<expect>[<case>]`, so
//! `cargo t -E 'binary(packs) and test(/python\/ruff/)'` selects a pack's cases. A case whose tool is unavailable
//! fails (02.67): nothing is skipped.
//!
//! Listing names the cases from `pack dump` and starts their one run in the background, so the behaviour tests run
//! beside it; each trial reads its case from that run's result (see `forge_tests::pack_test`).

// Tests drive the real binary; see the fixture layer's crate root.
#![allow(clippy::disallowed_methods)]

use forge_tests::pack_test;
use libtest_mimic::{Arguments, Failed, Trial};

fn main() {
    if std::env::var_os(pack_test::RUNNER).is_some() {
        // The background run: run the cases once and keep their result.
        pack_test::ensure_run();
        return;
    }
    let args = Arguments::from_args();
    // nextest runs each trial in its own process, naming it exactly: that one trial, even when the run printed no
    // line for it (it then fails). Otherwise (listing, or a run by hand) every case `pack dump` names.
    let names = match &args.filter {
        Some(name) if args.exact && !args.list => Ok(vec![name.clone()]),
        _ => pack_test::names(),
    };
    let trials = match names {
        Ok(names) => {
            if args.list {
                pack_test::start();
            }
            names
                .into_iter()
                .map(|name| Trial::test(name.clone(), move || pack_test::outcome(&name).map_err(Failed::from)))
                .collect()
        }
        // The binary is missing, or `pack dump` could not run: one failing trial says why.
        Err(why) => vec![Trial::test("pack_test", move || Err(Failed::from(why)))],
    };
    libtest_mimic::run(&args, trials).exit();
}
