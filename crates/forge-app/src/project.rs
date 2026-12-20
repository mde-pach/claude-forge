//! The level a setup command works on and the places apply writes and records at it. A command's stages come from
//! its [`Project`] (forge-project); [`opened`] hands them to the use case with its level's places.

use std::path::{Path, PathBuf};

use forge_apply::Bases;
use forge_apply::desired::SettingsTarget;
use forge_core::world::World;
use forge_core::world::home::RepoId;
use forge_project::packs::model::items::Level;
use forge_project::packs::{Catalog, ProjectConfig};
use forge_project::{Project, Stages, UnknownId};

use crate::context::Context;
use crate::exit::AppError;

/// The level a setup command works on (`--user`, `--settings-local`; 11.37 makes them exclusive at parse time).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// The repository's level; settings entries in `.claude/settings.json`, or `.claude/settings.local.json` with
    /// `--settings-local` (10.20).
    Project(SettingsTarget),
    /// This machine's Claude Code (`--user`).
    User,
}

impl Target {
    /// The plan's level.
    pub fn level(self) -> Level {
        match self {
            Target::Project(_) => Level::Project,
            Target::User => Level::User,
        }
    }

    /// Where shared settings entries go.
    pub fn settings(self) -> SettingsTarget {
        match self {
            Target::Project(s) => s,
            Target::User => SettingsTarget::Shared,
        }
    }
}

/// The project level, its shared settings.
pub(crate) const PROJECT: Target = Target::Project(SettingsTarget::Shared);

/// Claude Code's configuration directory: `$CLAUDE_CONFIG_DIR`, else `~/.claude` (10 "Level").
pub fn claude_dir(world: &World) -> Result<PathBuf, AppError> {
    world.env.claude_config_dir().ok_or(AppError::NoHome)
}

/// A level's places, without its packs: what `forge remove` reads (10.57).
pub(crate) fn places(world: &World, target: Target) -> Result<(Bases, RepoId), AppError> {
    let claude = claude_dir(world)?;
    match target {
        Target::User => Ok((Bases::user(claude.clone()), RepoId::of_physical_path(&claude))),
        Target::Project(_) => {
            let root = forge_project::repository(world)?;
            let repo = RepoId::of_root(&root).map_err(|e| AppError::io(&root, e))?;
            Ok((Bases::project(root, claude, world.home.machine_record(&repo)), repo))
        }
    }
}

/// A command's Project at `target`.
pub(crate) fn project<'c>(ctx: &Context<'c>, target: Target) -> Result<Project<'c>, AppError> {
    Ok(Project::command(ctx.world, ctx.inventory(), target.level())?)
}

/// A level opened for a use case: its stages, its packs and `forge.yaml`, and the places apply writes and records.
#[derive(Clone)]
pub(crate) struct Opened<'s> {
    /// The level.
    pub(crate) target: Target,
    /// The stages.
    pub(crate) stages: Stages<'s, 's>,
    /// The packs.
    pub(crate) catalog: &'s Catalog,
    /// `forge.yaml` (the default when absent, and at user level).
    pub(crate) config: &'s ProjectConfig,
    /// Whether `forge.yaml` exists.
    pub(crate) config_exists: bool,
    /// The ids of `forge.yaml` and the personal file that name nothing loaded (07.13).
    pub(crate) unknown_ids: Vec<UnknownId>,
    /// The repository's id (the user state's at user level).
    pub(crate) repo: RepoId,
    /// The places apply writes and records.
    pub(crate) bases: Bases,
}

impl<'s> Opened<'s> {
    /// The stages of `target` with the level's places.
    pub(crate) fn of(world: &World, target: Target, stages: Stages<'s, 's>) -> Result<Opened<'s>, AppError> {
        let project = stages.project();
        let catalog = stages.catalog()?;
        let claude = claude_dir(world)?;
        let (bases, repo) = match (project.root(), project.inputs().repo()) {
            (Some(root), Some(repo)) => {
                (Bases::project(root.to_path_buf(), claude, world.home.machine_record(repo)), repo.clone())
            }
            _ => (Bases::user(claude.clone()), RepoId::of_physical_path(&claude)),
        };
        let config = project.config()?;
        let config_exists = project.config_exists()?;
        let unknown_ids = project.unknown_ids()?;
        Ok(Opened { target, stages, catalog, config, config_exists, unknown_ids, repo, bases })
    }

    /// The repository root; `None` at user level.
    pub(crate) fn root(&self) -> Option<&'s Path> {
        self.stages.project().root()
    }

    /// The repository root, or the level's base at user level.
    pub(crate) fn base(&self) -> &Path {
        self.bases.base()
    }
}

/// Opens the command's Project at `target` and hands `f` its level, opened.
pub(crate) fn opened<R>(
    ctx: &Context<'_>,
    target: Target,
    f: impl FnOnce(&Opened<'_>) -> Result<R, AppError>,
) -> Result<R, AppError> {
    let project = project(ctx, target)?;
    project.with(|stages| f(&Opened::of(ctx.world, target, *stages)?))
}
