//! The reviewer's lifecycle and permission requests (09.86–09.98, 09.100). Only the level holding the duties
//! answers them.

use std::path::Path;

use forge_core::fs::PathError;
use forge_guard::Act;

use super::{Ctx, Decision, Effect, STORE, answered, failed};
use crate::hook::error::HookError;
use crate::hook::event::{Actor, AgentKind, Call, Tool};
use crate::hook::response::{AllowDeny, Pre, Response, Verdict};
use crate::hook::review::{
    self, AskPolicy, Asked, HandOut, REVIEW_ID_LEN, Reviewer, ReviewerEvent, read_answer, texts,
};
use crate::host::wire::reviewer_input;

fn deny(reason: &str) -> Decision {
    Decision::of(Response::Pre(Pre::Deny(reason.to_owned())))
}

/// The calling reviewer: its id and where it is.
fn caller<'a>(ctx: &Ctx<'a>) -> Option<(&'a str, &'a Reviewer)> {
    let Actor::Subagent { id, .. } = &ctx.env.actor else {
        return None;
    };
    Some((id, ctx.state.reviewers.get(id)?))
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

/// A reviewer's answer (09.92–09.94, 09.97): it settles the review it names.
fn answer(ctx: &Ctx<'_>, agent: &str, text: &str, how: Reply) -> Decision {
    let store = &ctx.scope.store;
    let mut effects = Vec::new();
    let settled = match read_answer(text) {
        Err(wrong) => Err(wrong),
        Ok(answer) => match answered(store.reviews(|all| review::settle(all, &answer)), &mut effects) {
            None => return Decision::none().with(effects),
            Some(None) => Err(review::wrong_review()),
            Some(Some(review)) => Ok((review, answer.verdict)),
        },
    };
    let response = match settled {
        Ok((review, verdict)) => {
            effects.push(Effect::Reviewer(agent.to_owned(), ReviewerEvent::Answered));
            effects.push(Effect::LogVerdict(format!(
                "{}\t{}\t{}\t{}\t{}\t{}",
                ctx.fixed.now,
                ctx.env.session,
                verdict.decision,
                review.facts.tool,
                review.facts.input,
                verdict.reason.replace(['\n', '\t'], " ")
            )));
            match how {
                Reply::Stop => Response::BlockSubagent(texts::RECORDED.to_owned()),
                Reply::Handback => Response::NoOpinion,
            }
        }
        Err(wrong) => {
            let now = store.reviewer(agent, ReviewerEvent::Refused(ctx.fixed.budgets.review_answers));
            match answered(now, &mut effects).flatten() {
                Some(Reviewer::Running { .. }) => reply(how, &wrong),
                Some(Reviewer::Closing | Reviewer::Ended) | None => Response::NoOpinion,
            }
        }
    };
    Decision::of(response).with(effects)
}

/// A call of a reviewer (09.87, 09.90–09.94, 09.96); `None` lets it through to the refusals and the policies. Past its
/// time only its answer is taken (09.91). `act`: what the call does.
pub(super) fn reviewer_call(ctx: &Ctx<'_>, call: &Call, act: &Act<'_>) -> Option<Decision> {
    let caller = caller(ctx);
    match caller {
        Some((_, Reviewer::Closing)) => return Some(deny(texts::RECORDED)),
        Some((_, r))
            if r.over_budget(ctx.fixed.now, ctx.fixed.budgets) && !matches!(call.tool, Tool::Handback { .. }) =>
        {
            return Some(deny(texts::TIME_UP));
        }
        _ => {}
    }
    match act {
        Act::Files(tool, _) if tool.edits() => return Some(deny(texts::NO_CHANGES)),
        Act::Undeclared(_) => return Some(deny(texts::NO_CHANGES)),
        Act::Files(..) | Act::Command(_) | Act::Other(_) => {}
    }
    match &call.tool {
        Tool::Handback { message } => Some(match caller {
            Some((agent, Reviewer::Running { .. })) => answer(ctx, agent, message, Reply::Handback),
            _ => Decision::none(),
        }),
        Tool::Message { .. } => Some(deny(texts::NO_MESSAGES)),
        Tool::Agent { kind: AgentKind::Reviewer } => Some(deny(texts::NO_REVIEWER)),
        Tool::Shell { .. }
        | Tool::Read { .. }
        | Tool::Edit { .. }
        | Tool::Server { .. }
        | Tool::Agent { kind: AgentKind::Other }
        | Tool::Other => None,
    }
}

/// The reviewer is called (09.87): the call goes through only with the prompt of a review left to answer, handed out
/// under an id drawn for it.
fn call_reviewer(ctx: &Ctx<'_>, call: &Call) -> Decision {
    let given = forge_core::random::hex(REVIEW_ID_LEN)
        .map_err(PathError::at(Path::new("the system's random source")))
        .map_err(HookError::from)
        .and_then(|id| {
            let given = HandOut { id: id.clone(), call: call.id.clone() };
            let facts = ctx.scope.store.reviews(|all| review::hand_out(all, ctx.state.turn.request(), given))?;
            Ok(facts.map(|facts| review::prompt(&id, &facts, ctx.fixed.budgets)))
        });
    match given {
        Ok(Some(prompt)) => Decision::of(Response::Pre(Pre::Rewrite(reviewer_input(&call.input, &prompt)))),
        Ok(None) => deny(texts::NO_REVIEW),
        Err(e) => deny(texts::NOT_GIVEN).with([failed(&e, STORE)]),
    }
}

/// A call of another agent the reviewer lifecycle answers (09.87, 09.96); `None` for every other call.
pub(super) fn main_call(ctx: &Ctx<'_>, call: &Call) -> Option<Decision> {
    match &call.tool {
        Tool::Agent { kind: AgentKind::Reviewer } => Some(call_reviewer(ctx, call)),
        Tool::Message { to: Some(to) } if ctx.state.reviewers.contains_key(to) => Some(deny(texts::NO_MESSAGES)),
        _ => None,
    }
}

/// SubagentStart (09.89).
pub(super) fn subagent_start(ctx: &Ctx<'_>) -> Decision {
    let Actor::Subagent { id, kind: AgentKind::Reviewer } = &ctx.env.actor else {
        return Decision::none();
    };
    if !ctx.scope.holds_duties() || !review::awaited(&ctx.state.reviews) {
        return Decision::none();
    }
    Decision::none().with([Effect::Reviewer(id.clone(), ReviewerEvent::Started(ctx.fixed.now))])
}

/// SubagentStop (09.92, 09.93, 09.98).
pub(super) fn subagent_stop(ctx: &Ctx<'_>, text: &str) -> Decision {
    if !ctx.scope.holds_duties() || !ctx.reviewer {
        return Decision::none();
    }
    match caller(ctx) {
        Some((agent, Reviewer::Running { .. })) => answer(ctx, agent, text, Reply::Stop),
        Some((agent, Reviewer::Closing)) => {
            Decision::none().with([Effect::Reviewer(agent.to_owned(), ReviewerEvent::Ended)])
        }
        Some((_, Reviewer::Ended)) | None => Decision::none(),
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
    let (decision, reason) = super::ask::ask_reviewer(ctx, call, &Asked::Permission, &mut effects)
        .unwrap_or_else(|| (AllowDeny::Deny, texts::review_needed()));
    Decision::of(Response::Verdict(Verdict { decision, reason })).with(effects)
}
