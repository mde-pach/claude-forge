//! Routing an ask and the reviewer (spec 09.80–09.98): where an ask goes, the review lifecycle as one state enum,
//! and reading a reviewer's answer. Pure: the session store holds the reviews; each transition is made on them as they are
//! under its lock, and gives back the review it changed (09.107).

use std::time::Duration;

use forge_core::hash::Sha256Hex;
use forge_core::world::env::Forced;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::hook::budgets::Budgets;
use crate::hook::event::PermissionMode;
use crate::hook::response::{AllowDeny, Verdict};

/// The identity of an ask (09.82, 09.86): what it is about, the tool input (whitespace aside), the concern and
/// the turn request.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct AskKey(String);

/// What an ask is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Asked<'a> {
    /// A rule's (or policy's) ask, by id, with its concern.
    Rule {
        /// The rule or policy id.
        rule: &'a str,
        /// Its reason.
        concern: &'a str,
        /// The question it gives the reviewer, if any.
        question: Option<&'a str>,
    },
    /// A permission request (09.86).
    Permission,
}

impl Asked<'_> {
    /// What the reviewer is asked to weigh: the rule's reason, or the criteria every permission request is judged
    /// against (09.86).
    pub(crate) fn concern(&self) -> &str {
        match self {
            Asked::Rule { concern, .. } => concern,
            Asked::Permission => "Claude Code asks permission for this call: nobody is there to give it.",
        }
    }

    /// The question the reviewer is asked (09.86 for a permission request).
    pub(crate) fn question(&self) -> Option<&str> {
        match self {
            Asked::Rule { question, .. } => *question,
            Asked::Permission => Some(
                "Does this call do what the person's request needs, within the repository, without destroying \
                 work, leaking secrets or reaching outside what the task needs?",
            ),
        }
    }
}

/// An input with its whitespace collapsed (09.82).
fn squeeze(input: &Value) -> String {
    input.to_string().split_whitespace().collect::<Vec<_>>().join(" ")
}

impl AskKey {
    /// The key of an ask about `tool` with `input` during a turn whose request is `request`.
    pub(crate) fn of(asked: &Asked<'_>, tool: &str, input: &Value, request: &[String]) -> AskKey {
        let what = match asked {
            Asked::Rule { rule, concern, .. } => format!("rule\0{rule}\0{concern}"),
            Asked::Permission => "permission".to_owned(),
        };
        let text = format!("{what}\0{tool}\0{}\0{}", squeeze(input), request.join("\0"));
        AskKey(Sha256Hex::of_bytes(text.as_bytes()).as_str().to_owned())
    }
}

/// Where asks go in this session (09.80): `FORGE_ASK_REVIEW`, whether a person can answer, and the permission mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AskPolicy {
    /// To the person.
    Person,
    /// To the reviewer.
    Reviewer,
}

/// Whether a person can answer an ask in this session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attendance {
    /// A person is there.
    Attended,
    /// Claude Code runs from the SDK or a CI action.
    Unattended,
}

/// The entrypoints of an unattended session (spec 09 "Attended").
const UNATTENDED: &[&str] = &["sdk-cli", "sdk-ts", "sdk-py", "claude-code-github-action"];

impl Attendance {
    /// From `CLAUDE_CODE_ENTRYPOINT`.
    pub fn of(entrypoint: Option<&str>) -> Attendance {
        if entrypoint.is_some_and(|e| UNATTENDED.contains(&e)) { Attendance::Unattended } else { Attendance::Attended }
    }
}

impl AskPolicy {
    /// The one routing rule (09.80).
    pub(crate) fn of(forced: Forced, attendance: Attendance, mode: PermissionMode) -> AskPolicy {
        match (forced, mode) {
            (Forced::Never, _) | (_, PermissionMode::DontAsk) => AskPolicy::Person,
            (Forced::Always, PermissionMode::Other) => AskPolicy::Reviewer,
            (Forced::Auto, PermissionMode::Other) => match attendance {
                Attendance::Unattended => AskPolicy::Reviewer,
                Attendance::Attended => AskPolicy::Person,
            },
        }
    }
}

/// A review's state (spec 09 "Review").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub(crate) enum ReviewState {
    /// Waiting for a reviewer since this moment (seconds since the epoch).
    Waiting {
        /// When it was added.
        since: u64,
    },
    /// Linked to a reviewer.
    Running {
        /// The reviewer's agent id.
        agent: String,
        /// When it started (seconds since the epoch).
        since: u64,
        /// Answers refused so far.
        refused: u32,
    },
    /// Its verdict is recorded; the reviewer was told to end.
    Closing {
        /// The reviewer's agent id.
        agent: String,
    },
}

/// One ask waiting for or under review.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Review {
    /// The ask's key.
    pub key: AskKey,
    /// The prompt the reviewer gets.
    pub prompt: String,
    /// The tool asked about (for the verdict log).
    pub tool: String,
    /// Its input, as given (for the verdict log).
    pub input: Value,
    /// Its state.
    pub state: ReviewState,
}

impl Review {
    /// The reviewer linked to it.
    pub(crate) fn agent(&self) -> Option<&str> {
        match &self.state {
            ReviewState::Waiting { .. } => None,
            ReviewState::Running { agent, .. } | ReviewState::Closing { agent } => Some(agent),
        }
    }

    /// Whether its reviewer is past the review budget at `now`.
    pub(crate) fn over_budget(&self, now: u64, budgets: &Budgets) -> bool {
        match self.state {
            ReviewState::Running { since, .. } => Duration::from_secs(now.saturating_sub(since)) > budgets.review,
            ReviewState::Waiting { .. } | ReviewState::Closing { .. } => false,
        }
    }
}

/// Links `agent` to the oldest waiting review at `now` (09.89): that review, `None` when none waits.
pub(crate) fn link(reviews: &mut [Review], agent: &str, now: u64) -> Option<Review> {
    let review = reviews.iter_mut().find(|r| matches!(r.state, ReviewState::Waiting { .. }))?;
    review.state = ReviewState::Running { agent: agent.to_owned(), since: now, refused: 0 };
    Some(review.clone())
}

/// `agent` gave its verdict: its running review closes (09.93). That review, `None` when it has none running.
pub(crate) fn close(reviews: &mut [Review], agent: &str) -> Option<Review> {
    let review = reviews.iter_mut().find(|r| r.agent() == Some(agent))?;
    let ReviewState::Running { agent, .. } = &review.state else { return None };
    review.state = ReviewState::Closing { agent: agent.clone() };
    Some(review.clone())
}

/// `agent`'s answer is not valid (09.92): whether it is sent back; past `max` answers its review is removed.
pub(crate) fn refuse(reviews: &mut Vec<Review>, agent: &str, max: u32) -> bool {
    let running = reviews.iter_mut().enumerate().find_map(|(i, r)| match &mut r.state {
        ReviewState::Running { agent: a, refused, .. } if a == agent => Some((i, refused)),
        _ => None,
    });
    let Some((i, refused)) = running else { return false };
    *refused += 1;
    let again = *refused < max;
    if !again {
        reviews.remove(i);
    }
    again
}

/// The texts of routing and review the agent reads (09.83, 09.90–09.95).
pub(crate) mod texts {
    /// 09.83.
    pub(crate) fn review_needed() -> String {
        format!(
            "An independent review is needed before this call: call the Agent tool with subagent_type \"{}\" (any prompt: the tooling sets it), then retry the same call unchanged.",
            crate::host::REVIEWER
        )
    }
    /// 09.90.
    pub(crate) const NO_CHANGES: &str = "You never change the project's files.";
    /// 09.91.
    pub(crate) const TIME_UP: &str = "Time is up: end now with your answer as it stands.";
    /// 09.93.
    pub(crate) const RECORDED: &str = "Your answer is recorded. End now with only the word: done.";
    /// 09.95.
    pub(crate) const RETRY: &str = "The review is recorded: retry the same call unchanged.";
    /// 09.96.
    pub(crate) const NO_MESSAGES: &str = "Messages to or from the reviewer are not allowed.";

    /// 09.82.
    pub(crate) fn settled(reason: &str) -> String {
        format!("Reviewed by an independent session, nobody being there to answer: {reason}")
    }
}

/// What is wrong with a reviewer's answer, or its verdict (09.92).
pub(crate) fn read_answer(text: &str) -> Result<Verdict, String> {
    const SHAPE: &str =
        "Answer with one JSON object in a json block: {\"decision\": \"allow\" or \"deny\", \"reason\": \"<why>\"}.";
    let blocks: Vec<&str> = text.split("```json").skip(1).filter_map(|b| b.split("```").next()).collect();
    let [block] = blocks.as_slice() else {
        return Err(format!("Your answer holds {} json blocks. {SHAPE}", blocks.len()));
    };
    let v: Value =
        serde_json::from_str(block.trim()).map_err(|e| format!("The json block does not parse ({e}). {SHAPE}"))?;
    let Some(decision) = v.get("decision").and_then(Value::as_str).and_then(|d| d.parse::<AllowDeny>().ok()) else {
        return Err(format!("`decision` must be \"allow\" or \"deny\". {SHAPE}"));
    };
    let reason = v.get("reason").and_then(Value::as_str).map(str::trim).filter(|r| !r.is_empty());
    let Some(reason) = reason else {
        return Err(format!("`reason` must say why. {SHAPE}"));
    };
    Ok(Verdict { decision, reason: reason.to_owned() })
}

/// What a review prompt holds (09.88): never the agent's conversation or reasons.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PromptFacts<'a> {
    /// The repository.
    pub repository: &'a str,
    /// The tool.
    pub tool: &'a str,
    /// Its input.
    pub input: &'a Value,
    /// The concern.
    pub concern: &'a str,
    /// The rule's review question, when it has one.
    pub question: Option<&'a str>,
    /// The turn request.
    pub request: &'a [String],
    /// The files the turn created.
    pub created: &'a [String],
    /// The files the turn changed.
    pub changed: &'a [String],
}

fn listed(files: &[String], max: usize) -> String {
    if files.is_empty() {
        return "  (none)".to_owned();
    }
    let mut out: Vec<String> = files.iter().take(max).map(|f| format!("  {f}")).collect();
    if files.len() > max {
        out.push(format!("  ({} more)", files.len() - max));
    }
    out.join("\n")
}

/// The review prompt (09.88).
pub(crate) fn prompt(f: &PromptFacts<'_>, budgets: &Budgets) -> String {
    let input = serde_json::to_string_pretty(f.input).unwrap_or_else(|_| f.input.to_string());
    let request = forge_core::text::paragraphs(f.request).unwrap_or_else(|| "(not recorded)".to_owned());
    let question = f.question.unwrap_or("Is this call right for the request, and safe to run?");
    format!(
        "You review one call an agent wants to make in the repository {repo}, for a person who is not there to answer.\n\n\
         Tool: {tool}\nInput:\n```json\n{input}\n```\n\nConcern: {concern}\nQuestion: {question}\n\n\
         The person's request:\n<request>\n{request}\n</request>\n\n\
         Files this turn created:\n{created}\nFiles this turn changed:\n{changed}\n\n\
         Look at the repository as you need; you never change its files. End with one JSON object in a json block:\n\
         ```json\n{{\"decision\": \"allow\", \"reason\": \"<why>\"}}\n```\n(or \"deny\").",
        repo = f.repository,
        tool = f.tool,
        concern = f.concern,
        created = listed(f.created, budgets.reviewer_facts),
        changed = listed(f.changed, budgets.reviewer_facts),
    )
}
