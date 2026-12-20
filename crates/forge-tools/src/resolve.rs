//! Resolution (06.11–06.32): which executable runs tool T in unit U, at which version, decided once per (tool,
//! unit) per run by [`ToolResolver`] and kept in a [`ToolTable`]. A resolution is a [`ResolvedTool`] with its
//! [`Provenance`], or a typed [`Unavailable`] reason rendered as a note in one place (06.29).

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use forge_core::fs::is_executable;
use forge_core::ids::{ReleaseVersion, ToolId};
use forge_core::output::{NextBy, Note, NoteKind};
use forge_core::platform::Platform;
use forge_core::version::Version;
use forge_core::world::home::Home;
use forge_packs::model::support::{SourceSpec, SubstituteWhen};
use serde::{Deserialize, Serialize};

use crate::provision::{InstallFailure, NetPolicy, Provision, ProvisionError, Provisioner, no_platform, platform_name};
use crate::runner::ToolRunner;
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

    /// The tool the note is about.
    pub fn tool(&self) -> Option<&ToolId> {
        match self {
            Unavailable::NotInstalled { .. } => None,
            Unavailable::NoTool { tool }
            | Unavailable::PinMissing { tool, .. }
            | Unavailable::VersionUnreadable { tool }
            | Unavailable::NotCovered { tool, .. }
            | Unavailable::NoPlatform { tool, .. }
            | Unavailable::InstallFailed { tool, .. } => Some(tool),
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

/// How long a version question may take.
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

/// The one place that answers "which executable, which version" (ARCHITECTURE invariant 2).
#[derive(Debug)]
pub struct ToolResolver<'w> {
    specs: &'w ToolSpecs,
    provisioner: Provisioner<'w>,
    runner: ToolRunner<'w>,
    versions: &'w VersionCache,
    platform: Option<Platform>,
    per_run: Mutex<BTreeMap<String, Option<Version>>>,
}

/// What a resolver is built from.
#[derive(Debug)]
pub struct ResolverParts<'w> {
    /// The tools.
    pub specs: &'w ToolSpecs,
    /// The pins, under the invocation's network policy.
    pub provisioner: Provisioner<'w>,
    /// The runner (with the search path).
    pub runner: ToolRunner<'w>,
    /// The cross-run version cache.
    pub versions: &'w VersionCache,
    /// This machine.
    pub platform: Option<Platform>,
}

impl<'w> ToolResolver<'w> {
    /// A resolver.
    pub fn new(parts: ResolverParts<'w>) -> ToolResolver<'w> {
        ToolResolver {
            specs: parts.specs,
            provisioner: parts.provisioner,
            runner: parts.runner,
            versions: parts.versions,
            platform: parts.platform,
            per_run: Mutex::new(BTreeMap::new()),
        }
    }

    /// The tools it knows.
    pub fn specs(&self) -> &'w ToolSpecs {
        self.specs
    }

    /// The runner.
    pub fn runner(&self) -> ToolRunner<'w> {
        self.runner
    }

    /// The cross-run cache of versions and other kept answers.
    pub fn versions(&self) -> &'w VersionCache {
        self.versions
    }

    /// The provisioner.
    pub fn provisioner(&self) -> &Provisioner<'w> {
        &self.provisioner
    }

    /// The network policy of this invocation.
    pub fn net(&self) -> NetPolicy {
        self.provisioner.net()
    }

    fn home(&self) -> &'w Home {
        self.provisioner.home()
    }

    /// Resolves `tool` in `unit`: substitutes first (06.26), then the tool's sources in order. Callers go through
    /// a [`ToolTable`], which asks this at most once per (tool, unit).
    pub fn resolve(&self, unit: &dyn UnitView, tool: &ToolId) -> Resolution {
        let Some(spec) = self.specs.get(tool) else {
            return Err(Unavailable::NoTool { tool: tool.clone() });
        };
        let mut fallback = None;
        for s in &spec.substitutes {
            match &s.when {
                SubstituteWhen::Holds(c) if unit.holds(c) => {
                    return self.resolve_one(unit, tool, &s.tool, false);
                }
                SubstituteWhen::Holds(_) => {}
                SubstituteWhen::Unavailable => {
                    fallback.get_or_insert(&s.tool);
                }
            }
        }
        match (self.resolve_one(unit, tool, tool, false), fallback) {
            (Err(why), Some(sub)) => self.resolve_one(unit, tool, sub, false).map_err(|_| why),
            (r, _) => r,
        }
    }

    /// `nested`: resolving a launcher's program (06.18), whose own launch is not resolved again.
    fn resolve_one(&self, unit: &dyn UnitView, requested: &ToolId, id: &ToolId, nested: bool) -> Resolution {
        let spec = self.specs.get(id).ok_or_else(|| Unavailable::NoTool { tool: id.clone() })?;
        let mut declared_missing = None;
        let mut found = self.search(unit, spec, nested, &mut declared_missing).found(&spec.label)?;
        let resolved = |found: Found, version: Option<Version>| {
            let mut notes = Vec::new();
            if let Some(missing) = &declared_missing
                && found.provenance != Provenance::Launcher
            {
                let v = version.as_ref().map(|v| format!(" {v}")).unwrap_or_default();
                notes.push(format!("{missing}; Forge's {id}{v} runs instead"));
            }
            let values = if nested { BTreeMap::new() } else { self.values(unit, spec, &mut notes) };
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
            && spec.sources.iter().any(|s| matches!(s, SourceSpec::Pinned))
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
        Self::names(spec).iter().find_map(|n| self.runner.search().find(n))
    }

    /// The launch words with their program at its resolved path when the program is a Forge tool (06.18): `None`
    /// when that tool resolves to nothing in the unit. Its pin serves when the tool's own sources find nothing, and is
    /// never exposed (06.102); a program that is no Forge tool stays a word looked up on the search path.
    fn launch_words(
        &self,
        unit: &dyn UnitView,
        spec: &Tool,
        mut argv: Vec<String>,
        nested: bool,
    ) -> Option<Vec<String>> {
        let Ok(program) = ToolId::parse(&argv[0]) else {
            return Some(argv);
        };
        let Some(launcher) = self.specs.get(&program).filter(|l| l.id != spec.id) else {
            return Some(argv);
        };
        if nested {
            return None;
        }
        let words = match self.resolve_one(unit, &program, &program, true) {
            Ok(t) => t.argv,
            Err(_) => {
                let pin = launcher.provision.as_ref()?;
                vec![self.pin_exe(pin)?.to_string_lossy().into_owned()]
            }
        };
        argv.splice(0..1, words);
        Some(argv)
    }

    /// `declared_missing`: set when a `declared: true` entry found nothing in a unit that declares the tool (06.20).
    fn search(&self, unit: &dyn UnitView, spec: &Tool, nested: bool, declared_missing: &mut Option<String>) -> Search {
        let mut looked = Vec::new();
        let mut pin_missing = None;
        for source in &spec.sources {
            let searched = match source {
                SourceSpec::Project { declared, runtime } => {
                    looked.push(Provenance::Repo);
                    let found = self.in_environment(unit, spec, runtime.as_deref(), nested);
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
                    names.iter().find_map(|n| self.runner.search().find(n)).map(|exe| {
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
    fn in_environment(&self, unit: &dyn UnitView, spec: &Tool, runtime: Option<&str>, nested: bool) -> Option<Found> {
        let names = Self::names(spec);
        for env in environments_of(unit, spec) {
            let installed = env.bin.as_ref().and_then(|d| names.iter().map(|n| d.join(n)).find(|p| is_executable(p)));
            let same_runtime = env.runtime.is_none() || runtime.is_none() || env.runtime.as_deref() == runtime;
            if let Some(launch) = env.launch.as_ref().filter(|_| same_runtime)
                && (installed.is_some() || (env.bin.is_none() && unit.declares(spec)))
            {
                let words = launch.iter().map(|w| forge_core::template::fill(w, &[("tool", &names[0])])).collect();
                if let Some(argv) = self.launch_words(unit, spec, words, nested) {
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
            Err(e) if self.net() == NetPolicy::Allowed => {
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
        let inv = self.runner.invocation(spec, &words).timeout(VERSION_TIMEOUT);
        let out = self.runner.run(&spec.id, &inv).ok()?;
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
        None => ToolResolver::names(spec),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The tool table

/// A process's resolutions, by (tool, unit directory): each made at most once (06.11). A value, resolved per
/// process and never stored.
#[derive(Debug, Clone, Default)]
pub struct ToolTable {
    entries: BTreeMap<(ToolId, String), Resolution>,
}

impl ToolTable {
    /// An empty table.
    pub fn new() -> ToolTable {
        ToolTable::default()
    }

    /// The resolution of `tool` in `unit`, resolving it the first time it is asked.
    pub fn resolve(&mut self, resolver: &ToolResolver<'_>, unit: &dyn UnitView, tool: &ToolId) -> &Resolution {
        self.entries.entry((tool.clone(), unit.dir().to_owned())).or_insert_with(|| resolver.resolve(unit, tool))
    }

    /// The resolution already made, if any.
    pub fn get(&self, tool: &ToolId, unit_dir: &str) -> Option<&Resolution> {
        self.entries.get(&(tool.clone(), unit_dir.to_owned()))
    }

    /// Every resolution, by (tool, unit directory).
    pub fn iter(&self) -> impl Iterator<Item = (&ToolId, &str, &Resolution)> {
        self.entries.iter().map(|((t, u), r)| (t, u.as_str(), r))
    }

    /// The note of the version problem of each resolved tool an active rule calls (06.42), for `forge apply` and
    /// `forge status`: `<tool> <version> is newer than the releases Forge's tool file was proven on …`.
    pub fn version_lines(&self, specs: &ToolSpecs) -> Vec<String> {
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
