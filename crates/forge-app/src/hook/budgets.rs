//! Every cap of the session in one table (spec 09 Formats, "Budgets"). Coupled numbers are derived from each other:
//! the review budget is the `pre-tool` entry's timeout less a margin.

use std::time::Duration;

use forge_core::duration::{DAY, HOUR};

use crate::host::hooks::{POST_TOOL_TIMEOUT, PRE_TOOL_TIMEOUT};

/// Stop blocks per turn.
pub(crate) const STOP_BLOCKS: u32 = 3;
/// Files judged per call.
pub(crate) const EDIT_FILES: usize = 20;
/// After-edit lines given (findings, type errors).
pub(crate) const EDIT_LINES: TextCap = TextCap { lines: 20, chars: None };
/// Stop text.
pub(crate) const STOP_TEXT: TextCap = TextCap { lines: 40, chars: Some(6000) };
/// Characters of capabilities per event.
pub(crate) const CAPABILITY_CHARS: usize = 8000;
/// Entry lines of one catalogue given after an edit (05.101).
pub(crate) const CATALOGUE_LINES: usize = 40;
/// Characters kept per prompt.
pub(crate) const PROMPT_CHARS: usize = 8000;
/// Bytes of one file copied into a snapshot.
pub(crate) const COPY_BYTES: u64 = 1 << 20;
/// The Bash snapshot.
pub(crate) const BASH_SNAPSHOT: Duration = Duration::from_secs(3);
/// A review: the `pre-tool` timeout less a margin.
pub(crate) const REVIEW: Duration = PRE_TOOL_TIMEOUT.saturating_sub(Duration::from_secs(10));
/// Review answers refused before the review ends.
pub(crate) const REVIEW_ANSWERS: u32 = 3;
/// Files created and files changed given to the reviewer, each.
pub(crate) const REVIEWER_FACTS: usize = 20;
/// Notes kept per repository.
pub(crate) const NOTES: usize = 50;
/// Bash snapshots kept.
pub(crate) const BASH_SWEEP: Duration = Duration::from_secs(DAY);
/// Held findings kept.
pub(crate) const HELD_SWEEP: Duration = Duration::from_secs(HOUR);
/// Other sessions' stores kept.
pub(crate) const SESSION_SWEEP: Duration = Duration::from_secs(3 * DAY);
/// SessionStart context lines.
pub(crate) const START_LINES: usize = 20;
/// Changed paths listed at SessionStart.
pub(crate) const START_PATHS: usize = 10;
/// Commits listed at SessionStart.
pub(crate) const START_COMMITS: usize = 5;
/// Characters of one commit line at SessionStart.
pub(crate) const COMMIT_CHARS: usize = 72;
/// Characters of a notification's message.
pub(crate) const NOTIFICATION_CHARS: usize = 200;
/// How long a type-service question after an edit may take.
pub(crate) const TYPES_ANSWER: Duration = Duration::from_secs(120);
/// How long `post-tool-types` waits for the call's `post-tool` to collect the files a command changed.
pub(crate) const POST_TOOL_WAIT: Duration = POST_TOOL_TIMEOUT;
/// How long SessionStart waits for a type service it started to answer, to register the session.
pub(crate) const TYPES_START: Duration = Duration::from_secs(5);

/// A cap on text the agent reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TextCap {
    /// Lines.
    pub lines: usize,
    /// Characters, when capped.
    pub chars: Option<usize>,
}

impl TextCap {
    /// `text` cut to the cap; `(<n> more lines)` last when lines were cut.
    pub(crate) fn apply(&self, text: &str) -> String {
        let lines: Vec<&str> = text.lines().collect();
        let mut out: Vec<&str> = Vec::new();
        let mut used = 0usize;
        for l in &lines {
            if out.len() >= self.lines || self.chars.is_some_and(|c| used + l.len() + 1 > c) {
                break;
            }
            used += l.len() + 1;
            out.push(l);
        }
        let left = lines.len() - out.len();
        let mut s = out.join("\n");
        if left > 0 {
            s.push_str(&format!("\n({left} more lines)"));
        }
        s
    }
}
