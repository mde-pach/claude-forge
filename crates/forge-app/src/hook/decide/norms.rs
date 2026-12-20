//! Norm updates (05.11–05.13): what the agent is told, once per session, when the norms that hold differ from the
//! norms files the session started with. Retractions come first, then the packs that became active.

use forge_apply::desired::norms::Written;

use super::{Ctx, Effect};
use forge_project::PackNorms;

/// A pack's name as the agent reads it: the last segment of its id.
fn shown(pack: &str) -> &str {
    pack.rsplit('/').next().unwrap_or(pack)
}

/// Every update the session plan makes against the norms files, retractions first.
fn updates(packs: &[PackNorms], files: &Written) -> Vec<String> {
    let mut retracted = Vec::new();
    let mut added = Vec::new();
    for p in packs {
        let written = files.texts_of(&p.pack);
        match (p.active, written.is_empty()) {
            (false, false) => retracted.push(format!("This project no longer uses {}.", shown(&p.pack))),
            (true, false) => retracted.extend(
                written.iter().filter(|t| !p.holding.contains(t)).map(|t| format!("This no longer applies: {t}")),
            ),
            (true, true) if !p.holding.is_empty() => {
                added.push(format!("This project now uses {}:\n{}", shown(&p.pack), p.holding.join("\n")))
            }
            (true, true) | (false, true) => {}
        }
    }
    retracted.extend(added);
    retracted
}

/// The norm updates not told yet this session, as one text, and the effect remembering them.
pub(super) fn untold(ctx: &Ctx<'_>) -> (Option<String>, Option<Effect>) {
    let Ok(snapshot) = ctx.ports.session_plan() else {
        return (None, None);
    };
    let fresh: Vec<String> = updates(&snapshot.norms, &ctx.ports.norms_files())
        .into_iter()
        .filter(|u| !ctx.state.norms_told.contains(u))
        .collect();
    if fresh.is_empty() {
        return (None, None);
    }
    (forge_core::text::paragraphs(&fresh), Some(Effect::NormsTold(fresh)))
}
