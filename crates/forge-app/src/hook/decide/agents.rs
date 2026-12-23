//! The reviewer's lifecycle and permission requests (09.86–09.98, 09.100). Only the level holding the duties
//! answers them.

use super::{Ctx, Decision, Effect, ReviewChange, answered};
use crate::hook::event::{Actor, AgentKind, Call, Tool};
use crate::hook::response::{AllowDeny, Pre, Response, Verdict};
use crate::hook::review::{self, AskPolicy, Asked, Review, ReviewState, read_answer, texts};
use crate::host::wire::reviewer_input;
use forge_project::ServerTool;

fn deny(reason: &str) -> Decision {
    Decision::of(Response::Pre(Pre::Deny(reason.to_owned())))
}

/// The review linked to the calling reviewer.
fn my_review<'a>(ctx: &Ctx<'a>) -> Option<&'a Review> {
    let Actor::Subagent { id, .. } = &ctx.env.actor else {
        return None;
    };
    ctx.state.reviews.iter().find(|r| r.agent() == Some(id.as_str()))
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
fn answer(ctx: &Ctx<'_>, agent: &str, text: &str, how: Reply) -> Decision {
    let store = &ctx.scope.store;
    let mut effects = Vec::new();
    match read_answer(text) {
        Ok(verdict) => {
            let closed = answered(store.reviews(|all| review::close(all, agent)), &mut effects).flatten();
            let Some(review) = closed else {
                return Decision::none().with(effects);
            };
            let line = format!(
                "{}\t{}\t{}\t{}\t{}\t{}",
                ctx.fixed.now,
                ctx.env.session,
                verdict.decision,
                review.tool,
                review.input,
                verdict.reason.replace(['\n', '\t'], " ")
            );
            let response = match how {
                Reply::Stop => Response::BlockSubagent(texts::RECORDED.to_owned()),
                Reply::Handback => Response::NoOpinion,
            };
            effects.extend([Effect::Verdict(review.key, verdict), Effect::LogVerdict(line)]);
            Decision::of(response).with(effects)
        }
        Err(wrong) => {
            let max = ctx.fixed.budgets.review_answers;
            let again = answered(store.reviews(|all| review::refuse(all, agent, max)), &mut effects);
            let response = if again == Some(true) { reply(how, &wrong) } else { Response::NoOpinion };
            Decision::of(response).with(effects)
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
        Tool::Handback { message } => Some(match review.and_then(Review::agent) {
            Some(agent) => answer(ctx, agent, message, Reply::Handback),
            None => Decision::none(),
        }),
        Tool::Message { .. } => Some(deny(texts::NO_MESSAGES)),
        Tool::Edit { .. } => Some(deny(texts::NO_CHANGES)),
        Tool::Server { .. } if ctx.server_tool(call) == ServerTool::Read => None,
        Tool::Server { .. } => Some(deny(texts::NO_CHANGES)),
        Tool::Shell { .. } | Tool::Read { .. } | Tool::Agent { .. } | Tool::Other => None,
    }
}

/// A call of another agent the reviewer lifecycle answers (09.87, 09.96); `None` for every other call.
pub(super) fn main_call(ctx: &Ctx<'_>, call: &Call) -> Option<Decision> {
    match &call.tool {
        Tool::Agent { kind: AgentKind::Reviewer } => {
            let waiting = ctx.state.reviews.iter().find(|r| matches!(r.state, ReviewState::Waiting { .. }))?;
            Some(Decision::of(Response::Pre(Pre::Rewrite(reviewer_input(&call.input, &waiting.prompt)))))
        }
        Tool::Message { to: Some(to) } if ctx.state.reviewers.contains(to) => Some(deny(texts::NO_MESSAGES)),
        _ => None,
    }
}

/// SubagentStart (09.89).
pub(super) fn subagent_start(ctx: &Ctx<'_>) -> Decision {
    let Actor::Subagent { id, kind: AgentKind::Reviewer } = &ctx.env.actor else {
        return Decision::none();
    };
    if !ctx.scope.holds_duties() {
        return Decision::none();
    }
    let mut effects = Vec::new();
    let linked = ctx.scope.store.reviews(|all| review::link(all, id, ctx.fixed.now));
    if answered(linked, &mut effects).flatten().is_some() {
        effects.push(Effect::Reviewer(id.clone()));
    }
    Decision::none().with(effects)
}

/// SubagentStop (09.92, 09.93, 09.98).
pub(super) fn subagent_stop(ctx: &Ctx<'_>, text: &str) -> Decision {
    if !ctx.scope.holds_duties() || !ctx.reviewer {
        return Decision::none();
    }
    match my_review(ctx) {
        None => Decision::none(),
        Some(r) => match &r.state {
            ReviewState::Closing { .. } => Decision::none().with([Effect::Review(ReviewChange::Remove(r.key.clone()))]),
            ReviewState::Running { agent, .. } => answer(ctx, agent, text, Reply::Stop),
            ReviewState::Waiting { .. } => Decision::none(),
        },
    }
}

/// PermissionRequest (09.86, 09.100).
pub(super) fn permission(ctx: &Ctx<'_>, call: &Call) -> Decision {
    if !ctx.scope.holds_duties() {
        return Decision::none();
    }
    let policy = AskPolicy::of(ctx.fixed.settings.ask_review, ctx.fixed.settings.attendance, ctx.env.permission_mode);
    if policy == AskPolicy::Person {
        return Decision::none();
    }
    if ctx.reviewer {
        return Decision::of(Response::Verdict(Verdict {
            decision: AllowDeny::Deny,
            reason: texts::NO_CHANGES.to_owned(),
        }));
    }
    let mut effects = Vec::new();
    let (decision, reason) = super::ask::ask_reviewer(ctx, call, &Asked::Permission, Default::default, &mut effects)
        .unwrap_or_else(|| (AllowDeny::Deny, texts::review_needed()));
    Decision::of(Response::Verdict(Verdict { decision, reason })).with(effects)
}
