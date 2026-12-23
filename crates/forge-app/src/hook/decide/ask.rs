//! Where an ask goes (09.80–09.88): denied to the reviewer itself, to the person, or to the reviewer, whose
//! settled verdict answers it once kept.

use super::{Ctx, Effect, answered};
use crate::hook::event::Call;
use crate::hook::response::{AllowDeny, Pre, Response};
use crate::hook::review::{self, AskKey, AskPolicy, Asked, PromptFacts, Review, ReviewState, prompt, texts};
use forge_core::world::git::Tracking;
use forge_guard::Verdict;

/// The files the turn created and changed, for the reviewer (09.88).
fn turn_files(ctx: &Ctx<'_>) -> (Vec<String>, Vec<String>) {
    let Ok(now) = ctx.ports.status() else {
        return (Vec::new(), Vec::new());
    };
    let base = ctx.state.turn.base();
    let (mut created, mut changed) = (Vec::new(), Vec::new());
    for (path, now) in now.uncommitted {
        if now.blob.is_none() || base.is_some_and(|b| b.was_uncommitted(&path)) {
            continue;
        }
        match now.tracking {
            Tracking::Untracked => created.push(path),
            Tracking::Tracked => changed.push(path),
        }
    }
    (created, changed)
}

/// Where an ask goes (09.80–09.85).
pub(super) fn route(ctx: &Ctx<'_>, call: &Call, verdict: &Verdict, effects: &mut Vec<Effect>) -> Response {
    let reason = verdict.reason.to_string();
    if ctx.reviewer {
        return Response::Pre(Pre::Deny(reason));
    }
    let policy = AskPolicy::of(ctx.fixed.settings.ask_review, ctx.fixed.settings.attendance, ctx.env.permission_mode);
    let rule = verdict.origin.to_string();
    if policy == AskPolicy::Person {
        return Response::Pre(Pre::Ask(person_reason(ctx, &reason, verdict.review.as_deref(), &rule)));
    }
    let asked = Asked::Rule { rule: &rule, concern: &reason, question: verdict.review.as_deref() };
    Response::Pre(match ask_reviewer(ctx, call, &asked, || turn_files(ctx), effects) {
        Some((AllowDeny::Allow, text)) => Pre::Allow(text),
        Some((AllowDeny::Deny, text)) => Pre::Deny(text),
        None => Pre::Deny(texts::review_needed()),
    })
}

/// An ask's reason (09.81): the concern alone where the agent may read it (no person there); for a person, the
/// concern, the review question and the rule that asks, each on its line.
fn person_reason(ctx: &Ctx<'_>, concern: &str, review: Option<&str>, rule: &str) -> String {
    if ctx.fixed.settings.attendance != crate::hook::review::Attendance::Attended {
        return concern.to_owned();
    }
    let mut lines = vec![concern.to_owned()];
    lines.extend(review.map(str::to_owned));
    lines.push(crate::port::person_text(rule));
    lines.join("\n")
}

/// An ask routed to the reviewer (09.82–09.85, 09.86): the settled verdict and its text when its review is answered;
/// else `None`, its review waiting for a reviewer (its prompt names the turn's `files`, created and changed).
pub(super) fn ask_reviewer(
    ctx: &Ctx<'_>,
    call: &Call,
    asked: &Asked<'_>,
    files: impl FnOnce() -> (Vec<String>, Vec<String>),
    effects: &mut Vec<Effect>,
) -> Option<(AllowDeny, String)> {
    let request = ctx.state.turn.request();
    let key = AskKey::of(asked, &call.name, &call.input, request);
    let settled = review::verdict(&ctx.state.reviews, &key).cloned().or_else(|| {
        let (created, changed) = files();
        let repository = ctx.scope.root().display().to_string();
        let facts = PromptFacts {
            id: key.id(),
            repository: &repository,
            tool: &call.name,
            input: &call.input,
            concern: asked.concern(),
            question: asked.question(),
            request,
            created: &created,
            changed: &changed,
        };
        let review = Review {
            prompt: prompt(&facts, ctx.fixed.budgets),
            key,
            tool: call.name.clone(),
            input: call.input.clone(),
            state: ReviewState::Waiting,
        };
        answered(ctx.scope.store.reviews(|all| review::ask(all, review)), effects).flatten()
    })?;
    Some((settled.decision, texts::settled(&settled.reason)))
}
