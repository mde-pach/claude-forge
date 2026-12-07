//! `cargo t [nextest args…]`: the one way to run Forge's tests. Builds the binary under test (`forge-cli`, with the
//! optimised `forge-test` profile), clears what earlier runs left behind, then runs the workspace's tests with
//! nextest. A cargo alias cannot chain two commands, so this does.
//!
//! With no argument, every test runs, both test binaries included: `forge` (the behaviours) and `packs` (every pack
//! case, from one full `forge pack test`, which listing the `packs` binary starts in the background). Any argument
//! selects the behaviours' binary (`--test forge`) and goes to nextest as it is, so that a filter never starts the
//! full pack test; unless an argument names the `packs` binary (`--test packs`, or `binary(packs)` in a filterset),
//! when the arguments alone select. The profile is nextest's: `NEXTEST_PROFILE=ci cargo t`, or `--profile ci`.

// Running cargo is this program's job; see the fixture layer's crate root.
#![allow(clippy::disallowed_methods)]

use std::process::{Command, ExitCode};

/// Whether the arguments name the `packs` test binary.
fn names_packs(args: &[String]) -> bool {
    args.windows(2).any(|w| w[0] == "--test" && w[1] == "packs")
        || args.iter().any(|a| a == "--test=packs" || a.contains("binary(packs)"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let step = |args: &[&str]| -> Result<(), ExitCode> {
        match Command::new(&cargo).args(args).status() {
            Ok(status) if status.success() => Ok(()),
            Ok(status) => Err(ExitCode::from(u8::try_from(status.code().unwrap_or(1)).unwrap_or(1))),
            Err(e) => {
                eprintln!("cargo t: cannot run cargo: {e}");
                Err(ExitCode::from(2))
            }
        }
    };
    forge_tests::paths::clear_old_runs();
    let mut run = vec!["nextest", "run", "--workspace"];
    if !args.is_empty() && !names_packs(&args) {
        run.extend(["--test", "forge"]);
    }
    run.extend(args.iter().map(String::as_str));
    // The binary under test, optimised (the `forge-test` profile).
    match step(&["build", "--profile", "forge-test", "-p", "forge-cli", "--bin", "claude-forge"])
        .and_then(|()| step(&run))
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => code,
    }
}
