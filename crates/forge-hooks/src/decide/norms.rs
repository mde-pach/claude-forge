//! Norm updates (05.11–05.13): what the agent is told, once per session, when the norms that hold differ from the
//! norms files the session started with. Retractions come first, then the packs that became active.

use forge_apply::desired::norms::DEFAULTS;

use super::{Ctx, Effect};
use crate::cache::PackNorms;

/// The norms files' name prefix (`forge-<pack id, / as ->[-<unit-set hash>].md`, 05.3).
pub(crate) const NORMS_PREFIX: &str = "forge-";
/// The hex digits of a narrower unit set's file name suffix (05.3).
const SET_HASH: usize = 8;

/// The file name stem of a pack's norms files.
fn stem(pack: &str) -> String {
    format!("{NORMS_PREFIX}{}", pack.replace('/', "-"))
}

/// Whether `name` is one of the pack's norms files.
fn is_file_of(name: &str, stem: &str) -> bool {
    let Some(rest) = name.strip_suffix(".md").and_then(|n| n.strip_prefix(stem)) else {
        return false;
    };
    rest.is_empty()
        || rest.strip_prefix('-').is_some_and(|h| {
            h.len() == SET_HASH && h.chars().all(|c| c.is_ascii_hexdigit())
        })
}

/// The norm texts of a norms file: its body without the frontmatter and the defaults line.
fn texts(content: &str) -> Vec<String> {
    let body = content
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---\n").map(|(_, b)| b))
        .unwrap_or(content);
    body.split("\n\n")
        .map(str::trim)
        .filter(|t| !t.is_empty() && *t != DEFAULTS)
        .map(str::to_owned)
        .collect()
}

/// A pack's name as the agent reads it: the last segment of its id.
fn shown(pack: &str) -> &str {
    pack.rsplit('/').next().unwrap_or(pack)
}

/// Every update the session plan makes against the norms files, retractions first.
fn updates(packs: &[PackNorms], files: &[(String, String)]) -> Vec<String> {
    let mut retracted = Vec::new();
    let mut added = Vec::new();
    for p in packs {
        let st = stem(&p.pack);
        let written: Vec<String> = files
            .iter()
            .filter(|(name, _)| is_file_of(name, &st))
            .flat_map(|(_, content)| texts(content))
            .collect();
        match (p.active, written.is_empty()) {
            (false, false) => retracted.push(format!("This project no longer uses {}.", shown(&p.pack))),
            (true, false) => retracted.extend(
                written
                    .iter()
                    .filter(|t| !p.holding.contains(t))
                    .map(|t| format!("This no longer applies: {t}")),
            ),
            (true, true) if !p.holding.is_empty() => added.push(format!(
                "This project now uses {}:\n{}",
                shown(&p.pack),
                p.holding.join("\n")
            )),
            (true, true) | (false, true) => {}
        }
    }
    retracted.extend(added);
    retracted
}

/// The norm updates not told yet this session, as one text, and the effect remembering them.
pub(super) fn untold(ctx: &Ctx<'_>) -> (Option<String>, Option<Effect>) {
    let Ok(plan) = ctx.ports.plan() else {
        return (None, None);
    };
    let fresh: Vec<String> = updates(&plan.norms, &ctx.ports.norms_files())
        .into_iter()
        .filter(|u| !ctx.state.norms_told.contains(u))
        .collect();
    if fresh.is_empty() {
        return (None, None);
    }
    (Some(fresh.join("\n\n")), Some(Effect::NormsTold(fresh)))
}
