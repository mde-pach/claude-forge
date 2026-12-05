//! Stop (09.69–09.79): the turn's transition, with the run asked for only when nothing settles the stop first.

use super::events::applied_project;
use super::{Ctx, Decision, Effect, TurnView, failed};
use crate::event::Continuing;
use crate::response::Response;
use crate::turn::{StopInput, on_stop};

/// Stop.
pub(super) fn stop(ctx: &Ctx<'_>, continuing: Continuing) -> Decision {
    if applied_project(ctx).is_none() {
        return Decision::none();
    }
    let tree = match ctx.ports.status() {
        Ok(s) => s.tree_hash(),
        Err(e) => {
            return Decision::none()
                .with([failed(&e, "The Stop check could not read the working tree")]);
        }
    };
    let input = StopInput {
        continuing,
        tree: &tree,
        budgets: ctx.fixed.budgets,
    };
    let approved = ctx.state.turn.approved();
    let step = on_stop(ctx.state.turn.clone(), input, |base, advice| {
        ctx.ports.turn_end(TurnView {
            base,
            advice,
            approved: &approved,
        })
    });
    let response = step.block.map_or(Response::NoOpinion, Response::Block);
    let mut effects: Vec<Effect> = step.notes.into_iter().map(Effect::Note).collect();
    effects.push(Effect::SetTurn(step.turn));
    Decision::of(response).with(effects)
}
