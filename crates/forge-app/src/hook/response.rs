//! What one hook process answers (spec 09 "Response"), before [`crate::host::wire`] writes it as Claude Code reads it.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A PreToolUse answer that decides.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Pre {
    /// Allow, with a reason.
    Allow(String),
    /// Deny, with a reason.
    Deny(String),
    /// Ask the person, with a reason.
    Ask(String),
    /// Allow with the tool input replaced.
    Rewrite(Value),
}

/// A verdict: a reviewer's, or one already reached for the same ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::Display, strum::EnumString)]
#[serde(rename_all = "lowercase")]
#[strum(serialize_all = "lowercase")]
pub(crate) enum AllowDeny {
    /// Allow.
    Allow,
    /// Deny.
    Deny,
}

/// A verdict with its reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Verdict {
    /// Allow or deny.
    pub decision: AllowDeny,
    /// Why.
    pub reason: String,
}

/// The answer of one hook process (spec 09 Formats, "Responses").
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Response {
    /// Nothing.
    NoOpinion,
    /// A PreToolUse decision.
    Pre(Pre),
    /// Text for the agent (`additionalContext` of the event at hand).
    Context(String),
    /// Context for the agent and a message for the person, either or both (SessionStart, UserPromptSubmit).
    Told {
        /// For the agent.
        context: Option<String>,
        /// For the person.
        message: Option<String>,
    },
    /// Keep the main agent working (Stop).
    Block(String),
    /// Keep a subagent working (SubagentStop).
    BlockSubagent(String),
    /// A permission request's verdict.
    Verdict(Verdict),
    /// A terminal sequence (Notification).
    Terminal(String),
    /// Text that wakes the agent after an asynchronous check (`post-tool-types`): stderr, exit 2.
    Wake(String),
}

impl Response {
    /// Context, or no opinion when there is no text.
    pub(crate) fn context(text: Option<String>) -> Response {
        match text {
            Some(t) if !t.trim().is_empty() => Response::Context(t),
            _ => Response::NoOpinion,
        }
    }
}
