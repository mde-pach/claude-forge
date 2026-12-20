//! `forge activate` (hidden, 09.115): the shell lines that activate the project's environments (09.114), run by
//! the line SessionStart puts in `CLAUDE_ENV_FILE` before each of the agent's commands. The answer is kept with
//! what finding the environments read (`<state>/<repo-id>/activation.json`): while none of it changed, and the
//! session plan is the same, it is given again without a plan; else the environments are found again.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use forge_apply::desired::SettingsTarget;
use forge_core::world::World;
use forge_core::world::home::RepoId;
use forge_packs::Catalog;
use forge_tools::launch::KeptBy;
use serde::{Deserialize, Serialize};

use crate::context::Context;
use crate::project::{Loaded, Target};
use crate::wiring::FactsUnits;

/// One environment activated (09.114).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Activated {
    /// Its ecosystem.
    pub ecosystem: String,
    /// Where it is, from the repository root when inside it.
    pub place: String,
    /// The variable naming it.
    pub var: String,
    /// Its root.
    pub root: PathBuf,
    /// Its executables' directory.
    pub bin: PathBuf,
}

impl Activated {
    /// Its export lines, for a shell that runs them once.
    pub(crate) fn exports(&self) -> Vec<String> {
        vec![format!("export PATH={}:$PATH", self.bin.display()), format!("export {}={}", self.var, quoted(&self.root))]
    }
}

/// The root unit's environments that can be activated (03.71), and the ecosystems it uses that can be, with none
/// found: id and label (09.114).
pub(crate) fn of(catalog: &Catalog, root: &Path, units: &FactsUnits) -> (Vec<Activated>, Vec<(String, String)>) {
    let ecosystem = |id: &str| catalog.ecosystems().ecosystems.iter().find(|(e, _)| e.as_str() == id).map(|(_, e)| e);
    let activate = |id: &str| ecosystem(id)?.environment.as_ref()?.activate.clone();
    let (found, missing) = units.at_root();
    let mut active = Vec::new();
    for r in found {
        let (Some(a), Some(env), Some(bin)) = (activate(&r.ecosystem), &r.root, &r.bin) else { continue };
        if !env.join(&a.holds).is_file() {
            continue;
        }
        active.push(Activated {
            ecosystem: r.ecosystem.clone(),
            place: env.strip_prefix(root).unwrap_or(env).display().to_string(),
            var: a.var,
            root: env.clone(),
            bin: bin.clone(),
        });
    }
    let missing = missing
        .into_iter()
        .filter(|id| activate(id).is_some())
        .map(|id| (id.to_owned(), ecosystem(id).map_or_else(|| id.to_owned(), |e| e.label.clone())))
        .collect();
    (active, missing)
}

/// The line SessionStart puts in `CLAUDE_ENV_FILE`: Forge's lines, run before each command (09.115).
pub(crate) fn each_command(forge: &Path) -> String {
    format!("eval \"$({} activate 2>/dev/null)\"", quoted(forge))
}

/// What was found, and what finding it read.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Kept {
    /// The session plan it was found under.
    plan: String,
    /// The paths the lookup read.
    paths: Vec<String>,
    /// The variables it read.
    vars: Vec<String>,
    /// Their identities when it was found.
    identities: String,
    /// The environments activated.
    active: Vec<Activated>,
}

impl Kept {
    /// The identities of what it read, now: a variable naming an environment it activated counts as unset, so the
    /// activation's own export changes nothing.
    fn now(&self, world: &World) -> String {
        let vars = self.vars.iter().map(|v| {
            let value = world.env.get(v).unwrap_or("");
            let own = self.active.iter().any(|a| &a.var == v && a.root == Path::new(value));
            format!("{v}={}", if own { "" } else { value })
        });
        let vars: Vec<String> = vars.collect();
        let paths: Vec<KeptBy> = self.paths.iter().map(|p| KeptBy::Path(p.into())).collect();
        format!("{}|{}", forge_tools::launch::identities(&paths), vars.join(","))
    }
}

/// Prints the shell lines that activate the root unit's environments in the agent's shell; always succeeds.
pub fn activate(ctx: &Context<'_>) -> u8 {
    let world = ctx.world;
    let Some(root) = crate::project::repository(world).ok() else { return 0 };
    let Ok(repo) = RepoId::of_root(&root) else { return 0 };
    let file = forge_core::state::StateFile::<Option<Kept>>::new(&world.home, world.home.activation(&repo));
    let plan = crate::exec::plan_key(world, &repo);
    let kept = file.read();
    let before = kept.as_ref().map(|k| k.active.clone()).unwrap_or_default();
    let now = match kept.filter(|k| k.plan == plan && k.identities == k.now(world)) {
        Some(k) => k.active,
        None => {
            let found = look(ctx, &root, plan);
            // An activation that cannot be kept is looked for again next time.
            let _ = file.write(&Some(found.clone()));
            found.active
        }
    };
    let lines = lines(world, &before, &now);
    if !lines.is_empty() {
        use std::io::Write;
        let _ = writeln!(std::io::stdout().lock(), "{}", lines.join("\n"));
    }
    0
}

/// The environments found now, with what finding them read.
fn look(ctx: &Context<'_>, root: &Path, plan: String) -> Kept {
    let mut kept = Kept { plan, ..Kept::default() };
    let found = Loaded::load(ctx, Target::Project(SettingsTarget::Shared)).ok().and_then(|loaded| {
        crate::check::checking(ctx, &loaded, crate::status::READ_ONLY, |c| {
            let (active, _) = of(c.plan.facts().catalog(), root, c.units);
            (active, c.units.read().clone())
        })
        .ok()
    });
    if let Some((active, read)) = found {
        let mut paths: BTreeSet<PathBuf> = read.paths;
        paths.extend(active.iter().flat_map(|a| [a.root.clone(), a.bin.clone()]));
        kept.paths = paths.iter().map(|p| p.display().to_string()).collect();
        kept.vars = read.vars.into_iter().collect();
        kept.active = active;
    }
    kept.identities = kept.now(ctx.world);
    kept
}

/// The lines that move the shell from `before` to `now`: `PATH` with the environments' directories first and
/// those of `before` taken out, each variable set, and a variable `before` set, and still naming its root, unset.
fn lines(world: &World, before: &[Activated], now: &[Activated]) -> Vec<String> {
    if before.is_empty() && now.is_empty() {
        return Vec::new();
    }
    let taken: BTreeSet<&Path> = before.iter().chain(now).map(|a| a.bin.as_path()).collect();
    let mut dirs: Vec<String> = now.iter().map(|a| a.bin.display().to_string()).collect();
    let path = world.env.get("PATH").unwrap_or("");
    dirs.extend(path.split(':').filter(|d| !d.is_empty() && !taken.contains(Path::new(d))).map(str::to_owned));
    let mut out = vec![format!("export PATH={}", quoted(Path::new(&dirs.join(":"))))];
    out.extend(now.iter().map(|a| format!("export {}={}", a.var, quoted(&a.root))));
    for b in before.iter().filter(|b| now.iter().all(|a| a.var != b.var)) {
        if world.env.get(&b.var).is_some_and(|v| Path::new(v) == b.root) {
            out.push(format!("unset {}", b.var));
        }
    }
    out
}

/// `path` in single quotes for a POSIX shell.
fn quoted(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', r"'\''"))
}
