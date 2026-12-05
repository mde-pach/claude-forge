//! The reviewer's lifecycle and permission requests (09.86–09.98, 09.100). Only the level holding the duties
//! answers them.

use super::pre::is_reviewer;
use super::{Ctx, Decision, Effect, ReviewChange};
use crate::cache::ServerTool;
use crate::event::{Actor, AgentKind, Call, Tool};
use crate::response::{AllowDeny, Pre, Response, Verdict};
use crate::review::{
    AskKey, AskPolicy, Asked, PromptFacts, Review, ReviewState, prompt, read_answer, texts,
};
use crate::wire::{is_reviewer_type, reviewer_input};

/// The criteria every permission request is judged against (09.86).
const PERMISSION_CONCERN: &str =
    "Claude Code asks permission for this call: nobody is there to give it.";
const PERMISSION_QUESTION: &str = "Does this call do what the person's request needs, within the repository, without \
    destroying work, leaking secrets or reaching outside what the task needs?";

fn deny(reason: &str) -> Decision {
    Decision::of(Response::Pre(Pre::Deny(reason.to_owned())))
}

/// The review linked to the calling reviewer.
fn my_review<'a>(ctx: &Ctx<'a>) -> Option<&'a Review> {
    let Actor::Subagent { id, .. } = &ctx.env.actor else {
        return None;
    };
    ctx.state
        .reviews
        .iter()
        .find(|r| r.agent() == Some(id.as_str()))
}

/// How a reviewer's answer is sent back: a SubagentStop block, or a hand-back's deny.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reply {
    Stop,
    Handback,
}

fn reply(how: Reply, text: &str) -> Response {
    match how {
        Reply::Stop => Response::BlockSubagent(text.to_owned()),
        Reply::Handback => Response::Pre(Pre::Deny(text.to_owned())),
    }
}

/// A reviewer's answer (09.92–09.94, 09.97).
fn answer(ctx: &Ctx<'_>, review: &Review, text: &str, how: Reply) -> Decision {
    let ReviewState::Running {
        agent,
        since,
        refused,
    } = &review.state
    else {
        return Decision::none();
    };
    match read_answer(text) {
        Ok(verdict) => {
            let line = format!(
                "{}\t{}\t{}\t{}\t{}\t{}",
                ctx.fixed.now,
                ctx.env.session,
                match verdict.decision {
                    AllowDeny::Allow => "allow",
                    AllowDeny::Deny => "deny",
                },
                review.tool,
                review.input,
                verdict.reason.replace(['\n', '\t'], " ")
            );
            let closing = Review {
                state: ReviewState::Closing {
                    agent: agent.clone(),
                },
                ..review.clone()
            };
            let response = match how {
                Reply::Stop => Response::BlockSubagent(texts::RECORDED.to_owned()),
                Reply::Handback => Response::NoOpinion,
            };
            Decision::of(response).with([
                Effect::Verdict(review.key.clone(), verdict),
                Effect::LogVerdict(line),
                Effect::Review(ReviewChange::Set(closing)),
            ])
        }
        Err(wrong) if refused + 1 >= ctx.fixed.budgets.review_answers => {
            let _ = (since, wrong);
            Decision::none().with([Effect::Review(ReviewChange::Remove(review.key.clone()))])
        }
        Err(wrong) => {
            let next = ReviewState::Running {
                agent: agent.clone(),
                since: *since,
                refused: refused + 1,
            };
            Decision::of(reply(how, &wrong)).with([Effect::Review(ReviewChange::Set(Review {
                state: next,
                ..review.clone()
            }))])
        }
    }
}

/// A call of a reviewer (09.90–09.94, 09.96); `None` lets it through to the refusals and the policies.
pub(super) fn reviewer_call(ctx: &Ctx<'_>, call: &Call) -> Option<Decision> {
    let review = my_review(ctx);
    match review.map(|r| &r.state) {
        Some(ReviewState::Closing { .. }) => return Some(deny(texts::RECORDED)),
        Some(ReviewState::Running { .. })
            if review.is_some_and(|r| r.over_budget(ctx.fixed.now, ctx.fixed.budgets)) =>
        {
            return Some(deny(texts::TIME_UP));
        }
        _ => {}
    }
    match &call.tool {
        Tool::Handback { message } => {
            Some(review.map_or_else(Decision::none, |r| answer(ctx, r, message, Reply::Handback)))
        }
        Tool::Message { .. } => Some(deny(texts::NO_MESSAGES)),
        Tool::Edit { .. } => Some(deny(texts::NO_CHANGES)),
        Tool::Server { server, tool, .. } => {
            match ctx.ports.plan().map(|p| p.server_tool(server, tool)) {
                Ok(ServerTool::Read) => None,
                _ => Some(deny(texts::NO_CHANGES)),
            }
        }
        Tool::Shell { .. } | Tool::Read { .. } | Tool::Agent { .. } | Tool::Other => None,
    }
}

/// A call of another agent the reviewer lifecycle answers (09.87, 09.96); `None` for every other call.
pub(super) fn main_call(ctx: &Ctx<'_>, call: &Call) -> Option<Decision> {
    match &call.tool {
        Tool::Agent { subagent_type } if is_reviewer_type(subagent_type.as_deref()) => {
            let waiting = ctx
                .state
                .reviews
                .iter()
                .find(|r| matches!(r.state, ReviewState::Waiting { .. }))?;
            Some(Decision::of(Response::Pre(Pre::Rewrite(reviewer_input(
                &call.input,
                &waiting.prompt,
            )))))
        }
        Tool::Message { to: Some(to) } if ctx.state.reviewers.contains(to) => {
            Some(deny(texts::NO_MESSAGES))
        }
        _ => None,
    }
}

/// SubagentStart (09.89).
pub(super) fn subagent_start(ctx: &Ctx<'_>) -> Decision {
    let Actor::Subagent {
        id,
        kind: AgentKind::Reviewer,
    } = &ctx.env.actor
    else {
        return Decision::none();
    };
    if !ctx.scope.holds_duties() {
        return Decision::none();
    }
    let Some(waiting) = ctx
        .state
        .reviews
        .iter()
        .find(|r| matches!(r.state, ReviewState::Waiting { .. }))
    else {
        return Decision::none();
    };
    let running = Review {
        state: ReviewState::Running {
            agent: id.clone(),
            since: ctx.fixed.now,
            refused: 0,
        },
        ..waiting.clone()
    };
    Decision::none().with([
        Effect::Reviewer(id.clone()),
        Effect::Review(ReviewChange::Set(running)),
    ])
}

/// SubagentStop (09.92, 09.93, 09.98).
pub(super) fn subagent_stop(ctx: &Ctx<'_>, text: &str) -> Decision {
    if !ctx.scope.holds_duties() || !is_reviewer(ctx) {
        return Decision::none();
    }
    match my_review(ctx) {
        None => Decision::none(),
        Some(r) => match &r.state {
            ReviewState::Closing { .. } => {
                Decision::none().with([Effect::Review(ReviewChange::Remove(r.key.clone()))])
            }
            ReviewState::Running { .. } => answer(ctx, r, text, Reply::Stop),
            ReviewState::Waiting { .. } => Decision::none(),
        },
    }
}

/// PermissionRequest (09.86, 09.100).
pub(super) fn permission(ctx: &Ctx<'_>, call: &Call) -> Decision {
    if !ctx.scope.holds_duties() {
        return Decision::none();
    }
    let policy = AskPolicy::of(
        ctx.fixed.settings.ask_review,
        ctx.fixed.settings.attendance,
        ctx.env.permission_mode,
    );
    if policy == AskPolicy::Person {
        return Decision::none();
    }
    if is_reviewer(ctx) {
        return Decision::of(Response::Verdict(Verdict {
            decision: AllowDeny::Deny,
            reason: texts::NO_CHANGES.to_owned(),
        }));
    }
    let request = ctx.state.turn.request();
    let key = AskKey::of(&Asked::Permission, &call.name, &call.input, request);
    if let Some(v) = ctx.state.verdicts.get(&key) {
        return Decision::of(Response::Verdict(Verdict {
            decision: v.decision,
            reason: texts::settled(&v.reason),
        }));
    }
    let mut effects = Vec::new();
    if !ctx.state.reviews.iter().any(|r| r.key == key) {
        let repository = ctx.scope.root().display().to_string();
        let facts = PromptFacts {
            repository: &repository,
            tool: &call.name,
            input: &call.input,
            concern: PERMISSION_CONCERN,
            question: Some(PERMISSION_QUESTION),
            request,
            created: &[],
            changed: &[],
        };
        effects.push(Effect::Review(ReviewChange::Add(Review {
            key,
            prompt: prompt(&facts, ctx.fixed.budgets),
            tool: call.name.clone(),
            input: call.input.clone(),
            state: ReviewState::Waiting {
                since: ctx.fixed.now,
            },
        })));
    }
    Decision::of(Response::Verdict(Verdict {
        decision: AllowDeny::Deny,
        reason: texts::REVIEW_NEEDED.to_owned(),
    }))
    .with(effects)
}
