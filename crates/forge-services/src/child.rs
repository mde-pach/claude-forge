//! A long-lived child with piped standard streams (a language server, an MCP server): the port it is started
//! through, and the handle the supervisors hold.
//!
//! forge-core's `Proc` runs a process to its end or detached; a supervised child needs its stdin and stdout for its
//! whole life. [`Spawner`] is that port: the composition root passes forge-core's implementation (see README,
//! "Needs from forge-core"); this crate never builds a `Command` (PLAN §6 rule 6).

use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use forge_core::world::proc::{Invocation, ProcError};

/// Where a supervised child's standard error goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stderr {
    /// Appended to this log (06.122).
    Log(PathBuf),
    /// This process's own (an MCP server's, which Claude Code keeps in its MCP log).
    Inherit,
}

/// A running child's process, as its supervisor sees it.
pub trait Process: Send {
    /// Its process id.
    fn id(&self) -> u32;
    /// Whether it has exited (reaped when it has).
    fn exited(&mut self) -> bool;
    /// Kills it (its process group) and reaps it.
    fn kill(&mut self);
}

/// A started child: its standard input and output, and its process.
pub struct Piped {
    /// Its standard input.
    pub stdin: Box<dyn Write + Send>,
    /// Its standard output.
    pub stdout: Box<dyn Read + Send>,
    /// Its process.
    pub process: Box<dyn Process>,
}

impl std::fmt::Debug for Piped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Piped").field("pid", &self.process.id()).finish_non_exhaustive()
    }
}

/// Starts a long-lived child with piped stdin and stdout, in its own process group, with Forge's environment
/// snapshot changed by the invocation.
pub trait Spawner: Send + Sync {
    /// Starts `inv`.
    fn spawn(&self, inv: &Invocation, stderr: &Stderr) -> Result<Piped, ProcError>;
}

/// Ends a child: waits up to `grace` for it to exit by itself, then kills it.
pub fn end(process: &mut dyn Process, grace: Duration, poll: Duration) {
    let until = Instant::now() + grace;
    while Instant::now() < until {
        if process.exited() {
            return;
        }
        std::thread::sleep(poll);
    }
    process.kill();
}
