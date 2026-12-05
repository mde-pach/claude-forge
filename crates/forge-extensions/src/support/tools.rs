//! Running a declared tool: the request's resolved command line, the extension's own operation arguments after it,
//! through the process port.

use forge_core::world::proc::{ExitStatus, Invocation};
use forge_sdk::Ports;
use forge_sdk::action::ActionRequest;

use super::ExtError;
use super::text::{last_line, strip_ansi};

/// What a tool run gave.
#[derive(Debug, Clone)]
pub(crate) struct Ran {
    /// The tool's id.
    pub(crate) tool: String,
    /// How it ended.
    pub(crate) status: ExitStatus,
    /// Its standard output.
    pub(crate) stdout: String,
    /// Its standard error.
    pub(crate) stderr: String,
}

impl Ran {
    /// Its exit code; `None` when a signal or the timeout ended it.
    pub(crate) fn code(&self) -> Option<i32> {
        match self.status {
            ExitStatus::Exited(c) => Some(c),
            ExitStatus::Signalled(_) | ExitStatus::TimedOut => None,
        }
    }

    /// Whether it exited with one of `codes`.
    pub(crate) fn exited_with(&self, codes: &[i32]) -> bool {
        self.code().is_some_and(|c| codes.contains(&c))
    }

    /// Standard output then standard error, colour codes removed.
    pub(crate) fn both(&self) -> String {
        let sep = if self.stdout.is_empty() || self.stdout.ends_with('\n') { "" } else { "\n" };
        strip_ansi(&format!("{}{sep}{}", self.stdout, self.stderr))
    }

    /// The failure of a run whose exit says nothing about the code: its last line of output.
    pub(crate) fn failed(&self) -> ExtError {
        let exit = match self.status {
            ExitStatus::Exited(c) => format!("exit {c}"),
            ExitStatus::Signalled(s) => format!("signal {s}"),
            ExitStatus::TimedOut => "timed out".to_owned(),
        };
        ExtError::ToolFailed { tool: self.tool.clone(), why: format!("{exit}: {}", last_line(&self.both())) }
    }
}

/// The declared tool `id`'s command line, to add the operation's arguments to.
pub(crate) fn invocation(req: &ActionRequest, id: &str) -> Result<Invocation, ExtError> {
    Ok(req.tool(id)?.invocation())
}

/// Runs `inv`, the invocation of the declared tool `id`.
pub(crate) fn run(ports: &Ports<'_>, id: &str, inv: &Invocation) -> Result<Ran, ExtError> {
    let out = ports.proc.run(inv)?;
    Ok(Ran { tool: id.to_owned(), status: out.status, stdout: out.stdout_text(), stderr: out.stderr_text() })
}
