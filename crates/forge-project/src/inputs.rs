//! What a Project is built from, found one way: the level, the repository root and id, which packs load and how
//! the repository's files are listed. A command acts on the nearest project to the working directory (11.47, 11.36, 12.7); a
//! hook is handed the project of its call (09 "Project of a call"); a pack tool loads the bundled packs alone outside
//! a repository; a pack test case is a directory of its own.

use std::path::{Path, PathBuf};

use forge_core::version::LOCK_FILE;
use forge_core::world::World;
use forge_core::world::home::RepoId;
use forge_packs::BundledChecks;
use forge_packs::model::items::Level;
use forge_packs::model::project::ConfigNote;

use crate::error::ProjectError;

/// `forge.yaml`, at the project's root.
pub const PROJECT_FILE: &str = "forge.yaml";
/// The personal file (07.20).
pub const PERSONAL_FILE: &str = ".forge/personal/forge.yaml";

/// The project of a call made in `start`, in the repository whose git root is `top` (both real paths): the nearest
/// directory from `start` up to `top` that holds `forge.lock`, else `forge.yaml` (09 "Project of a call", 11.47).
pub fn nearest_project(start: &Path, top: &Path) -> Option<PathBuf> {
    let holding = |file| start.ancestors().take_while(|d| d.starts_with(top)).find(|d| d.join(file).is_file());
    [LOCK_FILE, PROJECT_FILE].into_iter().find_map(holding).map(Path::to_path_buf)
}

/// The project a command acts on: the nearest one to the working directory, else its git root (11.47). Git must be
/// installed (12.7); outside a repository a project-level command fails (11.36).
fn found(world: &World) -> Result<PathBuf, ProjectError> {
    world.git.executable().map_err(|_| ProjectError::NoGit)?;
    let cwd = world.env.cwd().ok_or(ProjectError::NoWorkingDirectory)?;
    let top = world.git.toplevel(cwd).map_err(|_| ProjectError::NotInRepository)?;
    let real = |p: &Path| p.canonicalize().map_err(|e| ProjectError::io(p, &e));
    let (start, top) = (real(cwd)?, real(&top)?);
    Ok(nearest_project(&start, &top).unwrap_or(top))
}

/// A repository: its root and its id in the state root, found together.
#[derive(Debug, Clone)]
pub struct Repository {
    /// The root.
    pub root: PathBuf,
    /// The id.
    pub id: RepoId,
}

impl Repository {
    /// The repository whose root is `root`, a directory that exists.
    pub fn at(root: PathBuf) -> Result<Repository, ProjectError> {
        let id = RepoId::of_root(&root).map_err(|e| ProjectError::io(&root, &e))?;
        Ok(Repository { root, id })
    }
}

/// Which packs a Project loads.
#[derive(Debug, Clone)]
pub(crate) enum Packs {
    /// The bundled packs and, with a repository, its `.forge/`. A pack tool checks the bundled files as it checks
    /// the project's; the commands and hooks trust them (02.57).
    Level(BundledChecks),
    /// The bundled packs and a packs directory (`forge pack validate <dir>`, 02.59).
    Dir(PathBuf),
}

/// The repository a Project is about, how its files are listed and where its configuration comes from.
#[derive(Debug, Clone)]
pub(crate) enum Ground {
    /// None: the user level, or a pack tool outside a repository.
    Bundled,
    /// A repository whose files git lists (tracked and untracked, not ignored), with what Forge observed of them kept
    /// between commands (03.65); `forge.yaml` and the personal file are read from its root.
    Git(Repository),
    /// A pack test case's, whose files are those the case wrote, all of them. They are what the case is about, never
    /// its configuration: the default `forge.yaml` and personal file (04.126, 05.106).
    Written(Repository, Vec<String>),
}

/// What a Project is built from.
#[derive(Debug, Clone)]
pub(crate) struct Inputs {
    pub(crate) level: Level,
    pub(crate) ground: Ground,
}

impl Inputs {
    /// A project-level repository.
    fn project(ground: Ground) -> Inputs {
        Inputs { level: Level::Project, ground }
    }

    /// No repository: the user level, or a pack tool outside one.
    fn bundled(level: Level) -> Inputs {
        Inputs { level, ground: Ground::Bundled }
    }

    /// A command's level: the nearest project to the working directory at project level (11.47), the bundled
    /// packs alone at user level.
    pub(crate) fn command(world: &World, level: Level) -> Result<Inputs, ProjectError> {
        match level {
            Level::User => Ok(Inputs::bundled(Level::User)),
            Level::Project => Ok(Inputs::project(Ground::Git(Repository::at(found(world)?)?))),
        }
    }

    /// A pack tool's: the repository's packs inside one, the bundled packs alone outside (git missing, or no
    /// working directory, still stop it: 12.7).
    pub(crate) fn pack_tool(world: &World) -> Result<Inputs, ProjectError> {
        match found(world) {
            Ok(root) => Ok(Inputs::project(Ground::Git(Repository::at(root)?))),
            Err(ProjectError::NotInRepository) => Ok(Inputs::bundled(Level::Project)),
            Err(e) => Err(e),
        }
    }

    /// No repository: `forge pack validate <dir>` (02.59).
    pub(crate) fn none() -> Inputs {
        Inputs::bundled(Level::Project)
    }

    /// A hook's: the level of its call, with the repository its scope resolved at project level (09 "Project of a
    /// call").
    pub(crate) fn hook(level: Level, repository: Option<(&Path, &RepoId)>) -> Inputs {
        let at = |(root, id): (&Path, &RepoId)| Ground::Git(Repository { root: root.to_path_buf(), id: id.clone() });
        Inputs { level, ground: repository.map_or(Ground::Bundled, at) }
    }

    /// A pack test case's git repository.
    pub(crate) fn case(repository: &Repository) -> Inputs {
        Inputs::project(Ground::Git(repository.clone()))
    }

    /// A pack test case's directory at `dir`, holding the files `written`.
    pub(crate) fn written_case(dir: &Path, written: Vec<String>) -> Result<Inputs, ProjectError> {
        Ok(Inputs::project(Ground::Written(Repository::at(dir.to_path_buf())?, written)))
    }

    /// The repository; `None` at user level and outside one.
    pub(crate) fn repository(&self) -> Option<&Repository> {
        match &self.ground {
            Ground::Bundled => None,
            Ground::Git(r) | Ground::Written(r, _) => Some(r),
        }
    }
}

/// An id of `forge.yaml` or the personal file that names nothing loaded (07.13).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownId {
    /// The file.
    pub file: &'static str,
    /// The entry's JSON pointer.
    pub pointer: String,
    /// What is wrong.
    pub message: String,
}

impl UnknownId {
    pub(crate) fn of(file: &'static str, note: &ConfigNote) -> UnknownId {
        UnknownId { file, pointer: note.pointer.clone(), message: note.message.clone() }
    }
}

impl std::fmt::Display for UnknownId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}: {}", self.file, self.pointer, self.message)
    }
}
