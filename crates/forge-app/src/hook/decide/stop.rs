//! Stop (09.69–09.79): the turn's two transitions, before and after the run, which is asked for only when nothing
//! settles the stop first.

use super::events::applied_project;
use super::{Ctx, Decision, Effect, TurnView, answered, failed};
use crate::hook::event::Continuing;
use crate::hook::response::Response;
use crate::hook::turn::{StopInput, Stopping};
use forge_check::TurnStart;

/// Stop.
pub(super) fn stop(ctx: &Ctx<'_>, continuing: Continuing) -> Decision {
    if applied_project(ctx).is_none() {
        return Decision::none();
    }
    let tree = match ctx.ports.status() {
        Ok(s) => s.hash(),
        Err(e) => {
            return Decision::none().with([failed(&e, "The Stop check could not read the working tree")]);
        }
    };
    let input = StopInput { continuing, tree: &tree, budgets: ctx.fixed.budgets };
    let store = &ctx.scope.store;
    let mut effects = Vec::new();
    // held in the transition: a turn opened from then on leaves the copies to this run (09.36)
    let begun = store.turn(|t| {
        let stopping = t.stopping(input);
        let held = match &stopping {
            Stopping::Judge(turn) => turn.base().map(TurnStart::hold).transpose(),
            Stopping::Through(_) => Ok(None),
        };
        (stopping, held)
    });
    let (judged, _held) = match answered(begun, &mut effects) {
        Some((Stopping::Judge(turn), Ok(held))) => (turn, held),
        Some((Stopping::Judge(_), Err(e))) => {
            return Decision::none().with([failed(&e.into(), "The Stop check could not read the turn's start")]);
        }
        Some((Stopping::Through(note), _)) => return Decision::none().with(note.map(Effect::Note)),
        None => return Decision::none().with(effects),
    };
    let mut run = match ctx.ports.turn_end(TurnView::of(&judged)) {
        Ok(run) => Some(run),
        Err(e) => {
            effects.push(failed(&e, "The Stop check could not run"));
            None
        }
    };
    effects.extend(run.iter_mut().flat_map(|r| std::mem::take(&mut r.notes)).map(Effect::Note));
    let stopped = answered(store.turn(|t| t.stopped(input, &judged, run.as_mut())), &mut effects);
    let (block, note) = stopped.unwrap_or_default();
    effects.extend(note.map(Effect::Note));
    // A Stop that blocks puts the norm updates not told yet before its findings (05.13).
    let response = match block {
        Some(findings) => Response::Block(match super::norms::untold(ctx, &mut effects) {
            Some(norms) => format!("{norms}\n\n{findings}"),
            None => findings,
        }),
        None => Response::NoOpinion,
    };
    Decision::of(response).with(effects)
}
