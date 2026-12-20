//! Where an ask goes (09.80–09.88): denied to the reviewer itself, to the person, or to the reviewer, whose
//! settled verdict answers it once kept.

use super::{Ctx, Effect, ReviewChange};
use crate::hook::event::Call;
use crate::hook::response::{AllowDeny, Pre, Response};
use crate::hook::review::{AskKey, AskPolicy, Asked, PromptFacts, Review, ReviewState, prompt, texts};
use forge_guard::Verdict;

/// The files the turn created and changed, for the reviewer (09.88).
fn turn_files(ctx: &Ctx<'_>) -> (Vec<String>, Vec<String>) {
    let Ok(now) = ctx.ports.status() else {
        return (Vec::new(), Vec::new());
    };
    let before = ctx.state.turn.base().map(|b| &b.uncommitted);
    let (mut created, mut changed) = (Vec::new(), Vec::new());
    for (path, blob) in &now.dirty {
        if before.is_some_and(|b| b.contains_key(path)) || blob.is_none() {
            continue;
        }
        if now.untracked.contains(path) { created.push(path.clone()) } else { changed.push(path.clone()) }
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

/// An ask routed to the reviewer (09.82–09.85, 09.86): the settled verdict and its text when one is kept for its
/// key; else `None`, the review queued once per key (its prompt names the turn's `files`, created and changed).
pub(super) fn ask_reviewer(
    ctx: &Ctx<'_>,
    call: &Call,
    asked: &Asked<'_>,
    files: impl FnOnce() -> (Vec<String>, Vec<String>),
    effects: &mut Vec<Effect>,
) -> Option<(AllowDeny, String)> {
    let request = ctx.state.turn.request();
    let key = AskKey::of(asked, &call.name, &call.input, request);
    if let Some(v) = ctx.state.verdicts.get(&key) {
        return Some((v.decision, texts::settled(&v.reason)));
    }
    if !ctx.state.reviews.iter().any(|r| r.key == key) {
        let (created, changed) = files();
        let repository = ctx.scope.root().display().to_string();
        let facts = PromptFacts {
            repository: &repository,
            tool: &call.name,
            input: &call.input,
            concern: asked.concern(),
            question: asked.question(),
            request,
            created: &created,
            changed: &changed,
        };
        effects.push(Effect::Review(ReviewChange::Add(Review {
            key,
            prompt: prompt(&facts, ctx.fixed.budgets),
            tool: call.name.clone(),
            input: call.input.clone(),
            state: ReviewState::Waiting { since: ctx.fixed.now },
        })));
    }
    None
}
