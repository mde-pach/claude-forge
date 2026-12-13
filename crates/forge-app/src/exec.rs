//! `forge exec <tool> <name> [args…]` (hidden, 06.102): what Forge's launcher of a tool on the session's PATH runs
//! when the agent calls the executable `name` itself. The tool resolves in the unit of the working directory as
//! rules resolve it, and the call gets the value words of the operation it starts with (06.150); the launch is kept
//! for the session plan it was made under (`<state>/<repo-id>/launch.json`), so a later call plans nothing. When
//! Forge cannot run it, the next `name` on PATH runs with the call's words as they are.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use forge_apply::desired::SettingsTarget;
use forge_core::ids::ToolId;
use forge_core::world::World;
use forge_core::world::home::RepoId;
use forge_core::world::proc::{Colour, Invocation};
use forge_tools::ToolTable;
use forge_tools::launch::{Launch, Launches};
use forge_tools::provision::NetPolicy;

use crate::context::Context;
use crate::hook::store::{read_json, write_json};
use crate::project::{Loaded, Target};

/// Runs the agent's call of `name` (an executable of `tool`) with `args`; returns only when nothing could run it,
/// with the exit code to end with.
pub fn exec(ctx: &Context<'_>, tool: &str, name: &str, args: &[String]) -> u8 {
    let world = ctx.world;
    let argv = launched(ctx, tool, name, args).or_else(|| on_path(world, name).map(|exe| with(exe, args)));
    let Some(argv) = argv else {
        ctx.out.tell(&format!("{name}: command not found"));
        return 127;
    };
    // the call's own environment and colour: the tool runs as the agent ran it
    let inv = Invocation::new(&argv[0]).args(&argv[1..]).colour(Colour::Inherit);
    let error = world.proc.exec(&inv);
    ctx.out.tell(&format!("{name}: {error}"));
    126
}

/// The argv Forge runs the call with, from the kept launch while it holds, else from a launch made now.
fn launched(ctx: &Context<'_>, tool: &str, name: &str, args: &[String]) -> Option<Vec<String>> {
    let world = ctx.world;
    let root = crate::project::repository(world).ok()?;
    let repo = RepoId::of_root(&root).ok()?;
    let file = world.home.repo_state_dir(&repo).join("launch.json");
    let plan = plan_key(world, &repo);
    let mut kept: Launches = read_json(&file).unwrap_or_default();
    if kept.plan != plan {
        kept = Launches { plan, ..Launches::default() };
    }
    let cwd = world.env.cwd().unwrap_or(&root);
    let rel = cwd.strip_prefix(&root).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    if !kept.units.is_empty() {
        let dir = kept.unit_of(&rel).to_owned();
        if let Some(launch) = kept.launches.get(&Launches::key(tool, &dir)).filter(|l| l.still()) {
            return launch.call(name, args);
        }
    }
    let (units, dir, launch) = make(ctx, tool, &rel)?;
    let argv = launch.call(name, args);
    kept.units = units;
    kept.launches.insert(Launches::key(tool, &dir), launch);
    let _ = write_json(&file, &kept);
    argv
}

/// The key of the session plan the hooks keep for the repository (09.18): launches are kept for it.
pub(crate) fn plan_key(world: &World, repo: &RepoId) -> String {
    let file = world.home.plan_cache_dir(Some(repo)).join("project.json");
    let plan: serde_json::Value = read_json(&file).unwrap_or_default();
    plan.get("key").and_then(serde_json::Value::as_str).unwrap_or_default().to_owned()
}

/// The launch of `tool` in the unit holding `rel`, made from the project's plan: the units' directories, that unit's,
/// and the launch; `None` when there is no project or the tool does not resolve there.
fn make(ctx: &Context<'_>, tool: &str, rel: &str) -> Option<(Vec<String>, String, Launch)> {
    let id = ToolId::parse(tool).ok()?;
    let loaded = Loaded::load(ctx, Target::Project(SettingsTarget::Shared)).ok()?;
    crate::check::checking(ctx, &loaded, NetPolicy::Allowed, |c| {
        let units = c.plan.facts().units();
        let dirs: Vec<String> = units.all().iter().map(|u| u.dir().to_owned()).collect();
        let dir = units.get(units.owning(rel)).dir().to_owned();
        let unit = c.units.at(&dir);
        let resolved = ToolTable::new().resolve(c.resolver, unit, &id).clone().ok()?;
        let spec = c.resolver.specs().get(&resolved.tool)?;
        let launch = Launch::of(spec, &resolved, unit);
        Some((dirs, dir, launch))
    })
    .ok()?
}

/// Writes the launchers of `tool` into `dir`, one per name: a script that runs `forge exec` (06.102); `dir` back.
pub(crate) fn write_launchers(dir: &Path, forge: &Path, tool: &str, names: &[String]) -> Result<PathBuf, String> {
    let quoted = |s: &str| format!("'{}'", s.replace('\'', r"'\''"));
    for name in names {
        let script = format!(
            "#!/bin/sh\n# Forge's launcher of {tool} (spec 06.102): the project's {name}, as Forge's rules run it\nexec {} exec {} {} \"$@\"\n",
            quoted(&forge.to_string_lossy()),
            quoted(tool),
            quoted(name)
        );
        let path = dir.join(name);
        if std::fs::read_to_string(&path).is_ok_and(|s| s == script) {
            continue;
        }
        forge_core::fs::write_atomic_mode(&path, script.as_bytes(), forge_core::fs::Mode::Set(0o755))
            .map_err(|e| e.to_string())?;
    }
    Ok(dir.to_path_buf())
}

/// The first executable `name` on PATH outside Forge's launchers.
fn on_path(world: &World, name: &str) -> Option<PathBuf> {
    let launchers = world.home.launch_root();
    world
        .env
        .path_dirs()
        .into_iter()
        .filter(|d| !d.starts_with(&launchers))
        .map(|d| d.join(name))
        .find(|p| is_executable(p))
}

fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

fn with(exe: PathBuf, args: &[String]) -> Vec<String> {
    let exe: OsString = exe.into_os_string();
    std::iter::once(exe.to_string_lossy().into_owned()).chain(args.iter().cloned()).collect()
}
