//! What a tool printed, as Forge reads it: escape sequences removed first (06.46).

use std::sync::OnceLock;

use forge_core::world::proc::{ExitStatus, ProcOutput};

/// Removes terminal escape sequences: CSI (colours, cursor moves) and OSC (hyperlinks, titles), 06.46.
pub fn strip_ansi(text: &str) -> String {
    static RE: OnceLock<Option<regex::Regex>> = OnceLock::new();
    let Some(re) = RE
        .get_or_init(|| {
            regex::Regex::new(
                r"\x1b\[[0-?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[@-Z\\-_]",
            )
            .ok()
        })
        .as_ref()
    else {
        return text.to_owned();
    };
    re.replace_all(text, "").into_owned()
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
}

impl ToolOutput {
    /// Cleans a process's output.
    pub fn of(out: &ProcOutput) -> ToolOutput {
        ToolOutput {
            status: out.status,
            stdout: strip_ansi(&out.stdout_text()),
            stderr: strip_ansi(&out.stderr_text()),
        }
    }

    /// Standard output then standard error, as lines are matched (06.75).
    pub fn both(&self) -> String {
        match (self.stdout.is_empty(), self.stderr.is_empty()) {
            (_, true) => self.stdout.clone(),
            (true, false) => self.stderr.clone(),
            (false, false) => {
                let sep = if self.stdout.ends_with('\n') {
                    ""
                } else {
                    "\n"
                };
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
