//! `claude-forge use <name> [<path>]` (05.57–05.59, 05.99, 05.100): an active capability's text, else an active
//! catalogue's entries in reach of a path; nothing written, nothing downloaded.

use std::path::Path;

use forge_capabilities::{Capabilities, use_capability};

use crate::catalogue;
use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::project::{Loaded, Target};

/// The repository-relative directory `path` (relative to the working directory; the working directory without
/// one) names: itself, or a file's directory. `None` outside the repository.
fn reach_dir(ctx: &Context<'_>, root: &Path, path: Option<&str>) -> Option<String> {
    let cwd = ctx.world.env.cwd()?;
    let at = cwd.join(path.unwrap_or("."));
    let at = at.canonicalize().unwrap_or(at);
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let rel = at.strip_prefix(&root).ok()?;
    let rel = if at.is_file() { rel.parent().unwrap_or(Path::new("")) } else { rel };
    Some(rel.to_string_lossy().replace('\\', "/"))
}

/// `claude-forge use <name> [<path>]`: the capability's text, or the catalogue's listing, on stdout, exit 0; else
/// `No capability named "<name>" is available here.`, exit 1, outside a project included (05.59).
pub fn use_named(ctx: &Context<'_>, name: &str, path: Option<&str>) -> Result<Exit, AppError> {
    let not_here = || {
        ctx.out.tell(&format!("No capability named \"{name}\" is available here."));
        Ok(Exit::No)
    };
    let loaded = match Loaded::load(ctx, Target::Project(forge_apply::desired::SettingsTarget::Shared)) {
        Ok(l) => l,
        Err(AppError::NotInRepository) => return not_here(),
        Err(e) => return Err(e),
    };
    let world = ctx.world;
    let facts = loaded.facts(world)?;
    let plan = loaded.plan(&facts)?;
    let caps = Capabilities::gather(&plan);
    if let Ok(text) = use_capability(&caps, name) {
        ctx.out.print(&text)?;
        return Ok(Exit::Done);
    }
    let Some(root) = loaded.root.as_deref() else {
        return not_here();
    };
    let active = catalogue::active(&plan);
    let Some(cat) = active.iter().find(|c| c.name == name || c.catalogue.id.as_str() == name) else {
        return not_here();
    };
    let Some(dir) = reach_dir(ctx, root, path) else {
        return not_here();
    };
    let read = |p: &str| std::fs::read_to_string(root.join(p)).ok();
    let active = catalogue::Here::active_in(&plan, cat.catalogue);
    let here = catalogue::Here { facts: &facts, active: &active };
    match here.listing(cat.catalogue, &dir, &[], &read) {
        Ok(entries) => {
            ctx.out.print(&catalogue::use_text(cat, &entries))?;
            Ok(Exit::Done)
        }
        Err(why) => Err(AppError::Other(why)),
    }
}
