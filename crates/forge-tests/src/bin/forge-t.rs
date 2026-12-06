//! `cargo t [nextest args…]`: the one way to run Forge's tests. Builds the binary under test (`forge-cli`, with the
//! optimised `forge-test` profile) and the schema generator, then
//! runs the test binaries of `forge-tests` with nextest, passing the arguments on. A cargo alias cannot chain two
//! commands, so this does.
//!
//! With no filter, both test binaries run: `forge` (the behaviours) and `packs` (every pack case, from one full
//! `forge pack test`, which listing the `packs` binary starts in the background, beside the behaviours). A filter
//! selects behaviours only (`cargo t -E 'test(/^s09_/)'`, `cargo t s09_47`), so that it never starts the full pack
//! test; arguments that name the `packs` binary
//! (`cargo t -E 'binary(packs)'`, `cargo t -E 'binary(packs) and test(/python\/ruff/)'`, `cargo t --test packs`)
//! are passed on as they are.

// Running cargo is this program's job; see the fixture layer's crate root.
#![allow(clippy::disallowed_methods)]

use std::process::{Command, ExitCode};

/// nextest's `run` options that take a value: the word after one of them is that value, never a filter.
const VALUED: &[&str] = &[
    "--color",
    "-p",
    "--package",
    "--exclude",
    "--bin",
    "--example",
    "--test",
    "--bench",
    "-F",
    "--features",
    "--build-jobs",
    "--cargo-profile",
    "--target",
    "--target-dir",
    "--manifest-path",
    "--cargo-message-format",
    "--config",
    "-R",
    "--rerun",
    "--run-ignored",
    "--partition",
    "--platform-filter",
    "-E",
    "--filterset",
    "-j",
    "--test-threads",
    "--retries",
    "--flaky-result",
    "--max-fail",
    "--debugger",
    "--tracer",
    "--no-tests",
    "--stress-count",
    "--stress-duration",
    "--failure-output",
    "--success-output",
    "--status-level",
    "--final-status-level",
    "--show-progress",
    "--max-progress-running",
    "--message-format",
    "--message-format-version",
    "--archive-file",
    "--archive-format",
    "--extract-to",
    "--cargo-metadata",
    "--workspace-remap",
    "--binaries-metadata",
    "--target-dir-remap",
    "--build-dir-remap",
    "--config-file",
    "--user-config-file",
    "--tool-config-file",
    "-P",
    "--profile",
];

/// The behaviours' binary, as a filterset.
const BEHAVIOURS: &str = "binary(forge)";

/// The nextest arguments for `args`: as given when they name the `packs` binary or hold no filter; else each
/// filterset narrowed to the behaviours (filtersets are unioned, so each one is), or the behaviours' filterset added
/// to name filters (nextest intersects those with it).
fn nextest_args(args: Vec<String>) -> Vec<String> {
    if args.iter().any(|a| a.contains("packs")) {
        return args;
    }
    let mut out = Vec::with_capacity(args.len() + 2);
    let (mut filtersets, mut names) = (0, 0);
    let mut after_dashes = false;
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        if after_dashes {
            names += usize::from(!arg.starts_with('-'));
            out.push(arg);
        } else if arg == "--" {
            after_dashes = true;
            out.push(arg);
        } else if arg == "-E" || arg == "--filterset" {
            filtersets += 1;
            out.push(arg);
            if let Some(expr) = iter.next() {
                out.push(format!("{BEHAVIOURS} and ({expr})"));
            }
        } else if let Some(expr) = arg.strip_prefix("--filterset=").or_else(|| arg.strip_prefix("-E")) {
            // `--filterset=<expr>`, `-E=<expr>`, `-E<expr>`
            let expr = expr.strip_prefix('=').unwrap_or(expr);
            filtersets += 1;
            out.push(format!("--filterset={BEHAVIOURS} and ({expr})"));
        } else if VALUED.contains(&arg.as_str()) {
            out.push(arg);
            out.extend(iter.next());
        } else {
            names += usize::from(!arg.starts_with('-'));
            out.push(arg);
        }
    }
    if filtersets == 0 && names > 0 {
        // Before any `--`, where options still count as options.
        let at = out.iter().position(|a| a == "--").unwrap_or(out.len());
        out.splice(at..at, ["-E".to_owned(), BEHAVIOURS.to_owned()]);
    }
    out
}

fn main() -> ExitCode {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let step = |args: &[String]| -> Result<(), ExitCode> {
        match Command::new(&cargo).args(args).status() {
            Ok(status) if status.success() => Ok(()),
            Ok(status) => Err(ExitCode::from(u8::try_from(status.code().unwrap_or(1)).unwrap_or(1))),
            Err(e) => {
                eprintln!("cargo t: cannot run cargo: {e}");
                Err(ExitCode::from(2))
            }
        }
    };
    // The binary under test and the schema generator s02_50 runs, both optimised (the `forge-test` profile).
    let build: Vec<String> = [
        "build",
        "--profile",
        "forge-test",
        "-p",
        "forge-cli",
        "-p",
        "forge-packs",
        "--bin",
        "claude-forge",
        "--example",
        "schemas",
    ]
    .map(String::from)
    .to_vec();
    let mut run: Vec<String> = ["nextest", "run", "-p", "forge-tests"].map(String::from).to_vec();
    run.extend(nextest_args(std::env::args().skip(1).collect()));
    match step(&build).and_then(|()| step(&run)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => code,
    }
}
