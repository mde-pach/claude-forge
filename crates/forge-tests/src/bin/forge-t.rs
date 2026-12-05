//! `cargo t [nextest args…]`: the one way to run Forge's tests. Builds the binary under test (`forge-cli`), then
//! runs both test binaries of `forge-tests` with nextest, passing the arguments on (`cargo t -E 'test(/^s09_/)'`,
//! `cargo t --profile ci`). A cargo alias cannot chain two commands, so this does.

// Running cargo is this program's job; see the fixture layer's crate root.
#![allow(clippy::disallowed_methods)]

use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let step = |args: &[String]| -> Result<(), ExitCode> {
        match Command::new(&cargo).args(args).status() {
            Ok(status) if status.success() => Ok(()),
            Ok(status) => Err(ExitCode::from(
                u8::try_from(status.code().unwrap_or(1)).unwrap_or(1),
            )),
            Err(e) => {
                eprintln!("cargo t: cannot run cargo: {e}");
                Err(ExitCode::from(2))
            }
        }
    };
    let build: Vec<String> = ["build", "-p", "forge-cli"].map(String::from).to_vec();
    let mut run: Vec<String> = ["nextest", "run", "-p", "forge-tests"]
        .map(String::from)
        .to_vec();
    run.extend(std::env::args().skip(1));
    match step(&build).and_then(|()| step(&run)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => code,
    }
}
