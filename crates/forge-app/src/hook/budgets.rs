//! Every cap of the session in one table (spec 09 Formats, "Budgets"). Coupled numbers are derived from each other:
//! the review budget is the `pre-tool` entry's timeout less a margin.

use std::time::Duration;

/// A cap on text the agent reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextCap {
    /// Lines.
    pub lines: usize,
    /// Characters, when capped.
    pub chars: Option<usize>,
}

impl TextCap {
    /// `text` cut to the cap; `(<n> more lines)` last when lines were cut.
    pub fn apply(&self, text: &str) -> String {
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

/// The session's budgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budgets {
    /// Stop blocks per turn.
    pub stop_blocks: u32,
    /// Files judged per call.
    pub edit_files: usize,
    /// After-edit lines given (findings, type errors).
    pub edit_lines: TextCap,
    /// Stop text.
    pub stop_text: TextCap,
    /// Characters of capabilities per event.
    pub capability_chars: usize,
    /// Entry lines of one catalogue given after an edit (05.101).
    pub catalogue_lines: usize,
    /// Characters kept per prompt.
    pub prompt_chars: usize,
    /// Bytes of one file copied into a snapshot.
    pub copy_bytes: u64,
    /// The Bash snapshot.
    pub bash_snapshot: Duration,
    /// A review.
    pub review: Duration,
    /// Review answers refused before the review ends.
    pub review_answers: u32,
    /// Files created and files changed given to the reviewer, each.
    pub reviewer_facts: usize,
    /// Notes kept per repository.
    pub notes: usize,
    /// Bash snapshots kept.
    pub bash_sweep: Duration,
    /// Held findings kept.
    pub held_sweep: Duration,
    /// Other sessions' stores kept.
    pub session_sweep: Duration,
    /// SessionStart context lines.
    pub start_lines: usize,
    /// Changed paths listed at SessionStart.
    pub start_paths: usize,
    /// Commits listed at SessionStart.
    pub start_commits: usize,
    /// Characters of one commit line at SessionStart.
    pub commit_chars: usize,
    /// Characters of a notification's message.
    pub notification_chars: usize,
    /// How long a type-service question after an edit may take.
    pub types_answer: Duration,
    /// How long `post-tool-types` waits for the call's `post-tool` to collect the files a command changed.
    pub post_tool_wait: Duration,
    /// How long SessionStart waits for a type service it started to answer, to register the session.
    pub types_start: Duration,
}

/// The `pre-tool` entry's timeout (spec 09 Formats, "Hook entries").
const PRE_TOOL_TIMEOUT: Duration = Duration::from_secs(180);
/// The `post-tool` entry's timeout.
const POST_TOOL_TIMEOUT: Duration = Duration::from_secs(60);
/// What a review leaves of the `pre-tool` timeout.
const REVIEW_MARGIN: Duration = Duration::from_secs(10);
const HOUR: u64 = 3600;
const DAY: u64 = 24 * HOUR;

impl Budgets {
    /// Spec 09's table.
    pub const SPEC: Budgets = Budgets {
        stop_blocks: 3,
        edit_files: 20,
        edit_lines: TextCap { lines: 20, chars: None },
        stop_text: TextCap { lines: 40, chars: Some(6000) },
        capability_chars: 8000,
        catalogue_lines: 40,
        prompt_chars: 8000,
        copy_bytes: 1 << 20,
        bash_snapshot: Duration::from_secs(3),
        review: PRE_TOOL_TIMEOUT.saturating_sub(REVIEW_MARGIN),
        review_answers: 3,
        reviewer_facts: 20,
        notes: 50,
        bash_sweep: Duration::from_secs(DAY),
        held_sweep: Duration::from_secs(HOUR),
        session_sweep: Duration::from_secs(3 * DAY),
        start_lines: 20,
        start_paths: 10,
        start_commits: 5,
        commit_chars: 72,
        notification_chars: 200,
        types_answer: Duration::from_secs(120),
        post_tool_wait: POST_TOOL_TIMEOUT,
        types_start: Duration::from_secs(5),
    };
}
