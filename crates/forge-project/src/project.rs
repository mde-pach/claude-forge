//! The Project: its inputs, its packs loaded once, `forge.yaml` and the personal file read once, and the scope its
//! stages live in ([`Project::with`]).

use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use forge_check::Trigger;
use forge_core::hash::Sha256Hex;
use forge_core::world::World;
use forge_core::world::home::RepoId;
use forge_packs::ids::EcosystemId;
use forge_packs::model::items::Level;
use forge_packs::source::{FileTree, Inputs as Load};
use forge_packs::{BundledChecks, Catalog, Issue, PersonalConfig, ProjectConfig};
use forge_sdk::Built;

use crate::error::ProjectError;
use crate::host::PackHost;
use crate::inputs::{Inputs, Listing, PERSONAL_FILE, PROJECT_FILE, Packs, Repository, UnknownId};
use crate::runtime::Runtime;
use crate::stages::{Cells, Stages};

/// The catalog: loaded once from these packs, or lent.
enum CatalogCell<'w> {
    Load(Packs, Box<OnceCell<Result<Catalog, ProjectError>>>),
    Lent(&'w Catalog),
}

/// `forge.yaml` and the personal file, read against the catalog (defaults when absent, without a root, and for a
/// written case).
struct Configs {
    config: ProjectConfig,
    personal: PersonalConfig,
    config_exists: bool,
}

/// A repository (or the user level) as one value: what its stages are built from, and the stages themselves, each
/// built at most once. The only place the catalog, the project facts, the plan and the tool table are assembled.
pub struct Project<'w> {
    pub(crate) world: &'w World,
    code: Built<'w>,
    pub(crate) host: PackHost<'w>,
    pub(crate) inputs: Inputs,
    /// The trigger the command or hook runs under (08.69): its run policy decides the downloads (06.96).
    trigger: Trigger,
    catalog: CatalogCell<'w>,
    /// What the project writes of its configuration, by its bytes, each read once: what the stages parse is what the
    /// snapshot's fingerprint covers (09.20).
    written: Written,
    configs: OnceCell<Result<Configs, ProjectError>>,
}

/// The bytes of the project's configuration files, each read once.
#[derive(Default)]
struct Written {
    config: Read<Option<Vec<u8>>>,
    personal: Read<Option<Vec<u8>>>,
    packs: Read<FileTree>,
}

type Read<T> = OnceCell<Result<T, ProjectError>>;

impl std::fmt::Debug for Project<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Project").field("inputs", &self.inputs).finish_non_exhaustive()
    }
}

/// A file's bytes, `None` when it does not exist.
fn read_optional(path: &Path) -> Result<Option<Vec<u8>>, ProjectError> {
    forge_core::fs::read_optional(path).map_err(|e| ProjectError::io(e.path, &e.source))
}

impl<'w> Project<'w> {
    fn of(
        world: &'w World,
        code: Built<'w>,
        (inputs, trigger): (Inputs, Trigger),
        catalog: CatalogCell<'w>,
    ) -> Project<'w> {
        let host = PackHost::new(world, code.registry);
        Project { world, code, host, inputs, trigger, catalog, written: Written::default(), configs: OnceCell::new() }
    }

    fn loading(world: &'w World, code: Built<'w>, at: (Inputs, Trigger), packs: Packs) -> Project<'w> {
        Project::of(world, code, at, CatalogCell::Load(packs, Box::default()))
    }

    /// A command's level, under the trigger it runs under (08.69): at project level the repository of the working
    /// directory (11.36; git installed, 12.7), at user level the bundled packs alone.
    pub fn command(
        world: &'w World,
        code: Built<'w>,
        level: Level,
        trigger: Trigger,
    ) -> Result<Project<'w>, ProjectError> {
        let inputs = Inputs::command(world, level)?;
        Ok(Project::loading(world, code, (inputs, trigger), Packs::Level(BundledChecks::Trusted)))
    }

    /// A pack tool's (`forge pack validate | test | dump`, `forge explain` outside a repository): the
    /// repository's packs inside one, the bundled packs alone outside, under `trigger` (08.69: `full-report` for
    /// `forge pack test`, which installs what its cases need; `after-edit` for the others). `checked`: the bundled
    /// files are checked as the project's are (the pack tools that report load issues); otherwise they are trusted
    /// (02.57).
    pub fn pack_tool(
        world: &'w World,
        code: Built<'w>,
        checked: bool,
        trigger: Trigger,
    ) -> Result<Project<'w>, ProjectError> {
        let checks = if checked { BundledChecks::Full } else { BundledChecks::Trusted };
        Ok(Project::loading(world, code, (Inputs::pack_tool(world)?, trigger), Packs::Level(checks)))
    }

    /// `<dir>` as a packs directory beside the bundled packs (`forge pack validate <dir>`, 02.59), under `after-edit`
    /// (08.69: a command not named there).
    pub fn packs_dir(world: &'w World, code: Built<'w>, dir: &Path) -> Project<'w> {
        let trigger = Trigger::AfterEdit { area: forge_check::Area::Repo };
        Project::loading(world, code, (Inputs::none(), trigger), Packs::Dir(dir.to_path_buf()))
    }

    /// A hook's: the level of its call, with the repository its scope resolved at project level (09 "Project of a
    /// call"), under the trigger of its event (08.69).
    pub fn hook(
        world: &'w World,
        code: Built<'w>,
        (level, trigger): (Level, Trigger),
        repository: Option<(&Path, &RepoId)>,
    ) -> Project<'w> {
        let inputs = Inputs::hook(level, repository);
        Project::loading(world, code, (inputs, trigger), Packs::Level(BundledChecks::Trusted))
    }

    /// A pack test case's git repository at `dir` (04.84), over the test's catalog, under `full-report` (08.69:
    /// `forge pack test`).
    pub fn case(
        world: &'w World,
        code: Built<'w>,
        catalog: &'w Catalog,
        dir: &Path,
    ) -> Result<Project<'w>, ProjectError> {
        let inputs = Inputs::case(dir, Listing::Git)?;
        Ok(Project::of(world, code, (inputs, Trigger::FullReport), CatalogCell::Lent(catalog)))
    }

    /// A pack test case's directory at `dir` holding the files `written` and nothing else (a policy's or a
    /// catalogue's case, 04.126, 05.106), over the test's catalog, under `full-report` (08.69: `forge pack test`).
    pub fn written_case(
        world: &'w World,
        code: Built<'w>,
        catalog: &'w Catalog,
        dir: &Path,
        written: Vec<String>,
    ) -> Result<Project<'w>, ProjectError> {
        let inputs = Inputs::case(dir, Listing::Written(written))?;
        Ok(Project::of(world, code, (inputs, Trigger::FullReport), CatalogCell::Lent(catalog)))
    }

    /// The door into pack code.
    pub fn host(&self) -> &PackHost<'w> {
        &self.host
    }

    /// The level.
    pub(crate) fn level(&self) -> Level {
        self.inputs.level
    }

    /// The repository root; `None` at user level and outside a repository.
    pub fn root(&self) -> Option<&Path> {
        self.inputs.root()
    }

    /// The repository, its root and id; `None` at user level and outside a repository.
    pub fn repository(&self) -> Option<&Repository> {
        self.inputs.repository.as_ref()
    }

    /// The repository's servers as this Project places, starts and reaches them (`forge` runs `forge serve …`).
    pub fn runtime<'p>(&'p self, forge: &'p Path) -> Runtime<'p> {
        Runtime::new(self.world, forge, self.repository(), &self.host)
    }

    /// The level's base and the id of its state: the repository's root and id; at user level Claude Code's
    /// configuration directory (10 "Level"); `None` outside a repository, or at user level without that directory.
    pub fn base(&self) -> Option<(PathBuf, RepoId)> {
        match (&self.inputs.repository, self.inputs.level) {
            (Some(r), _) => Some((r.root.clone(), r.id.clone())),
            (None, Level::User) => {
                self.world.env.claude_config_dir().map(|c| (c.clone(), RepoId::of_physical_path(&c)))
            }
            (None, Level::Project) => None,
        }
    }

    /// The trigger the Project was opened under (08.69).
    pub(crate) fn trigger(&self) -> Trigger {
        self.trigger
    }

    /// The packs: the bundled ones and the project's (or a packs directory), loaded once. Every load issue fails
    /// it, the same for every asker (02.51–02.53).
    pub fn catalog(&self) -> Result<&Catalog, ProjectError> {
        match &self.catalog {
            CatalogCell::Lent(c) => Ok(c),
            CatalogCell::Load(packs, cell) => cell.get_or_init(|| self.load(packs)).as_ref().map_err(Clone::clone),
        }
    }

    /// The issues of loading the packs: every warning when they load, every issue when they do not (02.58).
    pub fn load_issues(&self) -> Result<Vec<Issue>, ProjectError> {
        match self.catalog() {
            Ok(c) => Ok(c.warnings().iter().cloned().collect()),
            Err(ProjectError::Packs(issues)) => Ok(issues),
            Err(e) => Err(e),
        }
    }

    /// The project's own packs and items (`.forge/`), as the loader reads them, read once; none without a root.
    fn own_packs(&self) -> Result<&FileTree, ProjectError> {
        let read = || match self.root() {
            Some(root) => FileTree::project(root).map_err(|e| ProjectError::io(root.join(".forge"), &e)),
            None => Ok(FileTree::empty()),
        };
        self.written.packs.get_or_init(read).as_ref().map_err(Clone::clone)
    }

    /// The bytes of `forge.yaml`, read once.
    fn config_bytes(&self, root: &Path) -> Result<Option<&Vec<u8>>, ProjectError> {
        let read = || read_optional(&root.join(PROJECT_FILE));
        self.written.config.get_or_init(read).as_ref().map(Option::as_ref).map_err(Clone::clone)
    }

    /// The bytes of the personal file, read once.
    fn personal_bytes(&self, root: &Path) -> Result<Option<&Vec<u8>>, ProjectError> {
        let read = || read_optional(&root.join(PERSONAL_FILE));
        self.written.personal.get_or_init(read).as_ref().map(Option::as_ref).map_err(Clone::clone)
    }

    /// The fingerprint of what the stages are built from besides the repository's files (09.20): this Forge's version,
    /// the records, and `forge.yaml`, the personal file and the project's packs and items as the stages read them.
    pub(crate) fn fingerprint(&self, records: &[PathBuf]) -> Result<String, ProjectError> {
        let hash = |b: Option<&Vec<u8>>| b.map_or_else(|| "absent".to_owned(), |b| Sha256Hex::of_bytes(b).to_string());
        let mut text = format!("forge {}\nbundled {}\n", forge_core::FORGE_VERSION, FileTree::BUNDLED_DIGEST);
        for r in records {
            text.push_str(&format!("{}\t{}\n", r.display(), hash(read_optional(r)?.as_ref())));
        }
        if let Some(root) = self.root() {
            text.push_str(&format!("{PROJECT_FILE}\t{}\n", hash(self.config_bytes(root)?)));
            text.push_str(&format!("{PERSONAL_FILE}\t{}\n", hash(self.personal_bytes(root)?)));
            text.push_str(&self.own_packs()?.digest());
        }
        Ok(Sha256Hex::of_bytes(text.as_bytes()).to_string())
    }

    #[expect(clippy::disallowed_methods, reason = "the Project is the one place the packs are loaded")]
    fn load(&self, packs: &Packs) -> Result<Catalog, ProjectError> {
        let (project, bundled_checks) = match packs {
            Packs::Level(checks) => (self.own_packs()?.clone(), *checks),
            Packs::Dir(dir) => {
                let shown = dir.to_string_lossy().into_owned();
                (FileTree::packs_dir(dir, &shown).map_err(|e| ProjectError::io(dir, &e))?, BundledChecks::Full)
            }
        };
        let load = Load { bundled: FileTree::bundled(), project, bundled_checks };
        Catalog::load(&load, &self.code).map_err(|issues| ProjectError::Packs(issues.into_vec()))
    }

    #[expect(clippy::disallowed_methods, reason = "the Project is the one reader of forge.yaml and the personal file")]
    fn configs(&self) -> Result<&Configs, ProjectError> {
        let read = || {
            let catalog = self.catalog()?;
            // a written case's files are what it is about, never its configuration (04.126, 05.106)
            let (Some(root), Listing::Git) = (self.root(), &self.inputs.listing) else {
                return Ok(Configs {
                    config: ProjectConfig::default(),
                    personal: PersonalConfig::default(),
                    config_exists: false,
                });
            };
            let refused = |i: forge_packs::Issues| ProjectError::Refused(i.errors().cloned().collect());
            let (config, config_exists) = match self.config_bytes(root)? {
                Some(b) => (ProjectConfig::parse(catalog, PROJECT_FILE, b).map_err(refused)?, true),
                None => (ProjectConfig::default(), false),
            };
            let personal = match self.personal_bytes(root)? {
                Some(b) => PersonalConfig::parse(catalog, PERSONAL_FILE, b).map_err(refused)?,
                None => PersonalConfig::default(),
            };
            Ok(Configs { config, personal, config_exists })
        };
        self.configs.get_or_init(read).as_ref().map_err(Clone::clone)
    }

    /// `forge.yaml` (the default when absent, without a root, and for a written case).
    pub fn config(&self) -> Result<&ProjectConfig, ProjectError> {
        self.configs().map(|c| &c.config)
    }

    /// The personal file (the default when absent).
    pub(crate) fn personal(&self) -> Result<&PersonalConfig, ProjectError> {
        self.configs().map(|c| &c.personal)
    }

    /// Whether `forge.yaml` exists.
    pub fn config_exists(&self) -> Result<bool, ProjectError> {
        self.configs().map(|c| c.config_exists)
    }

    /// The ids of `forge.yaml` and the personal file that name nothing loaded (07.13).
    pub fn unknown_ids(&self) -> Result<Vec<UnknownId>, ProjectError> {
        let c = self.configs()?;
        let project = c.config.notes.iter().map(|n| UnknownId::of(PROJECT_FILE, n));
        Ok(project.chain(c.personal.notes.iter().map(|n| UnknownId::of(PERSONAL_FILE, n))).collect())
    }

    /// Stops on ids that name nothing (07.13: apply, diff and check exit 2 before anything else).
    pub fn refuse_unknown_ids(&self) -> Result<(), ProjectError> {
        let unknown = self.unknown_ids()?;
        if unknown.is_empty() { Ok(()) } else { Err(ProjectError::UnknownIds(unknown)) }
    }

    /// The packages a manifest's text declares (03.24), `path` relative to its unit: what an edit would add to it
    /// is read without the project facts (04.111).
    pub fn declared_in(&self, path: &str, text: &str) -> Result<BTreeSet<(EcosystemId, String)>, ProjectError> {
        let read = forge_model::declarations_in(self.catalog()?.ecosystems(), &self.host, path, text);
        let found = read.into_iter().flatten().flat_map(|(source, found)| found.into_iter().map(move |d| (source, d)));
        Ok(found.map(|(source, d)| (source.ecosystem.clone(), d.name)).collect())
    }

    /// Hands `f` the stages, each built at most once while `f` runs (decision 6: the plan borrows the facts and the
    /// catalog, so they live in this frame and never outlive the Project).
    pub fn with<'e, R>(&'e self, f: impl for<'s> FnOnce(&'s Stages<'s, 'e>) -> R) -> R {
        let cells = Cells::default();
        f(&Stages::new(self, &cells))
    }
}
