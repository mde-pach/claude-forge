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
use forge_core::output::{Note, NoteKind, NoteSubject};
use forge_core::platform::Platform;
use forge_core::version::Version;
use forge_core::world::home::Home;
use forge_packs::model::support::{Configured, SourceSpec, SubstituteWhen};
use serde::{Deserialize, Serialize};

use crate::provision::{InstallFailure, InstallState, NetPolicy, Pin, ProvisionError, Provisioner};
use crate::runner::ToolRunner;
use crate::spec::{Caching, ToolSpec, ToolSpecs, Uncovered, VersionQuery};
use crate::unit::UnitView;
use crate::versions::{Identity, VersionCache, version_in};

/// Where a resolved executable came from; recorded with it, never worked out again from its path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Provenance {
    /// Inside the repository, in an ecosystem environment of the unit or a unit above it.
    Repo,
    /// The project's declared package, run through the unit's package manager.
    Launcher,
    /// Outside the repository, on the search path.
    Machine,
    /// Forge's installed pin.
    Pin,
    /// A copy on the search path that reports exactly the pinned version.
    PinOnPath,
}

impl Provenance {
    /// The name as notes write it.
    pub fn as_str(self) -> &'static str {
        match self {
            Provenance::Repo => "repo",
            Provenance::Launcher => "launcher",
            Provenance::Machine => "machine",
            Provenance::Pin => "pin",
            Provenance::PinOnPath => "pin-on-path",
        }
    }
}

impl fmt::Display for Provenance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

mod version_text {
    use forge_core::version::Version;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(v: &Version, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(v)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Version, D::Error> {
        let s = String::deserialize(d)?;
        Version::parse(&s).map_err(serde::de::Error::custom)
    }
}

mod opt_version_text {
    use forge_core::version::Version;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(v: &Option<Version>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(v) => s.collect_str(v),
            None => s.serialize_none(),
        }
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> Result<Option<Version>, D::Error> {
        Option::<String>::deserialize(d)?
            .map(|s| Version::parse(&s).map_err(serde::de::Error::custom))
            .transpose()
    }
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
    /// Its version.
    #[serde(with = "version_text")]
    pub version: Version,
    /// The person's personal layer for the unit, when one applies (06.45, 06.66).
    pub personal_layer: Option<PathBuf>,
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
        #[serde(with = "version_text")]
        version: Version,
        /// The oldest release covered.
        #[serde(with = "opt_version_text")]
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
            Unavailable::InstallFailed { failure, .. } => failure.note_kind(),
        }
    }

    /// Its one note (06.29). The caller attaches it to the rule that needs the tool (06.30).
    pub fn note(&self) -> Note {
        Note::new(self.note_kind(), self.to_string())
    }

    fn from_provision(pin: &Pin, e: &ProvisionError, platform: Option<Platform>) -> Unavailable {
        match e {
            ProvisionError::NoPlatform { .. } => Unavailable::NoPlatform {
                tool: pin.tool.clone(),
                version: pin.release.clone(),
                platform: platform.map_or_else(|| "this platform".to_owned(), |p| p.to_string()),
            },
            other => Unavailable::InstallFailed {
                tool: pin.tool.clone(),
                failure: InstallFailure {
                    kind: other.note_kind().as_str().to_owned(),
                    text: other.to_string(),
                },
            },
        }
    }
}

impl fmt::Display for Unavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unavailable::NoTool { tool } => write!(f, "Forge has no tool {tool}"),
            Unavailable::NotInstalled { label, looked } => {
                let looked: Vec<&str> = looked.iter().map(|p| p.as_str()).collect();
                write!(
                    f,
                    "skipped: {label} is not installed (looked in {})",
                    looked.join(", ")
                )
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
            Unavailable::NotCovered {
                tool,
                version,
                oldest,
            } => {
                write!(
                    f,
                    "not enforced: no Forge tool file covers {tool} {version}"
                )?;
                if let Some(o) = oldest {
                    write!(f, " (Forge drives {tool} {o} and later)")?;
                }
                Ok(())
            }
            Unavailable::NoPlatform {
                tool,
                version,
                platform,
            } => write!(
                f,
                "Forge has no pinned {tool} {version} for {platform}; the checks that use it are skipped"
            ),
            Unavailable::InstallFailed { failure, .. } => f.write_str(&failure.text),
        }
    }
}

/// The answer for one (tool, unit).
pub type Resolution = Result<ResolvedTool, Unavailable>;

/// The numbers of resolution (PLAN §6 rule 13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvePolicy {
    /// How long a version question may take.
    pub version_timeout: Duration,
}

impl Default for ResolvePolicy {
    fn default() -> Self {
        ResolvePolicy {
            version_timeout: Duration::from_secs(30),
        }
    }
}

/// An executable a source yielded, before its version is known.
struct Found {
    argv: Vec<String>,
    exe: PathBuf,
    provenance: Provenance,
    /// The version, when the source already knows it (a pin, a pin on the path).
    version: Option<Version>,
}

/// What the sources gave.
enum Search {
    Found(Found),
    Missing {
        looked: Vec<Provenance>,
        pin_missing: Option<Unavailable>,
    },
    Failed(Unavailable),
}

/// The one place that answers "which executable, which version" (ARCHITECTURE invariant 2).
#[derive(Debug)]
pub struct ToolResolver<'w> {
    specs: &'w ToolSpecs,
    provisioner: Provisioner<'w>,
    runner: ToolRunner<'w>,
    versions: &'w VersionCache,
    policy: ResolvePolicy,
    platform: Option<Platform>,
    per_run: Mutex<BTreeMap<String, Option<Version>>>,
}

/// What a resolver is built from.
#[derive(Debug, Clone, Copy)]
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
    pub fn new(parts: ResolverParts<'w>, policy: ResolvePolicy) -> ToolResolver<'w> {
        ToolResolver {
            specs: parts.specs,
            provisioner: parts.provisioner,
            runner: parts.runner,
            versions: parts.versions,
            policy,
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
        for s in &spec.tool.substitutes {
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
    fn resolve_one(
        &self,
        unit: &dyn UnitView,
        requested: &ToolId,
        id: &ToolId,
        nested: bool,
    ) -> Resolution {
        let Some(spec) = self.specs.get(id) else {
            return Err(Unavailable::NoTool { tool: id.clone() });
        };
        let mut found = match self.search(unit, spec, nested) {
            Search::Found(f) => f,
            Search::Failed(u) => return Err(u),
            Search::Missing {
                pin_missing: Some(u),
                ..
            } => return Err(u),
            Search::Missing {
                looked,
                pin_missing: None,
            } => {
                return Err(Unavailable::NotInstalled {
                    label: spec.tool.label.clone(),
                    looked,
                });
            }
        };
        let mut version = match found.version.clone() {
            Some(v) => v,
            None => self
                .version_of(unit, spec, &found)
                .ok_or_else(|| Unavailable::VersionUnreadable { tool: id.clone() })?,
        };
        // R204: a copy found before the pin whose version no range covers gives way to the pin, when the tool has one.
        if spec.is_driven()
            && spec.span(&version).is_none()
            && found.provenance != Provenance::Pin
            && spec
                .tool
                .sources
                .iter()
                .any(|s| matches!(s, SourceSpec::Pinned))
            && let Some(pin) = spec.pin.as_ref()
        {
            let exe = match self.provisioner.state(pin) {
                InstallState::Installed { exe, .. } => Some(exe),
                _ if self.net() == NetPolicy::Allowed => self.provisioner.ensure(pin).ok(),
                _ => None,
            };
            if let Some(exe) = exe {
                found = Self::pinned(pin, exe, Provenance::Pin);
                version = pin.version.clone();
            }
        }
        if spec.is_driven()
            && spec.span(&version).is_none()
            && spec.version.uncovered == Uncovered::Absent
        {
            return Err(Unavailable::NotCovered {
                tool: id.clone(),
                version,
                oldest: spec.oldest().cloned(),
            });
        }
        Ok(ResolvedTool {
            requested: requested.clone(),
            tool: id.clone(),
            argv: found.argv,
            provenance: found.provenance,
            version,
            personal_layer: crate::config::personal_layer(spec, unit.root(), unit.dir()),
        })
    }

    /// The executable names a source looks for: the `path` entry's names, else the tool id.
    fn names(spec: &ToolSpec) -> Vec<String> {
        spec.tool
            .sources
            .iter()
            .find_map(|s| match s {
                SourceSpec::Path { names } => Some(names.clone()),
                _ => None,
            })
            .unwrap_or_else(|| vec![spec.id().to_string()])
    }

    fn on_path(&self, spec: &ToolSpec) -> Option<PathBuf> {
        Self::names(spec)
            .iter()
            .find_map(|n| self.runner.search().find(n))
    }

    /// The launch words with their program at its resolved path when the program is a Forge tool (06.18): `None`
    /// when that tool resolves to nothing in the unit. Its pin serves when the tool's own sources find nothing, and is
    /// never exposed (06.102); a program that is no Forge tool stays a word looked up on the search path.
    fn launch_words(
        &self,
        unit: &dyn UnitView,
        spec: &ToolSpec,
        mut argv: Vec<String>,
        nested: bool,
    ) -> Option<Vec<String>> {
        let Ok(program) = ToolId::parse(&argv[0]) else {
            return Some(argv);
        };
        let Some(launcher) = self.specs.get(&program).filter(|l| l.id() != spec.id()) else {
            return Some(argv);
        };
        if nested {
            return None;
        }
        let words = match self.resolve_one(unit, &program, &program, true) {
            Ok(t) => t.argv,
            Err(_) => {
                let pin = launcher.pin.as_ref()?;
                let exe = match self.provisioner.state(pin) {
                    InstallState::Installed { exe, .. } => exe,
                    _ if self.net() == NetPolicy::Allowed => self.provisioner.ensure(pin).ok()?,
                    _ => return None,
                };
                vec![exe.to_string_lossy().into_owned()]
            }
        };
        argv.splice(0..1, words);
        Some(argv)
    }

    fn search(&self, unit: &dyn UnitView, spec: &ToolSpec, nested: bool) -> Search {
        let mut looked = Vec::new();
        let mut pin_missing = None;
        let names = Self::names(spec);
        for source in &spec.tool.sources {
            match source {
                SourceSpec::Project {
                    configured,
                    runtime,
                } => {
                    looked.push(Provenance::Repo);
                    if *configured == Configured::Required
                        && !crate::config::configured(spec, unit.root(), unit.dir())
                    {
                        continue;
                    }
                    let root = unit.root();
                    let in_repo = unit
                        .environment_bins()
                        .into_iter()
                        .filter(|d| d.starts_with(root))
                        .find_map(|d| names.iter().map(|n| d.join(n)).find(|p| is_executable(p)));
                    if let Some(exe) = in_repo {
                        return Search::Found(Found {
                            argv: vec![exe.to_string_lossy().into_owned()],
                            exe,
                            provenance: Provenance::Repo,
                            version: None,
                        });
                    }
                    looked.push(Provenance::Launcher);
                    if let Some(argv) = unit
                        .launch(spec, runtime.as_deref())
                        .filter(|w| !w.is_empty())
                        .and_then(|w| self.launch_words(unit, spec, w, nested))
                    {
                        let exe = PathBuf::from(&argv[0]);
                        return Search::Found(Found {
                            argv,
                            exe,
                            provenance: Provenance::Launcher,
                            version: None,
                        });
                    }
                }
                SourceSpec::Pinned => {
                    looked.push(Provenance::Pin);
                    let Some(pin) = spec.pin.as_ref() else {
                        continue;
                    };
                    let state = self.provisioner.state(pin);
                    if let InstallState::Installed { exe, .. } = &state {
                        return Search::Found(Self::pinned(pin, exe.clone(), Provenance::Pin));
                    }
                    if self.net() == NetPolicy::Allowed {
                        match self.provisioner.ensure(pin) {
                            Ok(exe) => {
                                return Search::Found(Self::pinned(pin, exe, Provenance::Pin));
                            }
                            Err(e) => {
                                return Search::Failed(Unavailable::from_provision(
                                    pin,
                                    &e,
                                    self.platform,
                                ));
                            }
                        }
                    }
                    // cache-only: a copy on the search path that reports exactly the pin (06.24, 06.25)
                    if let Some(exe) = self.on_path(spec) {
                        let v = self.ask_cached(spec, &exe, &[exe.to_string_lossy().into_owned()]);
                        match v {
                            Some(v) if v == pin.version => {
                                return Search::Found(Found {
                                    argv: vec![exe.to_string_lossy().into_owned()],
                                    exe,
                                    provenance: Provenance::PinOnPath,
                                    version: Some(v),
                                });
                            }
                            other => {
                                pin_missing.get_or_insert(Unavailable::PinMissing {
                                    tool: pin.tool.clone(),
                                    pin: pin.release.clone(),
                                    on_path: other.map(|v| (exe, v.to_string())),
                                });
                            }
                        }
                    }
                    if let InstallState::Failed(f) = state {
                        return Search::Failed(Unavailable::InstallFailed {
                            tool: pin.tool.clone(),
                            failure: f,
                        });
                    }
                    pin_missing.get_or_insert(Unavailable::PinMissing {
                        tool: pin.tool.clone(),
                        pin: pin.release.clone(),
                        on_path: None,
                    });
                }
                SourceSpec::Path { names } => {
                    looked.push(Provenance::Machine);
                    if let Some(exe) = names.iter().find_map(|n| self.runner.search().find(n)) {
                        let provenance = if exe.starts_with(self.home().path_root()) {
                            Provenance::Pin
                        } else {
                            Provenance::Machine
                        };
                        return Search::Found(Found {
                            argv: vec![exe.to_string_lossy().into_owned()],
                            exe,
                            provenance,
                            version: None,
                        });
                    }
                }
            }
        }
        looked.dedup();
        Search::Missing {
            looked,
            pin_missing,
        }
    }

    fn pinned(pin: &Pin, exe: PathBuf, provenance: Provenance) -> Found {
        Found {
            argv: vec![exe.to_string_lossy().into_owned()],
            exe,
            provenance,
            version: Some(pin.version.clone()),
        }
    }

    fn version_of(&self, unit: &dyn UnitView, spec: &ToolSpec, found: &Found) -> Option<Version> {
        match &spec.version.query {
            VersionQuery::Manifest => {
                let real = fs::canonicalize(&found.exe).unwrap_or_else(|_| found.exe.clone());
                unit.manifest_version(spec, &real)
            }
            VersionQuery::Output { args, caching } => {
                // A launcher's or a per-run version is asked once per run and never kept (06.13, 06.14).
                if found.provenance == Provenance::Launcher || *caching == Caching::PerRun {
                    let key = format!("{}|{}", found.argv.join(" "), args.join(" "));
                    if let Ok(mut m) = self.per_run.lock() {
                        return m
                            .entry(key)
                            .or_insert_with(|| self.ask(spec, &found.argv, args))
                            .clone();
                    }
                    return self.ask(spec, &found.argv, args);
                }
                self.ask_cached(spec, &found.exe, &found.argv)
            }
        }
    }

    fn ask_cached(&self, spec: &ToolSpec, exe: &Path, argv: &[String]) -> Option<Version> {
        let args = match &spec.version.query {
            VersionQuery::Output { args, .. } => args.clone(),
            VersionQuery::Manifest => vec!["--version".to_owned()],
        };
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
    fn ask(&self, spec: &ToolSpec, argv: &[String], args: &[String]) -> Option<Version> {
        let words: Vec<String> = argv.iter().chain(args).cloned().collect();
        let inv = self
            .runner
            .invocation(spec, &words)
            .timeout(self.policy.version_timeout);
        let out = self.runner.run(spec.id(), &inv).ok()?;
        version_in(&out.stdout).or_else(|| version_in(&out.stderr))
    }

    /// Writes back the cross-run version cache.
    pub fn finish(&self) {
        self.versions.save();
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
    pub fn resolve(
        &mut self,
        resolver: &ToolResolver<'_>,
        unit: &dyn UnitView,
        tool: &ToolId,
    ) -> &Resolution {
        self.entries
            .entry((tool.clone(), unit.dir().to_owned()))
            .or_insert_with(|| resolver.resolve(unit, tool))
    }

    /// The resolution already made, if any.
    pub fn get(&self, tool: &ToolId, unit_dir: &str) -> Option<&Resolution> {
        self.entries.get(&(tool.clone(), unit_dir.to_owned()))
    }

    /// Every resolution, by (tool, unit directory).
    pub fn iter(&self) -> impl Iterator<Item = (&ToolId, &str, &Resolution)> {
        self.entries.iter().map(|((t, u), r)| (t, u.as_str(), r))
    }

    /// Whether `tool` runs in the unit (once resolved).
    pub fn is_present(&self, tool: &ToolId, unit_dir: &str) -> bool {
        self.get(tool, unit_dir).is_some_and(Result::is_ok)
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
                    if let Some(verified) = spec.verified()
                        && (t.version.major(), minor(&t.version))
                            > (verified.major(), minor(verified))
                    {
                        out.push(format!(
                            "{} {} is newer than the releases Forge's tool file was proven on (up to {verified}): driven as {verified}",
                            t.tool, t.version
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

fn minor(v: &Version) -> u64 {
    v.to_string()
        .split('.')
        .nth(1)
        .and_then(|m| m.parse().ok())
        .unwrap_or(0)
}

impl ResolvedTool {
    /// The note subject naming the tool that runs.
    pub fn subject(&self) -> NoteSubject {
        NoteSubject::Tool(self.tool.clone())
    }
}
