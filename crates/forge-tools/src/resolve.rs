//! Resolution (06.11–06.32): which executable runs tool T in unit U, at which version, decided once per (tool,
//! unit) per process by the one [`ToolTable`] of a Project. A resolution is a [`ResolvedTool`] with its
//! [`Provenance`], or a typed [`Unavailable`] reason rendered as a note in one place (06.29).

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use crate::served::Servers;
use forge_core::fs::is_executable;
use forge_core::ids::{ReleaseVersion, ToolId};
use forge_core::output::{NextBy, Note, NoteKind};
use forge_core::platform::Platform;
use forge_core::relpath::upward;
use forge_core::version::Version;
use forge_core::world::env::Env;
use forge_core::world::home::{Home, RepoId};
use forge_core::world::http::Http;
use forge_core::world::proc::Proc;
use forge_packs::model::environment::LaunchHole;
use forge_packs::model::support::Source;
use forge_sdk::action::Downloads;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::provision::{InstallFailure, Pin, ProvisionError, ProvisionWorld, Provisioner, no_platform, platform_name};
use crate::runner::{SearchPath, ToolRunner};
use forge_packs::model::support::Tool;
use forge_packs::model::tool_version::VersionFrom;

use crate::unit::{EnvironmentRecord, UnitView, environments_of};
use crate::versions::{Identity, Printed, VersionCache};
use forge_packs::Catalog;

/// Where a resolved executable came from; recorded with it, never worked out again from its path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, strum::Display)]
#[serde(rename_all = "kebab-case")]
#[strum(serialize_all = "kebab-case")]
pub enum Provenance {
    /// In the unit's environment, inside the repository.
    Repo,
    /// In the unit's environment, outside the repository (03.66).
    Environment,
    /// The project's tool, run by its environment's `launch` (06.18).
    Launcher,
    /// Outside the repository, on the search path.
    Machine,
    /// Forge's installed pin.
    Pin,
    /// A copy on the search path that reports exactly the pinned version.
    PinOnPath,
}

/// A tool that runs in a unit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedTool {
    /// The tool the caller named (the one rules name, `terraform`).
    pub requested: ToolId,
    /// The tool that runs, after substitution (`tofu`); notes and findings name it (06.27).
    pub tool: ToolId,
    /// The program and the words before the tool's own arguments (`[…/uv, run, -q, --frozen, ruff]`).
    pub argv: Vec<String>,
    /// Where it came from.
    pub provenance: Provenance,
    /// Its version: read only for a tool Forge drives (a tool file with `releases`); one it only finds has none.
    pub version: Option<Version>,
    /// The config file its runs are given: the person's personal layer for the unit when one applies (06.45,
    /// 06.66), else Forge's layer where the project has no config for the tool (06.61).
    pub personal_layer: Option<PathBuf>,
    /// What the project's configuration of the tool in the unit's own directory sets, where one of its templates asks
    /// (06.176).
    #[serde(default)]
    pub settings: Option<Value>,
    /// The project's files its templates give in place of Forge's, by the name they say (06.178).
    #[serde(default)]
    pub theirs: BTreeMap<String, PathBuf>,
    /// The values its templates may name (06.150): its unit's environment's (`environment.<value>`) and its
    /// provided ones (06.151), each a list of items.
    #[serde(default)]
    pub values: BTreeMap<String, Vec<String>>,
    /// What the resolution says beside it (06.20, 06.151), given with the rule that runs it.
    #[serde(default)]
    pub notes: Vec<String>,
}

/// Why a tool cannot run in a unit (spec 06 "Unavailable"); each reason gives exactly one note (06.29).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "kebab-case", tag = "reason")]
pub enum Unavailable {
    /// No pack defines the tool.
    #[error("Forge has no tool {tool}")]
    NoTool {
        /// The id asked for.
        tool: ToolId,
    },
    /// No source yielded an executable.
    #[error("skipped: {label} is not installed (looked in {})", .looked.iter().map(ToString::to_string).collect::<Vec<_>>().join(", "))]
    NotInstalled {
        /// The tool's label.
        label: String,
        /// The provenances looked in, in order.
        looked: Vec<Provenance>,
    },
    /// Forge's pin is not installed, and nothing on the search path is that version.
    #[error("skipped: Forge's {tool} {pin} is not installed{}", other_copy(.tool, .on_path.as_ref()))]
    PinMissing {
        /// The tool.
        tool: ToolId,
        /// The pin.
        pin: ReleaseVersion,
        /// A copy on the search path that reports another version.
        on_path: Option<(PathBuf, String)>,
    },
    /// The executable's version could not be read.
    #[error("skipped: the version of {tool} could not be read ({why})")]
    VersionUnreadable {
        /// The tool.
        tool: ToolId,
        /// What asking for it gave.
        why: String,
    },
    /// The tool file does not cover the version, and says such a version is absent (06.28).
    #[error("not enforced: {}", uncovered(.tool, .version, .covers.as_ref()))]
    NotCovered {
        /// The tool.
        tool: ToolId,
        /// The version found.
        version: Version,
        /// The oldest release it covers.
        covers: Option<Version>,
    },
    /// Forge pins no asset for this platform.
    #[error("{}", no_platform(.tool, .version, .platform))]
    NoPlatform {
        /// The tool.
        tool: ToolId,
        /// The pin.
        version: ReleaseVersion,
        /// The platform, as Forge names it.
        platform: String,
    },
    /// Installing the pin failed (or failed before and is not retried here).
    #[error("{}", .failure.text)]
    InstallFailed {
        /// The tool.
        tool: ToolId,
        /// The install error.
        failure: InstallFailure,
    },
}

impl Unavailable {
    /// The version problem it is, as `forge apply` and `forge status` list it (06.42): its note's text without
    /// `not enforced: `; `None` for a reason that is not about the version.
    pub fn version_problem(&self) -> Option<String> {
        match self {
            Unavailable::NotCovered { tool, version, covers } => Some(uncovered(tool, version, covers.as_ref())),
            _ => None,
        }
    }

    /// Its note kind (06.29).
    pub fn note_kind(&self) -> NoteKind {
        match self {
            Unavailable::NoTool { .. } => NoteKind::ForgeFailure,
            Unavailable::NotInstalled { .. }
            | Unavailable::PinMissing { .. }
            | Unavailable::VersionUnreadable { .. }
            | Unavailable::NoPlatform { .. } => NoteKind::MissingTool,
            Unavailable::NotCovered { .. } => NoteKind::NotEnforced,
            Unavailable::InstallFailed { failure, .. } => failure.kind,
        }
    }

    /// Its one note (06.29). The caller attaches it to the rule that needs the tool (06.30).
    pub fn note(&self) -> Note {
        let note = Note::new(self.note_kind(), self.to_string());
        match self {
            Unavailable::NotInstalled { label, .. } => note.next(
                NextBy::Claude,
                format!("install this project's development dependencies ({label} is missing here)"),
            ),
            Unavailable::PinMissing { .. } => note.next(NextBy::Person, format!("{} apply", forge_core::PROGRAM)),
            _ => note,
        }
    }

    fn from_provision(pin: &Pin, e: &ProvisionError, platform: Option<Platform>) -> Unavailable {
        match e {
            ProvisionError::NoPlatform { .. } => Unavailable::NoPlatform {
                tool: pin.tool.clone(),
                version: pin.version.clone(),
                platform: platform_name(platform),
            },
            other => Unavailable::InstallFailed {
                tool: pin.tool.clone(),
                failure: InstallFailure { kind: other.note_kind(), text: other.to_string() },
            },
        }
    }
}

/// What a version the tool file does not cover leaves (06.36, 06.42): `no Forge tool file covers <tool> <version>`,
/// then ` (Forge drives <tool> <the releases it covers>)` when the tool file covers some release.
fn uncovered(tool: &ToolId, version: &Version, covers: Option<&Version>) -> String {
    match covers {
        Some(from) => format!("no Forge tool file covers {tool} {version} (Forge drives {tool} {from} and later)"),
        None => format!("no Forge tool file covers {tool} {version}"),
    }
}

/// The copy of `tool` on PATH that is not Forge's pin, as the pin's absence says it.
fn other_copy(tool: &ToolId, on_path: Option<&(PathBuf, String)>) -> String {
    on_path.map_or_else(String::new, |(path, v)| format!("; the {tool} on PATH ({}) is {v}", path.display()))
}

/// The answer for one (tool, unit).
pub type Resolution = Result<ResolvedTool, Unavailable>;

/// How long a version question may take (06.165).
const VERSION_TIMEOUT: Duration = Duration::from_secs(30);

/// An executable a source yielded, before its version is known.
struct Found {
    argv: Vec<String>,
    exe: PathBuf,
    provenance: Provenance,
    /// The version, when the source already knows it (a pin, a pin on the path).
    version: Option<Version>,
}

impl Found {
    /// The executable `exe`, run as itself.
    fn at(exe: PathBuf, provenance: Provenance, version: Option<Version>) -> Found {
        Found { argv: vec![exe.to_string_lossy().into_owned()], exe, provenance, version }
    }
}

/// What the sources gave.
enum Search {
    Found(Found),
    Missing { looked: Vec<Provenance>, pin_missing: Option<Unavailable> },
    Failed(Unavailable),
}

impl Search {
    /// What was found, or why nothing was for the tool labelled `label`.
    fn found(self, label: &str) -> Result<Found, Unavailable> {
        match self {
            Search::Found(f) => Ok(f),
            Search::Failed(u) | Search::Missing { pin_missing: Some(u), .. } => Err(u),
            Search::Missing { looked, pin_missing: None } => {
                Err(Unavailable::NotInstalled { label: label.to_owned(), looked })
            }
        }
    }
}

/// The tool table of a Project (06.11): the catalog, the search path, the version cache, provisioning under the
/// invocation's downloads (06.96) and the resolution of each (tool, unit), made at most once while the process runs.
/// The one place that answers "which executable, which version" (ARCHITECTURE invariant 2), built by forge-project
/// alone (invariant 9) and handed to every user of a tool: a run, apply's analysis and setups, audits, servers, the
/// hook, pack code.
pub struct ToolTable<'w> {
    catalog: &'w Catalog,
    provisioner: Provisioner<'w>,
    proc: &'w Proc,
    env: &'w Env,
    /// The `PATH` Forge read at startup, without Forge's launcher directories (06.23, 06.102).
    inherited: Vec<PathBuf>,
    /// Forge's path directories, then `inherited`: made when first asked.
    search: OnceLock<SearchPath>,
    servers: Option<Box<dyn Servers>>,
    versions: VersionCache,
    /// The level's base: where unit directories are.
    root: PathBuf,
    platform: Option<Platform>,
    per_run: Mutex<BTreeMap<String, Result<Printed, String>>>,
    /// Each (tool, unit directory)'s resolution, made once: a cell per key, so two threads asking the same key wait
    /// for one resolution and different keys resolve at once.
    resolutions: Mutex<BTreeMap<(ToolId, String), Once>>,
}

/// A resolution made at most once.
type Once = Arc<OnceLock<Resolution>>;

impl fmt::Debug for ToolTable<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ToolTable").field("root", &self.root).finish_non_exhaustive()
    }
}

/// What a tool table is built from.
pub struct TableParts<'w> {
    /// The cache and state roots.
    pub home: &'w Home,
    /// Downloads.
    pub http: &'w Http,
    /// Processes.
    pub proc: &'w Proc,
    /// The variables Forge was started with, which what a program is asked may depend on (06.151).
    pub env: &'w Env,
    /// The catalog, whose tools it resolves.
    pub catalog: &'w Catalog,
    /// The level's base (the repository root, Claude Code's directory at user level); `None` outside a repository.
    pub base: Option<PathBuf>,
    /// The repository whose failure memory it keeps (06.94); `None` outside a repository and at user level.
    pub repo: Option<RepoId>,
    /// The `PATH` Forge read at startup.
    pub path: Vec<PathBuf>,
    /// The repository's running servers, which every tool run asks first (06.155).
    pub servers: Option<Box<dyn Servers>>,
    /// The invocation's downloads: its trigger's run policy cell (06.96).
    pub downloads: Downloads,
}

impl<'w> ToolTable<'w> {
    /// The tool table of a Project. Called once, by forge-project (clippy `disallowed_methods`).
    pub fn new(parts: TableParts<'w>) -> ToolTable<'w> {
        let launchers = parts.home.launch_root();
        let inherited: Vec<PathBuf> = parts.path.into_iter().filter(|d| !d.starts_with(&launchers)).collect();
        let root = parts.base.unwrap_or_default();
        let provisioner = Provisioner::new(ProvisionWorld {
            home: parts.home,
            repo: parts.repo,
            http: parts.http,
            proc: parts.proc,
            search: SearchPath::new(Vec::new(), inherited.clone()),
            catalog: parts.catalog,
            platform: Platform::current(),
            downloads: parts.downloads,
        });
        ToolTable {
            catalog: parts.catalog,
            provisioner,
            proc: parts.proc,
            env: parts.env,
            inherited,
            search: OnceLock::new(),
            servers: parts.servers,
            versions: VersionCache::new(parts.home),
            root,
            platform: Platform::current(),
            per_run: Mutex::new(BTreeMap::new()),
            resolutions: Mutex::new(BTreeMap::new()),
        }
    }

    /// The catalog whose tools it resolves.
    pub fn catalog(&self) -> &'w Catalog {
        self.catalog
    }

    /// The search path (06.23): Forge's path directories of its pinned tools, then the inherited `PATH`.
    fn search_path(&self) -> &SearchPath {
        self.search.get_or_init(|| {
            let exposed = self.provisioner.path_dirs(self.catalog.tools().map(|s| &s.id));
            SearchPath::new(exposed, self.inherited.clone())
        })
    }

    /// The repository's running servers (the served port, 06.155): what a run's code questions ask (04.27).
    pub fn servers(&self) -> Option<&dyn Servers> {
        self.servers.as_deref()
    }

    /// The runner every tool process goes through (06.43), asking the running servers first (06.155).
    pub fn runner(&self) -> ToolRunner<'_> {
        ToolRunner::new((self.proc, self.home()), self.search_path(), self.servers.as_deref())
    }

    /// The cross-run cache of versions and other kept answers.
    pub fn versions(&self) -> &VersionCache {
        &self.versions
    }

    /// The variables every process of `tool` is launched with (06.44).
    pub fn variables(&self, tool: &Tool) -> BTreeMap<String, Option<String>> {
        crate::runner::variables(tool, self.proc, self.home())
    }

    /// The variables Forge was started with.
    pub(crate) fn env(&self) -> &'w Env {
        self.env
    }

    /// The provisioner.
    pub fn provisioner(&self) -> &Provisioner<'w> {
        &self.provisioner
    }

    /// The invocation's downloads (06.96).
    pub fn downloads(&self) -> Downloads {
        self.provisioner.downloads()
    }

    fn home(&self) -> &'w Home {
        self.provisioner.home()
    }

    /// The resolution of `tool` in `unit`, made the first time it is asked and the same for every later asker
    /// (06.11), whichever thread asks.
    pub fn resolve(&self, unit: &dyn UnitView, tool: &ToolId) -> Resolution {
        let cell = {
            let mut all = self.resolutions.lock().unwrap_or_else(PoisonError::into_inner);
            Arc::clone(all.entry((tool.clone(), unit.dir().to_owned())).or_default())
        };
        cell.get_or_init(|| self.resolve_now(unit, tool)).clone()
    }

    /// Resolves `tool` in `unit`: substitutes first (06.26), then the tool's sources in order. Asked by
    /// [`ToolTable::resolve`] at most once per (tool, unit).
    fn resolve_now(&self, unit: &dyn UnitView, tool: &ToolId) -> Resolution {
        let Some(spec) = self.catalog.tool(tool) else {
            return Err(Unavailable::NoTool { tool: tool.clone() });
        };
        let substitute = spec.substitutes.iter().find(|s| unit.holds(&s.when));
        self.resolve_one(unit, tool, substitute.map_or(tool, |s| &s.tool))
    }

    fn resolve_one(&self, unit: &dyn UnitView, requested: &ToolId, id: &ToolId) -> Resolution {
        let spec = self.catalog.tool(id).ok_or_else(|| Unavailable::NoTool { tool: id.clone() })?;
        let mut declared_missing = None;
        let mut found = self.search(unit, spec, &mut declared_missing).found(&spec.label)?;
        let mut said = None;
        let resolved = |found: Found, version: Option<Version>, said: Option<String>| {
            let mut notes = Vec::from_iter(said);
            if let Some(missing) = &declared_missing
                && found.provenance != Provenance::Launcher
            {
                let v = version.as_ref().map(|v| format!(" {v}")).unwrap_or_default();
                notes.push(format!("{missing}; Forge's {id}{v} runs instead"));
            }
            let values = self.values(unit, spec, &mut notes);
            ResolvedTool {
                requested: requested.clone(),
                tool: id.clone(),
                argv: found.argv,
                provenance: found.provenance,
                version,
                personal_layer: crate::config::run_layer(spec, unit.root(), unit.dir()),
                settings: spec.asks_settings().then(|| crate::config::own(spec, unit.root(), unit.dir())).flatten(),
                theirs: crate::config::theirs(spec, unit.root(), unit.dir()),
                values,
                notes,
            }
        };
        // A tool Forge does not drive is found and reported, never asked its version (06 "Tool"): it has the
        // version its pin gives, or none.
        if !spec.is_driven() {
            let version = found.version.clone();
            return Ok(resolved(found, version, None));
        }
        let mut version = match found.version.clone() {
            Some(v) => v,
            None => {
                let unreadable = |why| Unavailable::VersionUnreadable { tool: id.clone(), why };
                match (self.printed(unit, spec, &found).map_err(unreadable)?, spec.tested()) {
                    (Printed::Version(version), _) => version,
                    // 06.29
                    (Printed::Nothing, tested) => {
                        let tested = tested.cloned().ok_or_else(|| unreadable("it prints none".to_owned()))?;
                        let assumed =
                            format!("{id} prints no version; Forge drives it as {tested}, the newest it knows");
                        said = spec.changes_by_release().then_some(assumed);
                        tested
                    }
                }
            }
        };
        // A copy found before the pin whose version the tool file does not cover gives way to the pin, when the tool
        // has one.
        if !spec.covers(&version)
            && found.provenance != Provenance::Pin
            && spec.is_pinned()
            && let Some(pin) = spec.pin.as_ref()
            && let Some(exe) = self.pin_exe(pin)
        {
            found = Self::pinned(pin, exe, Provenance::Pin);
            version = pin.version.version().clone();
            said = None;
        }
        if !spec.covers(&version) && spec.absent_when_not_covered() {
            return Err(Unavailable::NotCovered { tool: id.clone(), version, covers: spec.oldest().cloned() });
        }
        Ok(resolved(found, Some(version), said))
    }

    /// The pin's executable: installed, else installed now when the network is allowed (06.24).
    fn pin_exe(&self, pin: &Pin) -> Option<PathBuf> {
        self.provisioner.ensure(pin).ok()
    }

    /// The folder Forge's pin is installed in, installed now when the network is allowed (06.24).
    pub(crate) fn pin_dir(&self, pin: &Pin) -> Result<PathBuf, Unavailable> {
        let missing = || Unavailable::PinMissing { tool: pin.tool.clone(), pin: pin.version.clone(), on_path: None };
        match self.provisioner.ensure(pin) {
            Ok(exe) => self.dir_of(pin, &exe).ok_or_else(missing),
            Err(ProvisionError::Remembered(failure)) => {
                Err(Unavailable::InstallFailed { tool: pin.tool.clone(), failure })
            }
            Err(e) if self.downloads() == Downloads::Allowed => {
                Err(Unavailable::from_provision(pin, &e, self.platform))
            }
            Err(_) => Err(missing()),
        }
    }

    /// The folder of Forge's install of `pin` that holds `exe` (its links followed), if one does.
    fn dir_of(&self, pin: &Pin, exe: &Path) -> Option<PathBuf> {
        let real = fs::canonicalize(exe).unwrap_or_else(|_| exe.to_path_buf());
        self.home()
            .tool_cache_layers()
            .into_iter()
            .map(|l| l.tool_dir(&pin.tool, &pin.version))
            .map(|d| fs::canonicalize(&d).unwrap_or(d))
            .find(|d| real.starts_with(d))
    }

    fn on_path(&self, spec: &Tool) -> Option<PathBuf> {
        spec.programs.iter().find_map(|n| self.search_path().find(n))
    }

    /// The launch words with their program at its resolved path when the program is a Forge tool (06.18): that
    /// tool's one resolution in the unit (06.11), else its pin when its own sources do not name it (a pinned source
    /// already tried it), else `None`; a launcher leading back to the tool is refused at load (06.18). Its pin is
    /// never exposed (06.102); a program that is no Forge tool stays a word looked up on the search path.
    fn launch_words(&self, unit: &dyn UnitView, spec: &Tool, mut argv: Vec<String>) -> Option<Vec<String>> {
        let Ok(program) = ToolId::parse(&argv[0]) else {
            return Some(argv);
        };
        let Some(launcher) = self.catalog.tool(&program).filter(|l| l.id != spec.id) else {
            return Some(argv);
        };
        let words = match self.resolve(unit, &program) {
            Ok(t) => t.argv,
            Err(_) if !launcher.is_pinned() => {
                vec![self.pin_exe(launcher.pin.as_ref()?)?.to_string_lossy().into_owned()]
            }
            Err(_) => return None,
        };
        argv.splice(0..1, words);
        Some(argv)
    }

    /// `declared_missing`: set when the project's entry found nothing in a unit that declares the tool (06.20).
    fn search(&self, unit: &dyn UnitView, spec: &Tool, declared_missing: &mut Option<String>) -> Search {
        let mut looked = Vec::new();
        let mut pin_missing = None;
        for source in &spec.sources {
            let searched = match source {
                Source::Project => {
                    looked.push(Provenance::Repo);
                    let found = Self::in_repository(unit, spec).or_else(|| self.in_environment(unit, spec));
                    if found.is_none() && unit.declares(spec) {
                        *declared_missing = Some(Self::declared_missing(unit, spec));
                    }
                    found.map(Search::Found)
                }
                Source::Pinned => {
                    looked.push(Provenance::Pin);
                    spec.pin.as_ref().and_then(|pin| self.pin_search(spec, pin, &mut pin_missing))
                }
                Source::Path => {
                    looked.push(Provenance::Machine);
                    self.on_path(spec).map(|exe| {
                        let from_forge = exe.starts_with(self.home().path_root());
                        Search::Found(Found::at(
                            exe,
                            if from_forge { Provenance::Pin } else { Provenance::Machine },
                            None,
                        ))
                    })
                }
            };
            if let Some(s) = searched {
                return s;
            }
        }
        looked.dedup();
        Search::Missing { looked, pin_missing }
    }

    /// The tool's program that is a file of the repository, in the unit or the nearest directory above it (06.171).
    fn in_repository(unit: &dyn UnitView, spec: &Tool) -> Option<Found> {
        let names: Vec<&str> = spec.in_repository.iter().map(String::as_str).collect();
        let exe = upward(unit.dir(), &names).map(|(_, _, p)| unit.root().join(p)).find(|p| is_executable(p))?;
        Some(Found::at(exe, Provenance::Repo, None))
    }

    /// The tool in the unit's environment (06.17), or run by its `launch` (06.18).
    fn in_environment(&self, unit: &dyn UnitView, spec: &Tool) -> Option<Found> {
        let names = &spec.programs;
        let first = names.first().map_or(spec.id.as_str(), String::as_str);
        for env in environments_of(unit, spec) {
            let installed = env.bin.as_ref().and_then(|d| names.iter().map(|n| d.join(n)).find(|p| is_executable(p)));
            let runs = env.runs_on.as_ref().is_none_or(|on| spec.runs_on.is_empty() || spec.runs_on.contains(on));
            if let Some(launch) = env.launch.as_ref().filter(|_| runs)
                && (installed.is_some() || (env.bin.is_none() && unit.declares(spec)))
            {
                let words = launch.iter().map(|w| w.fill(|LaunchHole::Program| first.into())).collect();
                if let Some(argv) = self.launch_words(unit, spec, words) {
                    return Some(Found {
                        exe: PathBuf::from(&argv[0]),
                        argv,
                        provenance: Provenance::Launcher,
                        version: None,
                    });
                }
            }
            if let Some(exe) = installed {
                let provenance = if env.inside { Provenance::Repo } else { Provenance::Environment };
                return Some(Found::at(exe, provenance, None));
            }
        }
        None
    }

    /// The first half of 06.20's note: where the declared tool was looked for.
    fn declared_missing(unit: &dyn UnitView, spec: &Tool) -> String {
        match environments_of(unit, spec).first() {
            Some(env) => format!(
                "the project declares {} but its environment ({}) does not have it",
                spec.id,
                env.place(unit.root())
            ),
            None => format!("the project declares {} but no environment of it was found", spec.id),
        }
    }

    /// The values the tool's templates may name in the unit (06.150): its environment's, then those it takes from
    /// other tools.
    fn values(&self, unit: &dyn UnitView, spec: &Tool, notes: &mut Vec<String>) -> BTreeMap<String, Vec<String>> {
        let env: Option<&EnvironmentRecord> = environments_of(unit, spec).into_iter().next();
        let mut values: BTreeMap<String, Vec<String>> =
            env.iter().flat_map(|e| &e.values).map(|(k, v)| (k.name(), v.clone())).collect();
        for (name, value) in &spec.values {
            let items = crate::asked::items(self, unit, (spec, value), &values, notes);
            values.insert(name.clone(), items);
        }
        values
    }

    /// The tool's pin: installed (installed now when the network is allowed); offline, a copy on the search path
    /// that reports exactly the pin (06.24, 06.25). `None` when there is neither, why kept in `pin_missing`.
    fn pin_search(&self, spec: &Tool, pin: &Pin, pin_missing: &mut Option<Unavailable>) -> Option<Search> {
        let failed = match self.provisioner.ensure(pin) {
            Ok(exe) => return Some(Search::Found(Self::pinned(pin, exe, Provenance::Pin))),
            Err(e) if self.downloads() == Downloads::Allowed => {
                return Some(Search::Failed(Unavailable::from_provision(pin, &e, self.platform)));
            }
            Err(ProvisionError::Remembered(f)) => Some(f),
            Err(_) => None,
        };
        let on_path = self.on_path(spec).map(|exe| {
            let v = match self.ask_cached(spec, &exe, &[exe.to_string_lossy().into_owned()]) {
                Ok(Printed::Version(version)) => Some(version),
                Ok(Printed::Nothing) | Err(_) => None,
            };
            (exe, v)
        });
        if let Some((exe, Some(v))) = &on_path
            && v == pin.version.version()
        {
            return Some(Search::Found(Found::at(exe.clone(), Provenance::PinOnPath, Some(v.clone()))));
        }
        if let Some(failure) = failed {
            return Some(Search::Failed(Unavailable::InstallFailed { tool: pin.tool.clone(), failure }));
        }
        pin_missing.get_or_insert(Unavailable::PinMissing {
            tool: pin.tool.clone(),
            pin: pin.version.clone(),
            on_path: on_path.and_then(|(exe, v)| Some((exe, v?.to_string()))),
        });
        None
    }

    fn pinned(pin: &Pin, exe: PathBuf, provenance: Provenance) -> Found {
        Found::at(exe, provenance, Some(pin.version.version().clone()))
    }

    /// What the tool found says of its version; `None`: it did not run, or its package's manifest says none.
    fn printed(&self, unit: &dyn UnitView, spec: &Tool, found: &Found) -> Result<Printed, String> {
        let read = &spec.version;
        if read.from == VersionFrom::Package {
            let real = fs::canonicalize(&found.exe).unwrap_or_else(|_| found.exe.clone());
            let none = || format!("the package of {} says none", real.display());
            return unit.manifest_version(spec, &real).map(Printed::Version).ok_or_else(none);
        }
        // A launcher's or a per-run version is what runs in the unit's directory: asked there, once per run, and never
        // kept (06.13, 06.14).
        if found.provenance == Provenance::Launcher || !read.cached {
            let dir = unit.root().join(unit.dir());
            let ask = || self.ask(spec, &found.argv, &read.args, Some(&dir));
            let key = format!("{}|{}|{}", unit.dir(), found.argv.join(" "), read.args.join(" "));
            if let Ok(mut m) = self.per_run.lock() {
                return m.entry(key).or_insert_with(ask).clone();
            }
            return ask();
        }
        self.ask_cached(spec, &found.exe, &found.argv)
    }

    fn ask_cached(&self, spec: &Tool, exe: &Path, argv: &[String]) -> Result<Printed, String> {
        let args = &spec.version.args;
        let identity = Identity::of(exe);
        if let Some(kept) = identity.as_ref().and_then(|id| self.versions.get(id, args)) {
            return Ok(kept);
        }
        let printed = self.ask(spec, argv, args, None)?;
        if let Some(id) = &identity {
            self.versions.put(id, args, &printed);
        }
        Ok(printed)
    }

    /// Runs the executable with the version words, through the runner (06.43), in `dir` when the answer depends on it.
    fn ask(&self, spec: &Tool, argv: &[String], args: &[String], dir: Option<&Path>) -> Result<Printed, String> {
        let words: Vec<String> = argv.iter().chain(args).cloned().collect();
        let runner = self.runner();
        let inv = runner.invocation(spec, &words).timeout(VERSION_TIMEOUT);
        let inv = dir.into_iter().fold(inv, |inv, dir| inv.cwd(dir));
        let out = runner
            .run(&spec.id, &inv)
            .map_err(|failure| failure.to_string().trim_start_matches("skipped: ").to_owned())?;
        match Version::first_in(&out.stdout).or_else(|| Version::first_in(&out.stderr)) {
            Some(version) => Ok(Printed::Version(version)),
            // one that failed did not say that it has none
            None if out.code() == Some(0) => Ok(Printed::Nothing),
            None => {
                let said = out.both();
                let said = said.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("nothing");
                Err(format!("`{}` said: {said}", words.join(" ")))
            }
        }
    }

    /// Writes back the cross-run version cache.
    pub fn finish(&self) {
        self.versions.save();
    }
}

/// The name of the program `argv` runs: the last word of a launcher's, else that of its executable.
pub(crate) fn program_of(argv: &[String]) -> String {
    match argv {
        [exe] => Path::new(exe).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        [.., last] => last.clone(),
        [] => String::new(),
    }
}

/// `argv` running another program of the same package, `name`: beside the resolved one, or in its place in a
/// launcher's words; `None` when it is not there, or cannot be executed.
pub(crate) fn run_as(argv: &[String], name: &str) -> Option<Vec<String>> {
    let mut argv = argv.to_vec();
    if program_of(&argv) != name {
        match argv.as_mut_slice() {
            [one] => {
                let beside = Path::new(one).with_file_name(name);
                *one = is_executable(&beside).then(|| beside.to_string_lossy().into_owned())?;
            }
            [.., last] => *last = name.to_owned(),
            [] => return None,
        }
    }
    Some(argv)
}

/// The names the agent calls the tool by (06.101): those its pin links, else the names a source
/// looks for.
pub fn executables(spec: &Tool) -> Vec<String> {
    match spec.pin.as_ref().filter(|p| !p.linked.is_empty()) {
        Some(p) => p.linked.clone(),
        None => spec.programs.clone(),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// A selection of resolutions

/// The resolutions a report lists (a plan's rules' and formatters' tools, as `forge apply` and `forge status` show
/// them): the (tool, unit directory) pairs asked of the table, each with its one resolution (06.11).
#[derive(Debug, Clone)]
pub struct Resolutions<'t> {
    table: &'t ToolTable<'t>,
    listed: BTreeMap<(ToolId, String), Resolution>,
}

impl<'t> Resolutions<'t> {
    /// None asked yet of `table`.
    pub fn new(table: &'t ToolTable<'t>) -> Resolutions<'t> {
        Resolutions { table, listed: BTreeMap::new() }
    }

    /// `tool` in `unit`, resolved by the table and listed here.
    pub fn add(&mut self, unit: &dyn UnitView, tool: &ToolId) -> Resolution {
        let resolution = self.table.resolve(unit, tool);
        self.listed.insert((tool.clone(), unit.dir().to_owned()), resolution.clone());
        resolution
    }

    /// The resolution listed, if any.
    pub fn get(&self, tool: &ToolId, unit_dir: &str) -> Option<&Resolution> {
        self.listed.get(&(tool.clone(), unit_dir.to_owned()))
    }

    /// Every resolution listed, by (tool, unit directory).
    pub fn iter(&self) -> impl Iterator<Item = (&ToolId, &str, &Resolution)> {
        self.listed.iter().map(|((t, u), r)| (t, u.as_str(), r))
    }

    /// The note of the version problem of each resolved tool an active rule calls (06.42), for `forge apply` and
    /// `forge status`: `<tool> <version> is newer than the releases Forge's tool file was proven on …`.
    pub fn version_lines(&self) -> Vec<String> {
        let catalog = self.table.catalog();
        let mut out = Vec::new();
        for (_, _, r) in self.iter() {
            match r {
                Err(Unavailable::VersionUnreadable { tool, why }) => {
                    out.push(format!("{tool}: its version could not be read ({why})"))
                }
                Ok(t) => {
                    let Some(spec) = catalog.tool(&t.tool) else {
                        continue;
                    };
                    if let (Some(tested), Some(version)) = (spec.tested(), &t.version)
                        && (version.major(), version.minor()) > (tested.major(), tested.minor())
                    {
                        out.push(format!(
                            "{} {version} is newer than the releases Forge's tool file was proven on (up to {tested}): driven as {tested}",
                            t.tool
                        ));
                    }
                }
                Err(_) => {}
            }
        }
        out.sort();
        out.dedup();
        out
    }
}
