//! What a tool printed, as Forge reads it: escape sequences removed first (06.46).

use std::time::SystemTime;

use forge_core::pattern::{self, Fixed};
use forge_core::world::proc::{ExitStatus, ProcOutput};
use forge_packs::model::reading::Fields;

/// Removes terminal escape sequences: CSI (colours, cursor moves) and OSC (hyperlinks, titles), 06.46.
pub fn strip_ansi(text: &str) -> String {
    static ESCAPE: Fixed = pattern::fixed(r"\x1b\[[0-?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[@-Z\\-_]");
    ESCAPE.replace_all(text, "").into_owned()
}

/// One finished run of a tool: its status and its output, cleaned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolOutput {
    /// How it ended.
    pub status: ExitStatus,
    /// Its standard output, without escape sequences.
    pub stdout: String,
    /// Its standard error, without escape sequences.
    pub stderr: String,
    /// When the run started: a report written before is not its own (06.170); `None`: a server answered.
    pub began: Option<SystemTime>,
    /// The findings a running server answered with, field by field, in place of a run of its command line (06.155).
    pub answered: Option<Vec<Fields>>,
}

impl ToolOutput {
    /// Cleans a process's output.
    pub fn of(out: &ProcOutput) -> ToolOutput {
        ToolOutput {
            status: out.status,
            stdout: strip_ansi(&out.stdout_text()),
            stderr: strip_ansi(&out.stderr_text()),
            began: Some(out.began),
            answered: None,
        }
    }

    /// What a server's answer gives in place of a run that printed `stdout`: the findings it `answered` with, and the
    /// status of a run that `failed`.
    pub(crate) fn answer(stdout: String, answered: Option<Vec<Fields>>, failed: bool) -> ToolOutput {
        ToolOutput {
            status: ExitStatus::Exited(i32::from(failed)),
            stdout,
            stderr: String::new(),
            began: None,
            answered,
        }
    }

    /// Standard output then standard error, as lines are matched (06.75).
    pub fn both(&self) -> String {
        match (self.stdout.is_empty(), self.stderr.is_empty()) {
            (_, true) => self.stdout.clone(),
            (true, false) => self.stderr.clone(),
            (false, false) => {
                let sep = if self.stdout.ends_with('\n') { "" } else { "\n" };
                format!("{}{sep}{}", self.stdout, self.stderr)
            }
        }
    }

    /// The exit code, when it exited.
    pub fn code(&self) -> Option<i32> {
        match self.status {
            ExitStatus::Exited(c) => Some(c),
            ExitStatus::Signalled(_) | ExitStatus::TimedOut => None,
        }
    }
}
