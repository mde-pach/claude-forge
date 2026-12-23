//! The level a setup command works on and the places apply writes and records at it. A command's stages come from
//! its [`Project`] (forge-project); [`opened`] and [`within`] hand them to the use case with its level's places.

use std::path::{Path, PathBuf};

use forge_apply::Bases;
use forge_apply::desired::SettingsTarget;
use forge_check::{Area, Trigger};
use forge_core::world::World;
use forge_core::world::home::{HomeError, RepoId};
use forge_project::packs::model::items::Level;
use forge_project::{Project, ProjectError, Repository, Stages};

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

/// The trigger of a command or hook that starts no run of its own and is not one a person waits for (08.69):
/// after-edit's, the agent's hot path, where nothing is downloaded (06.96).
pub(crate) const HOT_PATH: Trigger = Trigger::AfterEdit { area: Area::Repo };

/// The trigger of `forge apply` and `forge serve` (08.69): a person waits, or a server started at session start
/// installs what it runs on (06.96).
pub(crate) const WAITED: Trigger = Trigger::FullReport;

/// Claude Code's configuration directory: `$CLAUDE_CONFIG_DIR`, else `~/.claude` (10 "Level").
pub fn claude_dir(world: &World) -> Result<PathBuf, AppError> {
    Ok(world.env.claude_config_dir().ok_or(HomeError)?)
}

/// A command's Project at `target`, under the trigger the command runs under (08.69).
pub(crate) fn project<'c>(ctx: &Context<'c>, target: Target, trigger: Trigger) -> Result<Project<'c>, AppError> {
    Ok(Project::command(ctx.world, ctx.inventory(), target.level(), trigger)?)
}

/// The repository a project-level Project is in (11.36).
pub(crate) fn repository<'p>(project: &'p Project<'_>) -> Result<&'p Repository, AppError> {
    Ok(project.repository().ok_or(ProjectError::NotInRepository)?)
}

/// The places apply writes and records at `target`, and the id of its state: the repository's at project level, the
/// user state's at user level (10 "Level").
pub(crate) fn places(world: &World, target: Target, project: &Project<'_>) -> Result<(Bases, RepoId), AppError> {
    let claude = claude_dir(world)?;
    let (base, id) = match target {
        Target::User => project.base().ok_or(HomeError)?,
        Target::Project(_) => project.base().ok_or(ProjectError::NotInRepository)?,
    };
    Ok(match target {
        Target::User => (Bases::user(base), id),
        Target::Project(_) => (Bases::project(base, claude, world.home.machine_record(&id)), id),
    })
}

/// A level opened for a use case: its stages, and what the level adds to them: the places apply writes and records,
/// and the id of its state.
#[derive(Clone)]
pub(crate) struct Opened<'s> {
    /// The level.
    pub(crate) target: Target,
    /// The stages.
    pub(crate) stages: Stages<'s, 's>,
    /// The id of the level's state: the repository's, the user state's at user level.
    pub(crate) repo: RepoId,
    /// The places apply writes and records.
    pub(crate) bases: Bases,
}

impl<'s> Opened<'s> {
    /// The stages of `target` with the level's places.
    pub(crate) fn of(world: &World, target: Target, stages: Stages<'s, 's>) -> Result<Opened<'s>, AppError> {
        let (bases, repo) = places(world, target, stages.project())?;
        Ok(Opened { target, stages, repo, bases })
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

/// Hands `f` `project`'s level at `target`, opened.
pub(crate) fn within<R>(
    ctx: &Context<'_>,
    project: &Project<'_>,
    target: Target,
    f: impl FnOnce(&Opened<'_>) -> Result<R, AppError>,
) -> Result<R, AppError> {
    project.with(|stages| f(&Opened::of(ctx.world, target, *stages)?))
}

/// Opens the command's Project at `target`, under the trigger it runs under (08.69), and hands `f` its level, opened.
pub(crate) fn opened<R>(
    ctx: &Context<'_>,
    (target, trigger): (Target, Trigger),
    f: impl FnOnce(&Opened<'_>) -> Result<R, AppError>,
) -> Result<R, AppError> {
    within(ctx, &project(ctx, target, trigger)?, target, f)
}
