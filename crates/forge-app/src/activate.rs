//! `forge activate` (hidden, 09.115): the shell lines that activate the project's environments (09.114), run by
//! the line SessionStart puts in `CLAUDE_ENV_FILE` before each of the agent's commands. The answer is kept with
//! what finding the environments read (`<state>/<repo-id>/activation.json`): while none of it changed, and the
//! session plan is the same, it is given again without a plan; else the environments are found again.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use forge_core::relpath::relative_to;
use forge_core::world::World;
use forge_project::packs::Catalog;
use forge_project::{Repository, Stages};
use forge_tools::launch::KeptBy;
use serde::{Deserialize, Serialize};

use crate::context::Context;
use crate::project::{HOT_PATH, PROJECT};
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
        vec![format!("export PATH={}:$PATH", quoted(&self.bin)), format!("export {}={}", self.var, quoted(&self.root))]
    }
}

/// The root unit's environments that can be activated (03.71), and the ecosystems it uses that can be, with none
/// found (09.114).
pub(crate) fn of(catalog: &Catalog, root: &Path, units: &FactsUnits<'_>) -> (Vec<Activated>, Vec<String>) {
    let ecosystem = |id: &str| catalog.ecosystems().ecosystems.values().find(|e| e.id.as_str() == id);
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
            place: relative_to(root, env).unwrap_or_else(|| env.display().to_string()),
            var: a.var.name().to_owned(),
            root: env.clone(),
            bin: bin.clone(),
        });
    }
    let missing = missing.into_iter().filter(|id| activate(id).is_some()).map(str::to_owned).collect();
    (active, missing)
}

/// The line SessionStart puts in `CLAUDE_ENV_FILE`: Forge's lines, run before each command (09.115).
fn each_command(forge: &Path) -> String {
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
    /// The environments found that can be activated.
    active: Vec<Activated>,
    /// The ecosystems the root unit uses with none found.
    missing: Vec<String>,
    /// The environments `forge activate` last gave the shell.
    given: Vec<Activated>,
}

/// What the agent's shell activates (09.114).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Activations {
    /// Each environment activated.
    pub active: Vec<Activated>,
    /// The ecosystems the root unit uses, with an activatable environment, and none found.
    pub missing: Vec<String>,
    /// The line that activates them again before each command (09.115); none without an activatable ecosystem.
    pub each_command: Option<String>,
}

impl Activations {
    /// The export lines and the context lines; `given`: a `CLAUDE_ENV_FILE` runs the line of 09.115 before each
    /// command.
    pub(crate) fn lines(&self, given: bool) -> (Vec<String>, Vec<String>) {
        let exports = match (&self.each_command, given) {
            (Some(line), true) => vec![line.clone()],
            _ => self.active.iter().flat_map(Activated::exports).collect(),
        };
        let mut told = Vec::new();
        for a in &self.active {
            told.push(format!(
                "The project's environment `{}` is activated in the shell (PATH and {}).",
                a.place, a.var
            ));
        }
        let later =
            if given { " Once one holds the project, the shell activates it before the next command." } else { "" };
        for ecosystem in &self.missing {
            told.push(format!(
                "No environment with this project's {ecosystem} packages installed was found: ask the user before \
                 creating one or installing into one.{later}"
            ));
        }
        (exports, told)
    }
}

impl Kept {
    /// The identities of what it read, now: a variable naming an environment `forge activate` gave counts as unset, so the
    /// activation's own export changes nothing.
    fn now(&self, world: &World) -> String {
        let vars = self.vars.iter().map(|v| {
            let value = world.env.get(v).unwrap_or("");
            let own = self.given.iter().any(|a| &a.var == v && a.root == Path::new(value));
            format!("{v}={}", if own { "" } else { value })
        });
        let vars: Vec<String> = vars.collect();
        let paths: Vec<KeptBy> = self.paths.iter().map(|p| KeptBy::Path(p.into())).collect();
        format!("{}|{}", forge_tools::launch::identities(&paths), vars.join(","))
    }
}

/// The environments of the root unit, as SessionStart says them (09.114): the kept answer while it holds.
pub(crate) fn found(ctx: &Context<'_>, stages: &Stages<'_, '_>) -> Activations {
    let Kept { active, missing, .. } = keep(ctx, stages, false).map(|(_, now)| now).unwrap_or_default();
    let each_command = (!active.is_empty() || !missing.is_empty()).then(|| each_command(ctx.exe));
    Activations { active, missing, each_command }
}

/// What `forge activate` gave the shell before, and what is found now, kept: the kept answer while nothing it read
/// changed, else a new one. `given`: the shell is given what is found.
fn keep(ctx: &Context<'_>, stages: &Stages<'_, '_>, given: bool) -> Option<(Vec<Activated>, Kept)> {
    let (world, project) = (ctx.world, stages.project());
    let Repository { root, id } = project.repository()?;
    let file = forge_core::state::StateFile::<Option<Kept>>::new(&world.home, world.home.activation(id));
    let plan = project.snapshot_key();
    let kept = file.read();
    let before = kept.as_ref().map(|k| k.given.clone()).unwrap_or_default();
    let held = kept.filter(|k| k.plan == plan && k.identities == k.now(world));
    let same = held.as_ref().is_some_and(|k| !given || k.given == k.active);
    let mut now = held.unwrap_or_else(|| look(ctx, stages, root, plan, &before));
    if !same {
        if given {
            now.given.clone_from(&now.active);
            now.identities = now.now(world);
        }
        // An answer that cannot be kept is looked for again next time.
        let _ = file.write(&Some(now.clone()));
    }
    Some((before, now))
}

/// Prints the shell lines that activate the root unit's environments in the agent's shell; always succeeds.
pub fn activate(ctx: &Context<'_>) -> u8 {
    let Ok(project) = crate::project::project(ctx, PROJECT, HOT_PATH) else { return 0 };
    let Some((before, now)) = project.with(|stages| keep(ctx, stages, true)) else { return 0 };
    let lines = lines(ctx.world, &before, &now.active);
    if !lines.is_empty() {
        use std::io::Write;
        let _ = writeln!(std::io::stdout().lock(), "{}", lines.join("\n"));
    }
    0
}

/// The environments found now, with what finding them read; `given`: what the shell was given last.
fn look(ctx: &Context<'_>, stages: &Stages<'_, '_>, root: &Path, plan: String, given: &[Activated]) -> Kept {
    let mut kept = Kept { plan, given: given.to_vec(), ..Kept::default() };
    if let (Ok(plan), Ok(tools)) = (stages.plan(), stages.tools()) {
        let machine = crate::wiring::machine(ctx.world, root);
        let units = FactsUnits::of(plan, root, &machine, (ctx.world, stages.project().host()), tools);
        let (active, missing) = of(plan.facts().catalog(), root, &units);
        let read = units.read().clone();
        let mut paths: BTreeSet<PathBuf> = read.paths;
        paths.extend(active.iter().flat_map(|a| [a.root.clone(), a.bin.clone()]));
        kept.paths = paths.iter().map(|p| p.display().to_string()).collect();
        kept.vars = read.vars.into_iter().collect();
        kept.active = active;
        kept.missing = missing;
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

/// `path` as a word of a POSIX shell.
fn quoted(path: &Path) -> String {
    forge_core::shell::quote(&path.to_string_lossy())
}
