//! `claude-forge use <name>` (05.57–05.59): an active, available capability's text, nothing written, nothing
//! downloaded.

use forge_capabilities::{Capabilities, use_capability};

use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::pipeline::{TableHere, tool_table};
use crate::project::{Loaded, Target};
use crate::status::READ_ONLY;
use crate::wiring::{FactsUnits, ToolBase, machine};

/// `claude-forge use <name>`: its text on stdout, exit 0; else `No capability named "<name>" is available here.`,
/// exit 1, outside a project included (05.59).
pub fn use_named(ctx: &Context<'_>, name: &str) -> Result<Exit, AppError> {
    let not_here = || {
        ctx.out.tell(&format!(
            "No capability named \"{name}\" is available here."
        ));
        Ok(Exit::No)
    };
    let loaded = match Loaded::load(
        ctx,
        Target::Project(forge_apply::desired::SettingsTarget::Shared),
    ) {
        Ok(l) => l,
        Err(AppError::NotInRepository) => return not_here(),
        Err(e) => return Err(e),
    };
    let world = ctx.world;
    let facts = loaded.facts(world)?;
    let plan = loaded.plan(&facts)?;
    let tools = ToolBase::new(world, &loaded.catalog, loaded.repo.clone());
    let resolver = tools.resolver(READ_ONLY);
    let base = loaded.base().to_path_buf();
    let here = machine(world, &base);
    let units = FactsUnits::of(&plan, &base, &here);
    let table = tool_table(&plan, &resolver, &units);
    let caps = Capabilities::gather(
        &plan,
        &TableHere {
            table: &table,
            plan: &plan,
        },
    );
    match use_capability(&caps, name) {
        Ok(text) => {
            ctx.out.print(&text)?;
            Ok(Exit::Done)
        }
        Err(_) => not_here(),
    }
}
