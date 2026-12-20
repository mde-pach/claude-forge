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
use forge_core::version::Version;
use forge_core::world::home::{Home, RepoId};
use forge_core::world::http::Http;
use forge_core::world::proc::Proc;
use forge_packs::model::support::{SourceSpec, SubstituteWhen};
use forge_sdk::action::Downloads;
use serde::{Deserialize, Serialize};

use crate::provision::{
    InstallFailure, Provision, ProvisionError, ProvisionWorld, Provisioner, no_platform, platform_name,
};
use crate::runner::{SearchPath, ToolRunner};
use forge_packs::model::support::Tool;
use forge_packs::model::tool_version::{Uncovered, VersionFrom};

use crate::spec::ToolSpecs;
use crate::unit::{EnvironmentRecord, UnitView, environments_of};
use crate::versions::{Identity, VersionCache};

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
    /// Its version: read only for a tool Forge drives (a tool file with `versions`); one it only finds has none.
    pub version: Option<Version>,
    /// The config file its runs are given: the person's personal layer for the unit when one applies (06.45,
    /// 06.66), else Forge's layer where the project has no config for the tool (06.61).
    pub personal_layer: Option<PathBuf>,
    /// The directory of Forge's install of its pin, when the executable is there: where a `tool` launch candidate's
    /// `file` is (06.123).
    pub install: Option<PathBuf>,
    /// The values its templates may name (06.150): its unit's environment's (`environment.<value>`) and its
    /// provided ones (06.151), each a list of items.
    #[serde(default)]
    pub values: BTreeMap<String, Vec<String>>,
    /// What the resolution says beside it (06.20, 06.151), given with the rule that runs it.
    #[serde(default)]
    pub notes: Vec<String>,
}

/// Why a tool cannot run in a unit (spec 06 "Unavailable"); each reason gives exactly one note (06.29).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "reason")]
pub enum Unavailable {
    /// No pack defines the tool.
    NoTool {
        /// The id asked for.
        tool: ToolId,
    },
    /// No source yielded an executable.
    NotInstalled {
        /// The tool's label.
        label: String,
        /// The provenances looked in, in order.
        looked: Vec<Provenance>,
    },
    /// Forge's pin is not installed, and nothing on the search path is that version.
    PinMissing {
        /// The tool.
        tool: ToolId,
        /// The pin.
        pin: ReleaseVersion,
        /// A copy on the search path that reports another version.
        on_path: Option<(PathBuf, String)>,
    },
    /// The executable's version could not be read.
    VersionUnreadable {
        /// The tool.
        tool: ToolId,
    },
    /// No range covers the version, and the tool file says such a version is absent (06.28).
    NotCovered {
        /// The tool.
        tool: ToolId,
        /// The version found.
        version: Version,
        /// The oldest release covered.
        oldest: Option<Version>,
    },
    /// Forge pins no asset for this platform.
    NoPlatform {
        /// The tool.
        tool: ToolId,
        /// The pin.
        version: ReleaseVersion,
        /// The platform, as Forge names it.
        platform: String,
    },
    /// Installing the pin failed (or failed before and is not retried here).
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
            Unavailable::NotCovered { tool, version, oldest } => Some(uncovered(tool, version, oldest.as_ref())),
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

    fn from_provision(pin: &Provision, e: &ProvisionError, platform: Option<Platform>) -> Unavailable {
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

/// What a version no range covers leaves (06.36, 06.42): `no Forge tool file covers <tool> <version>`, then
/// ` (Forge drives <tool> <oldest> and later)` when the tool file covers some release.
fn uncovered(tool: &ToolId, version: &Version, oldest: Option<&Version>) -> String {
    match oldest {
        Some(o) => format!("no Forge tool file covers {tool} {version} (Forge drives {tool} {o} and later)"),
        None => format!("no Forge tool file covers {tool} {version}"),
    }
}

impl fmt::Display for Unavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unavailable::NoTool { tool } => write!(f, "Forge has no tool {tool}"),
            Unavailable::NotInstalled { label, looked } => {
                let looked: Vec<String> = looked.iter().map(ToString::to_string).collect();
                write!(f, "skipped: {label} is not installed (looked in {})", looked.join(", "))
            }
            Unavailable::PinMissing { tool, pin, on_path } => {
                write!(f, "skipped: Forge's {tool} {pin} is not installed")?;
                if let Some((path, v)) = on_path {
                    write!(f, "; the {tool} on PATH ({}) is {v}", path.display())?;
                }
                Ok(())
            }
            Unavailable::VersionUnreadable { tool } => {
                write!(f, "skipped: the version of {tool} could not be read")
            }
            Unavailable::NotCovered { tool, version, oldest } => {
                write!(f, "not enforced: {}", uncovered(tool, version, oldest.as_ref()))
            }
            Unavailable::NoPlatform { tool, version, platform } => f.write_str(&no_platform(tool, version, platform)),
            Unavailable::InstallFailed { failure, .. } => f.write_str(&failure.text),
        }
    }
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

/// The tool table of a Project (06.11): the tool specs, the search path, the version cache, provisioning under the
/// invocation's downloads (06.96) and the resolution of each (tool, unit), made at most once while the process runs.
/// The one place that answers "which executable, which version" (ARCHITECTURE invariant 2), built by forge-project
/// alone (invariant 9) and handed to every user of a tool: a run, apply's analysis and setups, audits, servers, the
/// hook, pack code.
pub struct ToolTable<'w> {
    specs: ToolSpecs,
    provisioner: Provisioner<'w>,
    proc: &'w Proc,
    /// The `PATH` Forge read at startup, without Forge's launcher directories (06.23, 06.102).
    inherited: Vec<PathBuf>,
    /// Forge's path directories, then `inherited`: made when first asked.
    search: OnceLock<SearchPath>,
    servers: Option<Box<dyn Servers>>,
    versions: VersionCache,
    /// The level's base: where unit directories are.
    root: PathBuf,
    platform: Option<Platform>,
    per_run: Mutex<BTreeMap<String, Option<Version>>>,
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
    /// The catalog's tools.
    pub specs: ToolSpecs,
    /// The level's base (the repository root, Claude Code's directory at user level) and its state id; `None`
    /// outside a repository (no failure memory, 06.94; no running servers).
    pub base: Option<(PathBuf, RepoId)>,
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
        let inherited = parts.path.into_iter().filter(|d| !d.starts_with(&launchers)).collect();
        let (root, repo) = parts.base.map_or((PathBuf::new(), None), |(root, id)| (root, Some(id)));
        let provisioner = Provisioner::new(ProvisionWorld {
            home: parts.home,
            repo,
            http: parts.http,
            proc: parts.proc,
            specs: parts.specs.clone(),
            platform: Platform::current(),
            downloads: parts.downloads,
        });
        ToolTable {
            specs: parts.specs,
            provisioner,
            proc: parts.proc,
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

    /// The tools it knows.
    pub fn specs(&self) -> &ToolSpecs {
        &self.specs
    }

    /// The search path (06.23): Forge's path directories of its pinned tools, then the inherited `PATH`.
    fn search_path(&self) -> &SearchPath {
        self.search.get_or_init(|| {
            let exposed = self.provisioner.path_dirs(self.specs.iter().map(|s| &s.id));
            SearchPath::new(exposed, self.inherited.clone())
        })
    }

    /// The repository's running servers (the served port, 06.155): what a run's code questions ask (04.27).
    pub fn servers(&self) -> Option<&dyn Servers> {
        self.servers.as_deref()
    }

    /// The runner every tool process goes through (06.43), asking the running servers first (06.155).
    pub fn runner(&self) -> ToolRunner<'_> {
        ToolRunner::new(self.proc, self.search_path(), self.servers.as_deref())
    }

    /// The cross-run cache of versions and other kept answers.
    pub fn versions(&self) -> &VersionCache {
        &self.versions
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

    /// The resolution of `tool` in the unit at `unit_dir`, when one was made (its memo, never a resolution of its
    /// own).
    fn made(&self, tool: &ToolId, unit_dir: &str) -> Option<Resolution> {
        let all = self.resolutions.lock().unwrap_or_else(PoisonError::into_inner);
        all.get(&(tool.clone(), unit_dir.to_owned()))?.get().cloned()
    }

    /// Whether `tool` is configured for the unit at `unit_dir` (06.20, 06.56, 04.47): the one answer, the plan's, the
    /// run's and the hook cache's check of a plan's answers (09.20). A tool Forge does not know counts as configured,
    /// so the plan places it and the run reports it.
    pub fn configured(&self, tool: &ToolId, unit_dir: &str) -> bool {
        self.specs.get(tool).is_none_or(|s| crate::config::configured(s, &self.root, unit_dir))
    }

    /// Whether the project itself configures `tool` for the unit at `unit_dir` (05.68): Forge's own layer aside.
    pub fn project_configures(&self, tool: &ToolId, unit_dir: &str) -> bool {
        self.specs.get(tool).is_some_and(|s| crate::config::project_configures(s, &self.root, unit_dir))
    }

    /// Resolves `tool` in `unit`: substitutes first (06.26), then the tool's sources in order. Asked by
    /// [`ToolTable::resolve`] at most once per (tool, unit).
    fn resolve_now(&self, unit: &dyn UnitView, tool: &ToolId) -> Resolution {
        let Some(spec) = self.specs.get(tool) else {
            return Err(Unavailable::NoTool { tool: tool.clone() });
        };
        let mut fallback = None;
        for s in &spec.substitutes {
            match &s.when {
                SubstituteWhen::Holds(c) if unit.holds(c) => {
                    return self.resolve_one(unit, tool, &s.tool);
                }
                SubstituteWhen::Holds(_) => {}
                SubstituteWhen::Unavailable => {
                    fallback.get_or_insert(&s.tool);
                }
            }
        }
        match (self.resolve_one(unit, tool, tool), fallback) {
            (Err(why), Some(sub)) => self.resolve_one(unit, tool, sub).map_err(|_| why),
            (r, _) => r,
        }
    }

    fn resolve_one(&self, unit: &dyn UnitView, requested: &ToolId, id: &ToolId) -> Resolution {
        let spec = self.specs.get(id).ok_or_else(|| Unavailable::NoTool { tool: id.clone() })?;
        let mut declared_missing = None;
        let mut found = self.search(unit, spec, &mut declared_missing).found(&spec.label)?;
        let resolved = |found: Found, version: Option<Version>| {
            let mut notes = Vec::new();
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
                install: self.install_of(spec, &found.exe),
                values,
                notes,
            }
        };
        // A tool Forge does not drive is found and reported, never asked its version (06 "Tool"): it has the
        // version its pin gives, or none.
        if !spec.is_driven() {
            let version = found.version.clone();
            return Ok(resolved(found, version));
        }
        let mut version = match found.version.clone() {
            Some(v) => v,
            None => self
                .version_of(unit, spec, &found)
                .ok_or_else(|| Unavailable::VersionUnreadable { tool: id.clone() })?,
        };
        // A copy found before the pin whose version no range covers gives way to the pin, when the tool has one.
        if spec.span(&version).is_none()
            && found.provenance != Provenance::Pin
            && spec.is_pinned()
            && let Some(pin) = spec.provision.as_ref()
            && let Some(exe) = self.pin_exe(pin)
        {
            found = Self::pinned(pin, exe, Provenance::Pin);
            version = pin.version.version().clone();
        }
        if spec.span(&version).is_none() && spec.version.uncovered == Uncovered::Absent {
            return Err(Unavailable::NotCovered { tool: id.clone(), version, oldest: spec.oldest().cloned() });
        }
        Ok(resolved(found, Some(version)))
    }

    /// The pin's executable: installed, else installed now when the network is allowed (06.24).
    fn pin_exe(&self, pin: &Provision) -> Option<PathBuf> {
        self.provisioner.ensure(pin).ok()
    }

    /// The directory of Forge's install of the tool's pin that holds `exe` (its links followed), if one does.
    fn install_of(&self, spec: &Tool, exe: &Path) -> Option<PathBuf> {
        let pin = spec.provision.as_ref()?;
        let real = fs::canonicalize(exe).unwrap_or_else(|_| exe.to_path_buf());
        self.home()
            .tool_cache_layers()
            .into_iter()
            .map(|l| l.tool_dir(&pin.tool, &pin.version))
            .map(|d| fs::canonicalize(&d).unwrap_or(d))
            .find(|d| real.starts_with(d))
    }

    /// The executable names a source looks for: the `path` entry's names, else the tool id.
    pub(crate) fn names(spec: &Tool) -> Vec<String> {
        spec.sources
            .iter()
            .find_map(|s| match s {
                SourceSpec::Path { names } => Some(names.clone()),
                _ => None,
            })
            .unwrap_or_else(|| vec![spec.id.to_string()])
    }

    fn on_path(&self, spec: &Tool) -> Option<PathBuf> {
        Self::names(spec).iter().find_map(|n| self.search_path().find(n))
    }

    /// The launch words with their program at its resolved path when the program is a Forge tool (06.18): that
    /// tool's one resolution in the unit (06.11), else its pin when its own sources do not name it (a pinned source
    /// already tried it), else `None`; a launcher leading back to the tool is refused at load (06.18). Its pin is
    /// never exposed (06.102); a program that is no Forge tool stays a word looked up on the search path.
    fn launch_words(&self, unit: &dyn UnitView, spec: &Tool, mut argv: Vec<String>) -> Option<Vec<String>> {
        let Ok(program) = ToolId::parse(&argv[0]) else {
            return Some(argv);
        };
        let Some(launcher) = self.specs.get(&program).filter(|l| l.id != spec.id) else {
            return Some(argv);
        };
        let words = match self.resolve(unit, &program) {
            Ok(t) => t.argv,
            Err(_) if !launcher.is_pinned() => {
                vec![self.pin_exe(launcher.provision.as_ref()?)?.to_string_lossy().into_owned()]
            }
            Err(_) => return None,
        };
        argv.splice(0..1, words);
        Some(argv)
    }

    /// `declared_missing`: set when a `declared: true` entry found nothing in a unit that declares the tool (06.20).
    fn search(&self, unit: &dyn UnitView, spec: &Tool, declared_missing: &mut Option<String>) -> Search {
        let mut looked = Vec::new();
        let mut pin_missing = None;
        for source in &spec.sources {
            let searched = match source {
                SourceSpec::Project { declared, runtime } => {
                    looked.push(Provenance::Repo);
                    let found = self.in_environment(unit, spec, runtime.as_deref());
                    if found.is_none() && *declared && unit.declares(spec) {
                        *declared_missing = Some(Self::declared_missing(unit, spec));
                    }
                    found.map(Search::Found)
                }
                SourceSpec::Pinned => {
                    looked.push(Provenance::Pin);
                    spec.provision.as_ref().and_then(|pin| self.pin_search(spec, pin, &mut pin_missing))
                }
                SourceSpec::Path { names } => {
                    looked.push(Provenance::Machine);
                    names.iter().find_map(|n| self.search_path().find(n)).map(|exe| {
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

    /// The tool in the unit's environment (06.17), or run by its `launch` (06.18).
    fn in_environment(&self, unit: &dyn UnitView, spec: &Tool, runtime: Option<&str>) -> Option<Found> {
        let names = Self::names(spec);
        for env in environments_of(unit, spec) {
            let installed = env.bin.as_ref().and_then(|d| names.iter().map(|n| d.join(n)).find(|p| is_executable(p)));
            let same_runtime = env.runtime.is_none() || runtime.is_none() || env.runtime.as_deref() == runtime;
            if let Some(launch) = env.launch.as_ref().filter(|_| same_runtime)
                && (installed.is_some() || (env.bin.is_none() && unit.declares(spec)))
            {
                let words = launch.iter().map(|w| forge_core::template::fill(w, &[("tool", &names[0])])).collect();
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

    /// The values the tool's templates may name in the unit (06.150): its environment's, then its provided ones.
    fn values(&self, unit: &dyn UnitView, spec: &Tool, notes: &mut Vec<String>) -> BTreeMap<String, Vec<String>> {
        let env: Option<&EnvironmentRecord> = environments_of(unit, spec).into_iter().next();
        let mut values: BTreeMap<String, Vec<String>> =
            env.iter().flat_map(|e| &e.values).map(|(k, v)| (format!("environment.{k}"), v.clone())).collect();
        for (name, provided) in &spec.provided {
            let items = crate::provided::items(self, unit, (spec, provided), &values, notes);
            values.insert(name.clone(), items);
        }
        values
    }

    /// The tool's pin: installed (installed now when the network is allowed); offline, a copy on the search path
    /// that reports exactly the pin (06.24, 06.25). `None` when there is neither, why kept in `pin_missing`.
    fn pin_search(&self, spec: &Tool, pin: &Provision, pin_missing: &mut Option<Unavailable>) -> Option<Search> {
        let failed = match self.provisioner.ensure(pin) {
            Ok(exe) => return Some(Search::Found(Self::pinned(pin, exe, Provenance::Pin))),
            Err(e) if self.downloads() == Downloads::Allowed => {
                return Some(Search::Failed(Unavailable::from_provision(pin, &e, self.platform)));
            }
            Err(ProvisionError::Remembered(f)) => Some(f),
            Err(_) => None,
        };
        let on_path = self.on_path(spec).map(|exe| {
            let v = self.ask_cached(spec, &exe, &[exe.to_string_lossy().into_owned()]);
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

    fn pinned(pin: &Provision, exe: PathBuf, provenance: Provenance) -> Found {
        Found::at(exe, provenance, Some(pin.version.version().clone()))
    }

    fn version_of(&self, unit: &dyn UnitView, spec: &Tool, found: &Found) -> Option<Version> {
        let read = &spec.version;
        if read.from == VersionFrom::Manifest {
            let real = fs::canonicalize(&found.exe).unwrap_or_else(|_| found.exe.clone());
            return unit.manifest_version(spec, &real);
        }
        // A launcher's or a per-run version is asked once per run and never kept (06.13, 06.14).
        if found.provenance == Provenance::Launcher || !read.cached {
            let key = format!("{}|{}", found.argv.join(" "), read.args.join(" "));
            if let Ok(mut m) = self.per_run.lock() {
                return m.entry(key).or_insert_with(|| self.ask(spec, &found.argv, &read.args)).clone();
            }
            return self.ask(spec, &found.argv, &read.args);
        }
        self.ask_cached(spec, &found.exe, &found.argv)
    }

    fn ask_cached(&self, spec: &Tool, exe: &Path, argv: &[String]) -> Option<Version> {
        let args = spec.version.args.clone();
        let identity = Identity::of(exe);
        if let Some(id) = &identity
            && let Some(v) = self.versions.get(id, &args)
        {
            return Some(v);
        }
        let v = self.ask(spec, argv, &args)?;
        if let Some(id) = &identity {
            self.versions.put(id, &args, &v);
        }
        Some(v)
    }

    /// Runs the executable with the version words, through the runner (06.43).
    fn ask(&self, spec: &Tool, argv: &[String], args: &[String]) -> Option<Version> {
        let words: Vec<String> = argv.iter().chain(args).cloned().collect();
        let runner = self.runner();
        let inv = runner.invocation(spec, &words).timeout(VERSION_TIMEOUT);
        let out = runner.run(&spec.id, &inv).ok()?;
        Version::first_in(&out.stdout).or_else(|| Version::first_in(&out.stderr))
    }

    /// Writes back the cross-run version cache.
    pub fn finish(&self) {
        self.versions.save();
    }
}

/// The names the agent calls the tool by (06.101): its pin's `provision.path` executables, else the names a source
/// looks for.
pub fn executables(spec: &Tool) -> Vec<String> {
    match spec.provision.as_ref().filter(|p| !p.path.is_empty()) {
        Some(p) => p.path.clone(),
        None => ToolTable::names(spec),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// A selection of resolutions

/// The resolutions a report lists (a plan's rules' and formatters' tools, as `forge apply` and `forge status` show
/// them): the (tool, unit directory) pairs asked of the table, each read from its one resolution (06.11).
#[derive(Debug, Clone)]
pub struct Resolutions<'t> {
    table: &'t ToolTable<'t>,
    asked: std::collections::BTreeSet<(ToolId, String)>,
}

impl<'t> Resolutions<'t> {
    /// None asked yet of `table`.
    pub fn new(table: &'t ToolTable<'t>) -> Resolutions<'t> {
        Resolutions { table, asked: std::collections::BTreeSet::new() }
    }

    /// `tool` in `unit`, resolved by the table and listed here.
    pub fn add(&mut self, unit: &dyn UnitView, tool: &ToolId) -> Resolution {
        self.asked.insert((tool.clone(), unit.dir().to_owned()));
        self.table.resolve(unit, tool)
    }

    /// The resolution listed, if any.
    pub fn get(&self, tool: &ToolId, unit_dir: &str) -> Option<Resolution> {
        if !self.asked.contains(&(tool.clone(), unit_dir.to_owned())) {
            return None;
        }
        self.table.made(tool, unit_dir)
    }

    /// Every resolution listed, by (tool, unit directory).
    pub fn iter(&self) -> impl Iterator<Item = (&ToolId, &str, Resolution)> {
        self.asked.iter().filter_map(|(t, u)| Some((t, u.as_str(), self.table.made(t, u)?)))
    }

    /// The note of the version problem of each resolved tool an active rule calls (06.42), for `forge apply` and
    /// `forge status`: `<tool> <version> is newer than the releases Forge's tool file was proven on …`.
    pub fn version_lines(&self) -> Vec<String> {
        let specs = self.table.specs();
        let mut out = Vec::new();
        for (_, _, r) in self.iter() {
            match r {
                Err(Unavailable::VersionUnreadable { tool }) => {
                    out.push(format!("{tool}: its version could not be read"))
                }
                Ok(t) => {
                    let Some(spec) = specs.get(&t.tool) else {
                        continue;
                    };
                    if let (Some(verified), Some(version)) = (spec.verified(), &t.version)
                        && (version.major(), version.minor()) > (verified.major(), verified.minor())
                    {
                        out.push(format!(
                            "{} {version} is newer than the releases Forge's tool file was proven on (up to {verified}): driven as {verified}",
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
