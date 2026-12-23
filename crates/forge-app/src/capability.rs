//! `claude-forge use <name> [<path>]` (05.57–05.59, 05.99, 05.100): an active capability's text, else an active
//! catalogue's entries in reach of a path; nothing written, nothing downloaded.

use std::path::Path;

use forge_capabilities::Capabilities;

use crate::catalogue;
use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::project::PROJECT;
use forge_project::{ProjectError, Stages};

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
    let text = match crate::project::project(ctx, PROJECT, crate::project::HOT_PATH) {
        Ok(project) => project.with(|stages| named_text(ctx, stages, name, path))?,
        Err(AppError::Project(ProjectError::NotInRepository)) => None,
        Err(e) => return Err(e),
    };
    match text {
        Some(text) => {
            ctx.out.print(&text)?;
            Ok(Exit::Done)
        }
        None => {
            ctx.out.tell(&format!("No capability named \"{name}\" is available here."));
            Ok(Exit::No)
        }
    }
}

/// What `use <name> [<path>]` prints: the capability's text, or the catalogue's entries in reach of `path`;
/// `None` when neither is available here.
fn named_text(
    ctx: &Context<'_>,
    stages: &Stages<'_, '_>,
    name: &str,
    path: Option<&str>,
) -> Result<Option<String>, AppError> {
    let (facts, plan) = (stages.facts()?, stages.plan()?);
    if let Some(capability) = Capabilities::gather(plan).named(name) {
        return Ok(Some(format!("{}\n", capability.offer.text.trim_end())));
    }
    let (names, active) = (plan.agent_names(), catalogue::active(plan));
    let cat = names.id(name).and_then(|id| active.iter().find(|c| c.catalogue.id.as_str() == id));
    let (Some(root), Some(cat)) = (stages.project().root(), cat) else {
        return Ok(None);
    };
    let Some(dir) = reach_dir(ctx, root, path) else {
        return Ok(None);
    };
    let read = |p: &str| std::fs::read_to_string(root.join(p)).ok();
    let active = catalogue::Here::active_in(plan, cat.catalogue);
    let here = catalogue::Here { facts, active: &active };
    let entries = here.listing(cat.catalogue, &dir, &[], &read).map_err(AppError::Other)?;
    Ok(Some(catalogue::use_text(cat, &entries)))
}
