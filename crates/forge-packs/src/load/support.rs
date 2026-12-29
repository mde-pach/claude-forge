//! Roles (spec 03), tools and command models (spec 06).

mod links;
mod operations;
mod read_tool;
mod role;
mod serve;
mod tool;
mod versions;

use std::collections::BTreeMap;

use crate::hook::Saved;
use crate::ids::{CommandId, EcosystemId};
use crate::issues::{Origin, ptr};
use crate::load::{Ctx, Found};
use crate::model::support::CommandModel;
use crate::wire::Kind;

pub(crate) use role::compile_roles;
pub(crate) use tool::{check_kept_by, compile_tools};

/// Command models: one pack each, a project pack's or the project layer's replacing a bundled one (06.8, 02.29);
/// their ecosystems exist, and no two answer to one name (06.9).
pub(crate) fn compile_commands(found: Vec<Found>, ctx: &mut Ctx<'_>) -> BTreeMap<CommandId, CommandModel> {
    let mut out = BTreeMap::new();
    for f in found {
        let Ok(id) = CommandId::parse(&f.id) else {
            continue;
        };
        let file = f.file.file.clone();
        let Some((model, written)) = ctx.reader.read_raw::<crate::model::command::Command>(
            Kind::Command,
            &file,
            f.file.content.as_bytes(),
            &mut ctx.issues,
        ) else {
            continue;
        };
        if let Some(e) = &model.ecosystem {
            ctx.resolve::<EcosystemId>(e.as_str(), &file, "/ecosystem".into());
        }
        out.insert(id.clone(), CommandModel { id, provenance: f.provenance(), model: Saved::new(written, model) });
    }
    check_names(&out, ctx);
    out
}

/// Two command models answering to one name are refused, in the project's file when one of them is bundled (06.9).
/// A command's own name is its model's, whatever another model's `names`.
fn check_names(models: &BTreeMap<CommandId, CommandModel>, ctx: &mut Ctx<'_>) {
    let mut by_file: Vec<&CommandModel> = models.values().collect();
    by_file.sort_by_key(|m| m.provenance.file.origin() != Origin::Bundled);
    let mut names: BTreeMap<&str, &CommandId> = BTreeMap::new();
    for m in by_file {
        for (i, name) in m.model.names.iter().enumerate().filter(|(_, n)| !models.contains_key(n.as_str())) {
            if let Some(other) = names.insert(name, &m.id).filter(|other| *other != &m.id) {
                let says = format!("the command models {other} and {} both answer to {name} (06.9)", m.id);
                ctx.issues.error(&m.provenance.file, ptr("/names", i), says);
            }
        }
    }
}
