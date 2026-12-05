//! What a policy says about a call, and the one function combining every answer (spec 04.90, 09.41; R0
//! resolution 19): deny wins over ask, ask over no opinion, whatever the order the answers come in; the reason is
//! that of the first answer, in id order, whose decision is the answer.

use std::fmt;

use forge_core::ids::{RuleId, ToolId};
pub use forge_packs::model::items::Decision;

/// The reason the agent reads (04.91): the entry's reason (or its policy's description), followed by
/// ` Here: <detail>.` when a decider found a detail. It never names a rule id or Forge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reason {
    /// The entry's reason, or its policy's description.
    pub text: String,
    /// What a decider found here.
    pub detail: Option<String>,
}

impl Reason {
    /// A reason with no detail.
    pub fn new(text: impl Into<String>) -> Reason {
        Reason {
            text: text.into(),
            detail: None,
        }
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self
            .detail
            .as_deref()
            .map(|d| d.trim_end_matches('.'))
            .filter(|d| !d.is_empty())
        {
            Some(d) => write!(f, "{} Here: {d}.", self.text.trim_end()),
            None => f.write_str(&self.text),
        }
    }
}

/// Who answered. The order of origins is the order 04.90 picks a reason in: policies (and rules) by id, then tools.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Origin {
    /// A policy, or a rule the hook decides for (rule and policy ids share one namespace).
    Item(RuleId),
    /// A tool's server facet refusing one of its tools (09.49).
    Tool(ToolId),
}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Origin::Item(id) => write!(f, "{id}"),
            Origin::Tool(id) => write!(f, "tool {id}"),
        }
    }
}

/// One answer that decides a call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    /// Deny or ask.
    pub decision: Decision,
    /// Who answered: for the person and the logs, never for the agent.
    pub origin: Origin,
    /// Why, for the agent.
    pub reason: Reason,
    /// The question a reviewer answers for an ask nobody is there for (04.92).
    pub review: Option<String>,
}

/// The combined answer on a call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// No opinion: Claude Code's own permissions decide.
    NoOpinion,
    /// Decided.
    Decided(Verdict),
}

impl Answer {
    /// The verdict, when there is one.
    pub fn verdict(&self) -> Option<&Verdict> {
        match self {
            Answer::NoOpinion => None,
            Answer::Decided(v) => Some(v),
        }
    }
}

/// How strong a decision is: deny over ask.
fn strength(d: Decision) -> u8 {
    match d {
        Decision::Deny => 2,
        Decision::Ask => 1,
    }
}

/// The one precedence (04.90): deny over ask over no opinion; among answers of the winning decision, the first
/// by origin. The result does not depend on the order of `verdicts`.
pub fn precedence(verdicts: impl IntoIterator<Item = Verdict>) -> Answer {
    verdicts
        .into_iter()
        .min_by(|a, b| {
            strength(b.decision)
                .cmp(&strength(a.decision))
                .then_with(|| a.origin.cmp(&b.origin))
        })
        .map_or(Answer::NoOpinion, Answer::Decided)
}
