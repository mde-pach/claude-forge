//! Finding the level a command works on and loading what every use case reads: the catalog, `forge.yaml`, the
//! personal file, then the project facts and the plan, once per command.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use forge_apply::Bases;
use forge_apply::desired::SettingsTarget;
use forge_core::world::World;
use forge_core::world::git::Listed;
use forge_core::world::home::RepoId;
use forge_model::ports::WorkTree;
use forge_model::{Decisions, EveryToolConfigured, Plan, ProjectFacts, RepoFiles};
use forge_packs::model::items::Level;
use forge_packs::{Catalog, FileTree, Inputs, PersonalConfig, ProjectConfig};
use forge_sdk::Registry;

use crate::context::Context;
use crate::exit::AppError;

/// `forge.yaml`, at the repository root.
pub const PROJECT_FILE: &str = "forge.yaml";
/// The personal file (07.20).
pub const PERSONAL_FILE: &str = ".forge/personal/forge.yaml";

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

/// The repository the working directory is in (11.36); git must be installed (12.7).
pub fn repository(world: &World) -> Result<PathBuf, AppError> {
    world.git.executable().map_err(|_| AppError::NoGit)?;
    let cwd = world.env.claude_project_dir().or_else(|| world.env.cwd().map(Path::to_path_buf));
    let cwd = cwd.ok_or(AppError::NoWorkingDirectory)?;
    world.git.toplevel(&cwd).map_err(|_| AppError::NotInRepository)
}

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
            let root = repository(world)?;
            let repo = RepoId::of_root(&root).map_err(|e| AppError::io(&root, e))?;
            Ok((Bases::project(root, claude, world.home.machine_record(&repo)), repo))
        }
    }
}

/// What a command loaded before its plan: the packs, the decisions' files, the places of its level.
pub(crate) struct Loaded<'r> {
    /// The level.
    pub(crate) target: Target,
    /// The repository root; `None` at user level.
    pub(crate) root: Option<PathBuf>,
    /// The repository's id (the user state's at user level).
    pub(crate) repo: RepoId,
    /// The places apply writes and records.
    pub(crate) bases: Bases,
    /// The packs (`forge pack test` lends its own to each case project).
    pub(crate) catalog: Cow<'r, Catalog>,
    /// `forge.yaml` (default when absent, and at user level).
    pub(crate) config: ProjectConfig,
    /// The personal file.
    pub(crate) personal: PersonalConfig,
    /// Whether `forge.yaml` exists.
    pub(crate) config_exists: bool,
    /// The ecosystem code.
    pub(crate) code: &'r Registry,
}

/// The issues of a refused input file, as `forge: <file>: <pointer>: <message>` lines (07.3).
fn refused(issues: &forge_packs::Issues) -> AppError {
    AppError::Config(issues.errors().map(ToString::to_string).collect())
}

/// Loads the packs for `root` (the bundled packs only at user level, or outside a repository).
pub(crate) fn catalog(ctx: &Context<'_>, root: Option<&Path>) -> Result<Catalog, AppError> {
    let inputs = match root {
        Some(r) => Inputs::with_project(r).map_err(|e| AppError::io(r.join(".forge"), e))?,
        None => Inputs::bundled_only(),
    }
    .trusting_bundled();
    Catalog::load(&inputs, &ctx.inventory()).map_err(|issues| AppError::Packs(issues.into_vec()))
}

/// Loads `<dir>` as a packs directory beside the bundled packs (02.59).
pub(crate) fn inputs_with_dir(dir: &Path) -> Result<Inputs, AppError> {
    let shown = dir.to_string_lossy().into_owned();
    let project = FileTree::packs_dir(dir, &shown).map_err(|e| AppError::io(dir, e))?;
    Ok(Inputs { project, ..Inputs::bundled_only() })
}

impl<'r> Loaded<'r> {
    /// Loads `target`: the repository, its packs, `forge.yaml` and the personal file.
    pub(crate) fn load(ctx: &Context<'r>, target: Target) -> Result<Loaded<'r>, AppError> {
        let world = ctx.world;
        let code = ctx.registry;
        match target {
            Target::User => {
                let claude = claude_dir(world)?;
                let catalog = catalog(ctx, None)?;
                Ok(Loaded {
                    target,
                    root: None,
                    repo: RepoId::of_physical_path(&claude),
                    bases: Bases::user(claude),
                    catalog: Cow::Owned(catalog),
                    config: ProjectConfig::default(),
                    personal: PersonalConfig::default(),
                    config_exists: false,
                    code,
                })
            }
            Target::Project(_) => {
                let root = repository(world)?;
                let catalog = catalog(ctx, Some(&root))?;
                Loaded::project(ctx, target, root, Cow::Owned(catalog))
            }
        }
    }

    /// The project at `root` over `catalog`: its `forge.yaml` and personal file.
    pub(crate) fn project(
        ctx: &Context<'r>,
        target: Target,
        root: PathBuf,
        catalog: Cow<'r, Catalog>,
    ) -> Result<Loaded<'r>, AppError> {
        let world = ctx.world;
        let repo = RepoId::of_root(&root).map_err(|e| AppError::io(&root, e))?;
        let bases = Bases::project(root.clone(), claude_dir(world)?, world.home.machine_record(&repo));
        let read = |file: &str| read_optional(&root.join(file)).map_err(|e| AppError::io(root.join(file), e));
        let (config, config_exists) = match read(PROJECT_FILE)? {
            Some(bytes) => (ProjectConfig::parse(&catalog, PROJECT_FILE, &bytes).map_err(|i| refused(&i))?, true),
            None => (ProjectConfig::default(), false),
        };
        let personal = match read(PERSONAL_FILE)? {
            Some(bytes) => PersonalConfig::parse(&catalog, PERSONAL_FILE, &bytes).map_err(|i| refused(&i))?,
            None => PersonalConfig::default(),
        };
        Ok(Loaded {
            target,
            root: Some(root),
            repo,
            bases,
            catalog,
            config,
            personal,
            config_exists,
            code: ctx.registry,
        })
    }

    /// The ids of `forge.yaml` and the personal file that name nothing loaded (07.13), as lines.
    pub(crate) fn unknown_ids(&self) -> Vec<String> {
        let project = self.config.notes.iter().map(|n| format!("{PROJECT_FILE}: {}: {}", n.pointer, n.message));
        let personal = self.personal.notes.iter().map(|n| format!("{PERSONAL_FILE}: {}: {}", n.pointer, n.message));
        project.chain(personal).collect()
    }

    /// Stops on ids that name nothing (07.13: apply, diff and check exit 2 before anything else).
    pub(crate) fn refuse_unknown_ids(&self) -> Result<(), AppError> {
        let unknown = self.unknown_ids();
        if unknown.is_empty() { Ok(()) } else { Err(AppError::UnknownIds(unknown)) }
    }

    /// The decisions (none at user level, 07.5).
    pub(crate) fn decisions(&self) -> Result<Decisions<'_>, AppError> {
        match self.target {
            Target::User => Ok(Decisions::none()),
            Target::Project(_) => {
                Decisions::new(&self.config, &self.personal).map_err(|e| AppError::Config(vec![e.to_string()]))
            }
        }
    }

    /// The project facts: the repository's files as git lists them (tracked and untracked, not ignored).
    pub(crate) fn facts(&self, world: &World) -> Result<ProjectFacts<'_>, AppError> {
        match &self.root {
            None => Ok(ProjectFacts::user_level(&self.catalog, self.code)),
            Some(root) => {
                let paths = world
                    .git
                    .repo(root)
                    .ls_files(Listed::TrackedAndUntracked, &[])
                    .map_err(|e| AppError::Other(e.to_string()))?;
                let memory = forge_model::MemoryFile::new(&world.home, world.home.memory_file(&self.repo));
                let files = RepoFiles::new(paths, Box::new(WorkTree::new(root))).with_memory(Box::new(memory));
                ProjectFacts::gather(&self.catalog, &self.config, self.code, files)
                    .map_err(|e| AppError::Facts(e.to_string()))
            }
        }
    }

    /// The plan over `facts`.
    pub(crate) fn plan<'f>(&'f self, facts: &'f ProjectFacts<'f>) -> Result<Plan<'f, 'f>, AppError> {
        let decisions = self.decisions()?;
        let level = self.target.level();
        match &self.root {
            None => Ok(Plan::build(facts, &decisions, level, &EveryToolConfigured)),
            Some(root) => {
                let specs = forge_tools::ToolSpecs::from_catalog(&self.catalog);
                Ok(Plan::build(facts, &decisions, level, &crate::wiring::ToolsConfigured::new(&specs, root)))
            }
        }
    }

    /// Whether `forge.yaml` decides the setup `off` (05.90: its include is never proposed nor written).
    pub(crate) fn setup_off(&self, setup: &forge_core::ids::SetupId) -> bool {
        let id = forge_packs::ids::Decidable::Setup(setup.clone());
        matches!(self.config.decisions.get(&id), Some(forge_packs::model::project::Decision::Off(_)))
    }

    /// The repository root, or the level's base at user level.
    pub(crate) fn base(&self) -> &Path {
        self.bases.base()
    }
}

/// A file's bytes, `None` when it does not exist.
pub(crate) fn read_optional(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
