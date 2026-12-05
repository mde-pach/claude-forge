//! A long-lived child with piped standard streams (a language server, an MCP server): started through forge-core's
//! [`Proc::spawn_piped`], its stderr forwarded where the supervisor wants it.

use std::io::Write;
use std::path::PathBuf;
use std::process::{ChildStdin, ChildStdout};
use std::time::{Duration, Instant};

use forge_core::world::proc::{Invocation, PipedChild, Proc, ProcError};

/// Where a supervised child's standard error goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stderr {
    /// Appended to this log (06.122).
    Log(PathBuf),
    /// This process's own (an MCP server's, which Claude Code keeps in its MCP log).
    Inherit,
}

/// A started child: its standard input and output, and its process (its group killed when dropped).
#[derive(Debug)]
pub struct Piped {
    /// Its standard input.
    pub stdin: ChildStdin,
    /// Its standard output.
    pub stdout: ChildStdout,
    /// Its process.
    pub process: PipedChild,
}

/// Starts `inv` with piped stdin and stdout, in its own process group; its stderr is copied to `stderr`.
pub fn spawn(proc: &Proc, inv: &Invocation, stderr: &Stderr) -> Result<Piped, ProcError> {
    let mut process = proc.spawn_piped(inv)?;
    let (Some(stdin), Some(stdout)) = (process.take_stdin(), process.take_stdout()) else {
        let source = std::io::Error::other("its standard streams were not piped");
        return Err(ProcError::Spawn { program: inv.program().display().to_string(), source });
    };
    if let Some(mut from) = process.take_stderr() {
        let mut to: Box<dyn Write + Send> = match stderr {
            Stderr::Inherit => Box::new(std::io::stderr()),
            Stderr::Log(path) => {
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                match std::fs::OpenOptions::new().create(true).append(true).open(path) {
                    Ok(f) => Box::new(f),
                    Err(_) => Box::new(std::io::sink()),
                }
            }
        };
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut from, &mut to);
        });
    }
    Ok(Piped { stdin, stdout, process })
}

/// Whether `process` has exited (reaped when it has; a lost child counts as exited).
pub fn exited(process: &mut PipedChild) -> bool {
    !matches!(process.try_wait(), Ok(None))
}

/// Ends a child: waits up to `grace` for it to exit by itself, then kills its group.
pub fn end(process: &mut PipedChild, grace: Duration, poll: Duration) {
    let until = Instant::now() + grace;
    while Instant::now() < until {
        if exited(process) {
            return;
        }
        std::thread::sleep(poll);
    }
    process.kill();
}
