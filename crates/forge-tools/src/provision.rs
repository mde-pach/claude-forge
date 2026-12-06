//! Provisioning (spec 06.84–06.103): Forge's pinned releases installed into the tool cache under a lock, checked
//! against their sha256 before anything is extracted or run, package pins installed by their ecosystem's
//! installer, the install state of each pin as a value, the network policy fixed once per invocation, and the
//! PATH directories that expose pins to a session.
//!
//! Every install holds `<cache>/tools/<tool>/.<version>.lock`, checks the state again once it has the lock, and
//! builds the release beside its directory before renaming it into place, so `tools/<tool>/<version>/` exists
//! only when complete (06.86, 06.88). A package install cannot move once built (installers record absolute
//! paths): it is built in place and counts only once its marker is written, last (06.91).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::{self, File};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use forge_core::archive::{self, ArchiveError, ArchiveKind};
use forge_core::fs::{TempPath, is_executable, write_atomic};
use forge_core::hash::Sha256Hex;
use forge_core::ids::{ReleaseVersion, ToolId};
use forge_core::output::{Note, NoteKind, NoteSubject};
use forge_core::platform::{Libc, Platform};
use forge_core::version::Version;
use forge_core::world::env::Downloads;
use forge_core::world::home::{Home, LayerAccess, RepoId};
use forge_core::world::http::{Http, HttpError};
use forge_core::world::proc::{Invocation, Proc};
use forge_packs::model::condition::{Condition, Plan};
use forge_packs::model::support::Provision;
use serde::{Deserialize, Serialize};

use crate::spec::{SpecError, ToolSpecs};

/// Written last into a package install: its presence means the install completed (06.91).
pub const MARKER: &str = ".forge-installed";

// ---------------------------------------------------------------------------------------------------------------
// The pin

#[derive(Deserialize)]
struct ProvisionWire {
    version: String,
    release: Option<ReleaseWire>,
    package: Option<PackageWire>,
    path: Option<Vec<String>>,
    installs: Option<InstallsWire>,
}

#[derive(Deserialize)]
struct ReleaseWire {
    url: String,
    files: Option<Vec<String>>,
    assets: BTreeMap<String, AssetWire>,
}

#[derive(Deserialize)]
struct AssetWire {
    file: String,
    sha256: String,
}

#[derive(Deserialize)]
struct PackageWire {
    from: String,
    name: String,
    binary: Option<String>,
    sha256: Option<BTreeMap<String, String>>,
}

#[derive(Deserialize)]
struct InstallsWire {
    ecosystem: String,
    args: Vec<String>,
    env: Option<BTreeMap<String, String>>,
    unset: Option<Vec<String>>,
    manifest: Option<ManifestWire>,
    bin: String,
    launch: Option<Vec<String>>,
    runtime: Option<RuntimeWire>,
}

#[derive(Deserialize)]
struct ManifestWire {
    file: String,
    text: String,
}

#[derive(Deserialize)]
struct RuntimeWire {
    name: String,
    version: String,
}

/// One platform's release asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    /// The file name under the release URL (`{version}` substituted when downloading).
    pub file: String,
    /// Its sha256.
    pub sha256: Sha256Hex,
}

/// A release pin: `https://` assets checked against a sha256 per platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// The directory URL, ending in `/` (`{version}` substituted).
    pub url: String,
    /// The executables taken out of the asset; the first is the tool's executable.
    pub files: Vec<String>,
    /// The assets, by platform key (`Darwin-arm64`, `Linux-x86_64-musl`, …).
    pub assets: BTreeMap<String, Asset>,
}

/// A package pin, installed by its ecosystem's installer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// The ecosystem (`pypi`, `npm`).
    pub ecosystem: String,
    /// The package's name.
    pub name: String,
    /// The executable it provides.
    pub binary: String,
    /// For a package repackaging an upstream binary: that binary's sha256 per platform (06.90).
    pub sha256: BTreeMap<String, Sha256Hex>,
}

/// Where a pin comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinSource {
    /// A release asset.
    Release(Release),
    /// A package.
    Package(Package),
}

/// What an installer pin installs and how (`provision.installs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installs {
    /// The ecosystem whose packages it installs.
    pub ecosystem: String,
    /// The installer's arguments.
    pub args: Vec<String>,
    /// Variables set for it.
    pub env: Vec<(String, String)>,
    /// Variables removed for it.
    pub unset: Vec<String>,
    /// A manifest written into the tool directory first: file name and text.
    pub manifest: Option<(String, String)>,
    /// Where the installed executable is, under the tool directory.
    pub bin: String,
    /// A launcher written as `bin/<binary>` when the executable needs one.
    pub launch: Option<Vec<String>>,
    /// The pinned runtime it installs on: name and version.
    pub runtime: Option<(String, String)>,
}

/// The single release of a tool that Forge supplies (spec 06 "Pin").
#[derive(Debug, Clone)]
pub struct Pin {
    /// The tool.
    pub tool: ToolId,
    /// The pinned version, compared.
    pub version: Version,
    /// The pinned version as written: the directory name and `{version}`.
    pub release: ReleaseVersion,
    /// Where it comes from.
    pub source: PinSource,
    /// The executables linked into `<cache>/path/<tool>/`.
    pub path: Vec<String>,
    /// What it installs, when it is an installer.
    pub installs: Option<Installs>,
    /// Where it is exposed to a session (06.101).
    pub expose: Option<Condition<Plan>>,
}

impl Pin {
    pub(crate) fn parse(tool: &ToolId, p: &Provision) -> Result<Pin, SpecError> {
        let err = |why: String| SpecError {
            tool: tool.clone(),
            section: "provision",
            why,
        };
        let w: ProvisionWire = crate::spec::section(tool, "provision", &p.spec)?
            .ok_or_else(|| err("the section is empty".to_owned()))?;
        let release = ReleaseVersion::parse(&w.version).map_err(|e| err(e.to_string()))?;
        let sha = |s: &str| Sha256Hex::parse(s).map_err(|e| err(e.to_string()));
        let source = match (w.release, w.package) {
            (Some(r), None) => {
                if !r.url.starts_with("https://") {
                    return Err(err(format!("{} is not an https:// URL", r.url)));
                }
                let mut assets = BTreeMap::new();
                for (k, a) in r.assets {
                    assets.insert(
                        k,
                        Asset {
                            file: a.file,
                            sha256: sha(&a.sha256)?,
                        },
                    );
                }
                PinSource::Release(Release {
                    url: r.url,
                    files: r.files.unwrap_or_else(|| vec![tool.to_string()]),
                    assets,
                })
            }
            (None, Some(pk)) => {
                let mut sums = BTreeMap::new();
                for (k, s) in pk.sha256.unwrap_or_default() {
                    sums.insert(k, sha(&s)?);
                }
                PinSource::Package(Package {
                    ecosystem: pk.from,
                    binary: pk.binary.unwrap_or_else(|| tool.to_string()),
                    name: pk.name,
                    sha256: sums,
                })
            }
            _ => return Err(err("exactly one of release and package is given".to_owned())),
        };
        let installs = w.installs.map(|i| Installs {
            ecosystem: i.ecosystem,
            args: i.args,
            env: i.env.unwrap_or_default().into_iter().collect(),
            unset: i.unset.unwrap_or_default(),
            manifest: i.manifest.map(|m| (m.file, m.text)),
            bin: i.bin,
            launch: i.launch,
            runtime: i.runtime.map(|r| (r.name, r.version)),
        });
        Ok(Pin {
            tool: tool.clone(),
            version: p.version.clone(),
            release,
            source,
            path: w.path.unwrap_or_default(),
            installs,
            expose: p.expose.clone(),
        })
    }

    /// What `forge apply` records in the lock for this pin (06.103): tool, version and source.
    pub fn record(&self) -> PinRecord {
        PinRecord {
            tool: self.tool.clone(),
            version: self.release.to_string(),
            source: match &self.source {
                PinSource::Release(r) => r.url.replace("{version}", self.release.as_str()),
                PinSource::Package(p) => format!("{}:{}", p.ecosystem, p.name),
            },
            runtime: self
                .installs
                .as_ref()
                .and_then(|i| i.runtime.as_ref())
                .map(|(n, v)| format!("{n} {v}")),
        }
    }
}

/// A pin as the lock records it (06.103).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinRecord {
    /// The tool.
    pub tool: ToolId,
    /// The version.
    pub version: String,
    /// The release URL directory, or `<ecosystem>:<package>`.
    pub source: String,
    /// An installer's runtime (`python 3.12`).
    pub runtime: Option<String>,
}

/// The asset keys of `platform`, most specific first (`Linux-x86_64-musl`, then `Linux-x86_64`).
pub fn platform_keys(platform: Platform) -> Vec<String> {
    let base = format!("{}-{}", platform.os_name(), platform.arch_name());
    match platform.libc {
        Libc::Musl => vec![format!("{base}-musl"), base],
        Libc::System => vec![base],
    }
}

/// `{name}` placeholders of `text` replaced by their values; any other brace is kept.
pub(crate) fn fill(text: &str, vars: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('}').map(|end| (&after[..end], end)) {
            Some((name, end)) if vars.iter().any(|(n, _)| *n == name) => {
                let v = vars
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, v)| *v)
                    .unwrap_or_default();
                out.push_str(v);
                rest = &after[end + 1..];
            }
            _ => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

// ---------------------------------------------------------------------------------------------------------------
// Policy and state

/// Why this invocation may not download (06.96).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Offline {
    /// `FORGE_NO_DOWNLOAD` is set.
    Disabled,
    /// A hook or command on the hot path.
    HotPath,
}

/// Whether this invocation of Forge may download anything; fixed once per invocation (06.96).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NetPolicy {
    /// Downloads and installs are allowed.
    Allowed,
    /// Only what is already in the tool cache.
    CacheOnly(Offline),
}

impl NetPolicy {
    /// The policy of an invocation whose own kind `wants` a policy (06.96's table), overridden by
    /// `FORGE_NO_DOWNLOAD`.
    pub fn decide(downloads: Downloads, wants: NetPolicy) -> NetPolicy {
        match downloads {
            Downloads::Off => NetPolicy::CacheOnly(Offline::Disabled),
            Downloads::Allowed => wants,
        }
    }
}

/// The numbers of provisioning (PLAN §6 rule 13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProvisionPolicy {
    /// The largest download (06.95).
    pub max_download: u64,
    /// How long an installer may run.
    pub install_timeout: Duration,
}

impl Default for ProvisionPolicy {
    fn default() -> Self {
        ProvisionPolicy {
            max_download: 512 * 1024 * 1024,
            install_timeout: Duration::from_secs(15 * 60),
        }
    }
}

/// A failed install, as remembered (06.94) and reported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallFailure {
    /// The note kind (06.93), as written.
    pub kind: String,
    /// The note's text.
    pub text: String,
}

impl InstallFailure {
    /// The note kind.
    pub fn note_kind(&self) -> NoteKind {
        note_kind_of(&self.kind)
    }
}

pub(crate) fn note_kind_of(s: &str) -> NoteKind {
    [
        NoteKind::MissingTool,
        NoteKind::NotEnforced,
        NoteKind::NotApplicable,
        NoteKind::Machine,
        NoteKind::Config,
        NoteKind::ForgeFailure,
    ]
    .into_iter()
    .find(|k| k.as_str() == s)
    .unwrap_or(NoteKind::ForgeFailure)
}

/// The state of one pin in the tool cache (spec 06 "Install state").
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallState {
    /// Nowhere.
    Absent,
    /// A package directory without its marker: removed and installed again under `allowed`.
    Incomplete,
    /// Installed; the executable, and the layer that holds it.
    Installed {
        /// The executable.
        exe: PathBuf,
        /// The layer holding it.
        layer: LayerAccess,
    },
    /// The last install failed with this error (06.94).
    Failed(InstallFailure),
}

/// An install did not happen. Each is a note and never fails a check (06.93).
#[derive(Debug, thiserror::Error)]
pub enum ProvisionError {
    /// No asset for this platform (or Forge publishes nothing for it).
    #[error("Forge has no pinned {tool} {version} for {}; the checks that use it are skipped", platform.map_or_else(|| "this platform".to_owned(), |p| p.to_string()))]
    NoPlatform {
        /// The tool.
        tool: ToolId,
        /// Its pin.
        version: ReleaseVersion,
        /// The machine, when Forge knows it.
        platform: Option<Platform>,
    },
    /// The policy forbids downloading.
    #[error("Forge's {tool} {version} is not installed and downloads are off here")]
    Offline {
        /// The tool.
        tool: ToolId,
        /// Its pin.
        version: ReleaseVersion,
        /// Why.
        why: Offline,
    },
    /// The download failed (network, registry).
    #[error("could not download {tool} {version} ({url}): {source}")]
    Download {
        /// The tool.
        tool: ToolId,
        /// Its pin.
        version: ReleaseVersion,
        /// The URL.
        url: String,
        /// Why.
        #[source]
        source: HttpError,
    },
    /// The asset's sha256 is not the pin's (06.87).
    #[error(
        "The downloaded {tool} {version} ({url}) does not match its pinned sha256 {want} (got {got}), so it was not installed"
    )]
    Checksum {
        /// The tool.
        tool: ToolId,
        /// Its pin.
        version: ReleaseVersion,
        /// The URL.
        url: String,
        /// The pinned sha256.
        want: Sha256Hex,
        /// The downloaded sha256.
        got: Sha256Hex,
    },
    /// The verified asset does not hold the pin's files.
    #[error("could not unpack {tool} {version}: {source}")]
    Extract {
        /// The tool.
        tool: ToolId,
        /// Its pin.
        version: ReleaseVersion,
        /// Why.
        #[source]
        source: ArchiveError,
    },
    /// No pinned tool installs the package's ecosystem.
    #[error("{tool} {version} needs an installer of {ecosystem} packages, and Forge pins none")]
    NoInstaller {
        /// The tool.
        tool: ToolId,
        /// Its pin.
        version: ReleaseVersion,
        /// The ecosystem.
        ecosystem: String,
    },
    /// The installer failed.
    #[error("{by} could not install {tool} {version} ({why})")]
    Installer {
        /// The installer.
        by: ToolId,
        /// The tool.
        tool: ToolId,
        /// Its pin.
        version: ReleaseVersion,
        /// The installer's last line, or the reason it could not run.
        why: String,
    },
    /// The install left no executable (06.92).
    #[error("{by} installed {package} {version} but it has no {binary} executable")]
    NoExecutable {
        /// The installer.
        by: ToolId,
        /// The package.
        package: String,
        /// Its pin.
        version: ReleaseVersion,
        /// The executable.
        binary: String,
    },
    /// A repackaged binary is not the upstream one (06.90).
    #[error(
        "The {tool} {version} binary {by} installed does not match the upstream sha256 {want} (got {got}), so it was removed"
    )]
    Repackaged {
        /// The installer.
        by: ToolId,
        /// The tool.
        tool: ToolId,
        /// Its pin.
        version: ReleaseVersion,
        /// The upstream sha256.
        want: Sha256Hex,
        /// The installed binary's.
        got: Sha256Hex,
    },
    /// The cache cannot be written.
    #[error("could not install {tool} {version} into Forge's cache: {what} ({source})")]
    Cache {
        /// The tool.
        tool: ToolId,
        /// Its pin.
        version: ReleaseVersion,
        /// What failed.
        what: String,
        /// Why.
        #[source]
        source: io::Error,
    },
    /// The last install failed, and this invocation does not retry (06.94).
    #[error("{}", .0.text)]
    Remembered(InstallFailure),
}

impl ProvisionError {
    /// Its note kind (06.93).
    pub fn note_kind(&self) -> NoteKind {
        match self {
            ProvisionError::NoPlatform { .. } | ProvisionError::Offline { .. } => {
                NoteKind::MissingTool
            }
            ProvisionError::Download { .. } | ProvisionError::Installer { .. } => NoteKind::Machine,
            ProvisionError::Checksum { .. }
            | ProvisionError::Extract { .. }
            | ProvisionError::NoExecutable { .. }
            | ProvisionError::Repackaged { .. } => NoteKind::Config,
            ProvisionError::NoInstaller { .. } | ProvisionError::Cache { .. } => {
                NoteKind::ForgeFailure
            }
            ProvisionError::Remembered(f) => f.note_kind(),
        }
    }

    /// The note it gives, about its tool.
    pub fn note(&self, tool: &ToolId) -> Note {
        Note::new(self.note_kind(), self.to_string()).about(NoteSubject::Tool(tool.clone()))
    }

    /// What is remembered of it; `None` for what is not a failure of the install itself (the policy, a
    /// remembered failure).
    fn remembered(&self) -> Option<InstallFailure> {
        match self {
            ProvisionError::Offline { .. } | ProvisionError::Remembered(_) => None,
            e => Some(InstallFailure {
                kind: e.note_kind().as_str().to_owned(),
                text: e.to_string(),
            }),
        }
    }
}

/// The pins this process installed, whoever asked (a resolution installs a pin first, 06.24): `ensure_all` reports
/// them, so `forge apply` says what it installed even when its analysis did the download (06.99).
static INSTALLED: Mutex<Vec<(ToolId, ReleaseVersion)>> = Mutex::new(Vec::new());

fn installed_here(pin: &Pin) -> bool {
    INSTALLED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .any(|(t, v)| *t == pin.tool && *v == pin.release)
}

/// What [`Provisioner::ensure_all`] did (06.99).
#[derive(Debug, Default)]
pub struct ProvisionReport {
    /// The pins installed by this process.
    pub installed: Vec<(ToolId, ReleaseVersion)>,
    /// Each failure, once (a shared installer's failure is reported for the first tool that needed it).
    pub failures: Vec<(ToolId, ProvisionError)>,
}

impl ProvisionReport {
    /// `forge: installed <tool> <version>, …`, when anything was installed.
    pub fn installed_line(&self) -> Option<String> {
        (!self.installed.is_empty()).then(|| {
            let list: Vec<String> = self
                .installed
                .iter()
                .map(|(t, v)| format!("{t} {v}"))
                .collect();
            format!("forge: installed {}", list.join(", "))
        })
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The provisioner

/// Installs and finds Forge's pins in the tool cache, under one network policy.
#[derive(Debug, Clone, Copy)]
pub struct Provisioner<'w> {
    home: &'w Home,
    repo: &'w RepoId,
    http: &'w Http,
    proc: &'w Proc,
    specs: &'w ToolSpecs,
    platform: Option<Platform>,
    net: NetPolicy,
    policy: ProvisionPolicy,
}

/// What a provisioner works with: the World's parts it uses and the pins it knows.
#[derive(Debug, Clone, Copy)]
pub struct ProvisionWorld<'w> {
    /// The cache and state roots.
    pub home: &'w Home,
    /// The repository whose failure memory it keeps (06.94).
    pub repo: &'w RepoId,
    /// Downloads.
    pub http: &'w Http,
    /// Installers.
    pub proc: &'w Proc,
    /// The tools, with their pins.
    pub specs: &'w ToolSpecs,
    /// This machine.
    pub platform: Option<Platform>,
}

impl<'w> Provisioner<'w> {
    /// A provisioner under `net`.
    pub fn new(
        world: ProvisionWorld<'w>,
        net: NetPolicy,
        policy: ProvisionPolicy,
    ) -> Provisioner<'w> {
        Provisioner {
            home: world.home,
            repo: world.repo,
            http: world.http,
            proc: world.proc,
            specs: world.specs,
            platform: world.platform,
            net,
            policy,
        }
    }

    /// The network policy.
    pub fn net(&self) -> NetPolicy {
        self.net
    }

    /// The home whose cache it uses.
    pub fn home(&self) -> &'w Home {
        self.home
    }

    fn cache_err(
        pin: &Pin,
        what: impl Into<String>,
    ) -> impl FnOnce(io::Error) -> ProvisionError + '_ {
        let what = what.into();
        move |source| ProvisionError::Cache {
            tool: pin.tool.clone(),
            version: pin.release.clone(),
            what,
            source,
        }
    }

    fn installer_of(
        &self,
        pin: &Pin,
        p: &Package,
    ) -> Result<(&'w Pin, &'w Installs), ProvisionError> {
        self.specs
            .installer(&p.ecosystem)
            .and_then(|s| s.pin.as_ref())
            .and_then(|ip| ip.installs.as_ref().map(|i| (ip, i)))
            .ok_or_else(|| ProvisionError::NoInstaller {
                tool: pin.tool.clone(),
                version: pin.release.clone(),
                ecosystem: p.ecosystem.clone(),
            })
    }

    /// `{tools}`: the installer's shared cache and runtimes (`tools/.shared/<installer>/`).
    fn shared(&self, installer: &Pin) -> PathBuf {
        self.home.tool_shared_dir(&installer.tool)
    }

    /// The executable of `pin` installed in `dir`.
    fn exe_in(&self, pin: &Pin, dir: &Path) -> Result<PathBuf, ProvisionError> {
        match &pin.source {
            PinSource::Release(r) => {
                Ok(dir.join(r.files.first().map_or(pin.tool.as_str(), String::as_str)))
            }
            PinSource::Package(p) => {
                let (installer, i) = self.installer_of(pin, p)?;
                if i.launch.is_some() {
                    return Ok(dir.join("bin").join(&p.binary));
                }
                let d = dir.to_string_lossy();
                let tools = self.shared(installer);
                let t = tools.to_string_lossy();
                Ok(dir.join(fill(&i.bin, &package_vars(pin, p, i, &d, &t))))
            }
        }
    }

    fn complete(&self, pin: &Pin, dir: &Path) -> Option<PathBuf> {
        let exe = self.exe_in(pin, dir).ok()?;
        let done = match &pin.source {
            PinSource::Release(r) => r.files.iter().all(|f| is_executable(&dir.join(f))),
            PinSource::Package(_) => dir.join(MARKER).is_file() && is_executable(&exe),
        };
        done.then_some(exe)
    }

    /// The repository's failure memory, `<state>/<repo-id>/tools/failures.json` (06.94, chapter 12).
    fn failures_path(&self) -> PathBuf {
        self.home
            .repo_state_dir(self.repo)
            .join("tools")
            .join("failures.json")
    }

    /// The remembered failures, by `<tool>@<version>`; an absent or unreadable file remembers none.
    fn failures(&self) -> BTreeMap<String, InstallFailure> {
        fs::read(self.failures_path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Remembers `failure` for `pin`, or forgets the pin's failure (`None`), under the memory's own lock.
    fn remember(&self, pin: &Pin, failure: Option<InstallFailure>) {
        let path = self.failures_path();
        let Some(dir) = path.parent() else { return };
        if fs::create_dir_all(dir).is_err() {
            return;
        }
        let Ok(lock) = File::create(dir.join(".failures.lock")) else {
            return;
        };
        if lock.lock().is_err() {
            return;
        }
        let mut all = self.failures();
        let key = failure_key(pin);
        let changed = match failure {
            Some(f) => all.insert(key, f.clone()).is_none_or(|old| old != f),
            None => all.remove(&key).is_some(),
        };
        if changed && let Ok(bytes) = serde_json::to_vec_pretty(&all) {
            let _ = write_atomic(&path, &bytes);
        }
        drop(lock);
    }

    /// The pin's install state: a few `stat`s and at most one small read, safe on a hook's hot path.
    pub fn state(&self, pin: &Pin) -> InstallState {
        for layer in self.home.tool_cache_layers() {
            let dir = layer.tool_dir(&pin.tool, &pin.release);
            if let Some(exe) = self.complete(pin, &dir) {
                return InstallState::Installed {
                    exe,
                    layer: layer.access(),
                };
            }
        }
        if let Some(f) = self.failures().remove(&failure_key(pin)) {
            return InstallState::Failed(f);
        }
        if self
            .home
            .writable_tool_cache()
            .tool_dir(&pin.tool, &pin.release)
            .exists()
        {
            return InstallState::Incomplete;
        }
        InstallState::Absent
    }

    /// The pin's executable, installing it first (and its installer) when the policy allows (06.24, 06.86).
    pub fn ensure(&self, pin: &Pin) -> Result<PathBuf, ProvisionError> {
        match (self.state(pin), self.net) {
            (InstallState::Installed { exe, .. }, _) => return Ok(exe),
            (InstallState::Failed(f), NetPolicy::CacheOnly(_)) => {
                return Err(ProvisionError::Remembered(f));
            }
            (_, NetPolicy::CacheOnly(why)) => {
                return Err(ProvisionError::Offline {
                    tool: pin.tool.clone(),
                    version: pin.release.clone(),
                    why,
                });
            }
            (_, NetPolicy::Allowed) => {}
        }
        let layer = self.home.writable_tool_cache();
        let dir = layer.tool_dir(&pin.tool, &pin.release);
        let lock_path = layer.tool_lock(&pin.tool, &pin.release);
        let parent = lock_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        fs::create_dir_all(&parent).map_err(Self::cache_err(pin, "cannot create its directory"))?;
        let lock =
            File::create(&lock_path).map_err(Self::cache_err(pin, "cannot create its lock"))?;
        lock.lock()
            .map_err(Self::cache_err(pin, "cannot lock its directory"))?;
        // Another process may have installed it while this one waited for the lock.
        if let Some(exe) = self.complete(pin, &dir) {
            return Ok(exe);
        }
        let result = self.install(pin, &dir);
        match &result {
            Ok(_) => {
                self.remember(pin, None);
                INSTALLED
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push((pin.tool.clone(), pin.release.clone()));
            }
            Err(e) => {
                if let Some(f) = e.remembered() {
                    self.remember(pin, Some(f));
                }
            }
        }
        drop(lock);
        result
    }

    fn install(&self, pin: &Pin, dir: &Path) -> Result<PathBuf, ProvisionError> {
        match &pin.source {
            PinSource::Release(r) => self.install_release(pin, r, dir),
            PinSource::Package(p) => self.install_package(pin, p, dir),
        }
    }

    fn install_release(
        &self,
        pin: &Pin,
        r: &Release,
        dir: &Path,
    ) -> Result<PathBuf, ProvisionError> {
        let no_platform = || ProvisionError::NoPlatform {
            tool: pin.tool.clone(),
            version: pin.release.clone(),
            platform: self.platform,
        };
        let platform = self.platform.ok_or_else(no_platform)?;
        let asset = platform_keys(platform)
            .iter()
            .find_map(|k| r.assets.get(k))
            .ok_or_else(no_platform)?;
        let v = [("version", pin.release.as_str())];
        let file = fill(&asset.file, &v);
        let url = format!("{}{file}", fill(&r.url, &v));
        let download = TempPath::sibling_of(dir);
        self.http
            .download_verified(
                &url,
                download.path(),
                self.policy.max_download,
                &asset.sha256,
            )
            .map_err(|e| match e {
                HttpError::Checksum { expected, actual } => ProvisionError::Checksum {
                    tool: pin.tool.clone(),
                    version: pin.release.clone(),
                    url: url.clone(),
                    want: expected,
                    got: actual,
                },
                HttpError::Write { source, .. } => {
                    Self::cache_err(pin, "cannot write the download")(source)
                }
                other => ProvisionError::Download {
                    tool: pin.tool.clone(),
                    version: pin.release.clone(),
                    url: url.clone(),
                    source: other,
                },
            })?;
        let stage = TempPath::sibling_of(dir);
        fs::create_dir(stage.path())
            .map_err(Self::cache_err(pin, "cannot create its directory"))?;
        let names: Vec<&str> = r.files.iter().map(String::as_str).collect();
        archive::extract(
            download.path(),
            ArchiveKind::of(&file),
            &names,
            stage.path(),
        )
        .map_err(|source| ProvisionError::Extract {
            tool: pin.tool.clone(),
            version: pin.release.clone(),
            source,
        })?;
        if dir.exists() {
            fs::remove_dir_all(dir)
                .map_err(Self::cache_err(pin, "cannot remove an incomplete install"))?;
        }
        fs::rename(stage.path(), dir).map_err(Self::cache_err(pin, "cannot move it into place"))?;
        stage.keep();
        self.complete(pin, dir).ok_or_else(|| {
            Self::cache_err(pin, "it is incomplete after its install")(io::Error::other(
                "missing executable",
            ))
        })
    }

    fn install_package(
        &self,
        pin: &Pin,
        p: &Package,
        dir: &Path,
    ) -> Result<PathBuf, ProvisionError> {
        let (installer, i) = self.installer_of(pin, p)?;
        let installer_exe = self.ensure(installer)?;
        if dir.exists() {
            fs::remove_dir_all(dir)
                .map_err(Self::cache_err(pin, "cannot remove an incomplete install"))?;
        }
        fs::create_dir_all(dir).map_err(Self::cache_err(pin, "cannot create its directory"))?;
        let d = dir.to_string_lossy().into_owned();
        let tools_dir = self.shared(installer);
        let tools = tools_dir.to_string_lossy().into_owned();
        let mut vars = package_vars(pin, p, i, &d, &tools);
        if let Some((file, text)) = &i.manifest {
            fs::write(dir.join(file), fill(text, &vars))
                .map_err(Self::cache_err(pin, format!("cannot write {file}")))?;
        }
        // From the tool's directory, so no project's or person's config of the installer applies (06.89).
        let mut inv = Invocation::new(&installer_exe)
            .args(i.args.iter().map(|a| fill(a, &vars)))
            .cwd(dir)
            .timeout(self.policy.install_timeout);
        for (k, v) in &i.env {
            inv = inv.env(k, fill(v, &vars));
        }
        for k in &i.unset {
            inv = inv.env_remove(k);
        }
        let failed = |why: String| ProvisionError::Installer {
            by: installer.tool.clone(),
            tool: pin.tool.clone(),
            version: pin.release.clone(),
            why,
        };
        let out = self.proc.run(&inv).map_err(|e| failed(e.to_string()))?;
        if !out.status.success() {
            let stderr = out.stderr_text();
            let why = stderr
                .lines()
                .rev()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or("no error message");
            return Err(failed(why.to_owned()));
        }
        let built = dir.join(fill(&i.bin, &vars));
        let missing = || {
            let _ = fs::remove_dir_all(dir);
            ProvisionError::NoExecutable {
                by: installer.tool.clone(),
                package: p.name.clone(),
                version: pin.release.clone(),
                binary: p.binary.clone(),
            }
        };
        let exe = match &i.launch {
            None => {
                if !is_executable(&built) {
                    return Err(missing());
                }
                built.clone()
            }
            Some(words) => {
                if !built.exists() {
                    return Err(missing());
                }
                let inst = installer_exe.to_string_lossy().into_owned();
                let bin = built.to_string_lossy().into_owned();
                vars.push(("installer", &inst));
                vars.push(("bin", &bin));
                let line: Vec<String> = words
                    .iter()
                    .map(|w| forge_core::shell::quote(&fill(w, &vars)))
                    .collect();
                let exe = dir.join("bin").join(&p.binary);
                let script = format!("#!/bin/sh\nexec {} \"$@\"\n", line.join(" "));
                fs::create_dir_all(dir.join("bin"))
                    .and_then(|()| fs::write(&exe, script))
                    .and_then(|()| fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)))
                    .map_err(Self::cache_err(pin, "cannot write its launcher"))?;
                exe
            }
        };
        if !p.sha256.is_empty() {
            let no_platform = || {
                let _ = fs::remove_dir_all(dir);
                ProvisionError::NoPlatform {
                    tool: pin.tool.clone(),
                    version: pin.release.clone(),
                    platform: self.platform,
                }
            };
            let platform = self.platform.ok_or_else(no_platform)?;
            let want = platform_keys(platform)
                .iter()
                .find_map(|k| p.sha256.get(k))
                .ok_or_else(no_platform)?;
            let got = Sha256Hex::of_file(&built)
                .map_err(Self::cache_err(pin, "cannot read the installed binary"))?;
            if &got != want {
                let _ = fs::remove_dir_all(dir);
                return Err(ProvisionError::Repackaged {
                    by: installer.tool.clone(),
                    tool: pin.tool.clone(),
                    version: pin.release.clone(),
                    want: want.clone(),
                    got,
                });
            }
        }
        fs::write(dir.join(MARKER), format!("{} {}\n", pin.tool, pin.release))
            .map_err(Self::cache_err(pin, "cannot finish the install"))?;
        Ok(exe)
    }

    /// Installs the pins of `tools` and of every installer they need (06.99), never stopping at a failure, and
    /// links the PATH directories. A shared failure (an installer's) is reported once.
    pub fn ensure_all<'a>(&self, tools: impl IntoIterator<Item = &'a ToolId>) -> ProvisionReport {
        let mut report = ProvisionReport::default();
        let mut failed_installers: BTreeSet<ToolId> = BTreeSet::new();
        let wanted: BTreeSet<&ToolId> = tools.into_iter().collect();
        for id in wanted {
            let Some(pin) = self.specs.get(id).and_then(|s| s.pin.as_ref()) else {
                continue;
            };
            match self.ensure(pin) {
                Ok(_) => {
                    if installed_here(pin) {
                        report
                            .installed
                            .push((pin.tool.clone(), pin.release.clone()));
                    }
                }
                Err(e) => {
                    let installer = match &e {
                        ProvisionError::Installer { by, .. } => Some(by.clone()),
                        _ => None,
                    };
                    let repeated = installer.is_some_and(|by| !failed_installers.insert(by));
                    if !repeated {
                        report.failures.push((pin.tool.clone(), e));
                    }
                }
            }
        }
        if let Err(e) = self.link_path_dirs() {
            report.failures.push(*e);
        }
        report
    }

    /// Links each installed pin's `provision.path` executables into `<cache>/path/<tool>/`, and removes every
    /// other entry of `<cache>/path/` (06.100).
    pub fn link_path_dirs(&self) -> Result<(), Box<(ToolId, ProvisionError)>> {
        let root = self.home.path_root();
        let mut keep: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for spec in self.specs.iter() {
            let Some(pin) = spec.pin.as_ref().filter(|p| !p.path.is_empty()) else {
                continue;
            };
            let InstallState::Installed { exe, .. } = self.state(pin) else {
                continue;
            };
            let dir = self.home.path_dir(&pin.tool);
            let fail = |e: io::Error| {
                Box::new((
                    pin.tool.clone(),
                    Self::cache_err(pin, "cannot link its PATH directory")(e),
                ))
            };
            fs::create_dir_all(&dir).map_err(fail)?;
            for name in &pin.path {
                let target = exe.with_file_name(name);
                let link = dir.join(name);
                if fs::read_link(&link).is_ok_and(|t| t == target) {
                    continue;
                }
                let tmp = TempPath::sibling_of(&link);
                std::os::unix::fs::symlink(&target, tmp.path()).map_err(fail)?;
                fs::rename(tmp.path(), &link).map_err(fail)?;
                tmp.keep();
            }
            keep.insert(pin.tool.to_string(), pin.path.clone());
        }
        let Ok(entries) = fs::read_dir(&root) else {
            return Ok(());
        };
        for entry in entries.flatten() {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            match keep.get(&name) {
                Some(names) if p.is_dir() && !p.is_symlink() => {
                    for e in fs::read_dir(&p).into_iter().flatten().flatten() {
                        if !names
                            .iter()
                            .any(|n| e.file_name().to_string_lossy() == n.as_str())
                        {
                            let _ = fs::remove_file(e.path());
                        }
                    }
                }
                _ => {
                    let _ = fs::remove_dir_all(&p).or_else(|_| fs::remove_file(&p));
                }
            }
        }
        Ok(())
    }

    /// The PATH directories of the exposed tools, in tool id order (06.101): only pinned tools whose directory
    /// exists; a tool whose source has no `pinned` entry is never exposed (06.102).
    pub fn path_dirs<'a>(&self, exposed: impl IntoIterator<Item = &'a ToolId>) -> Vec<PathBuf> {
        let ids: BTreeSet<&ToolId> = exposed.into_iter().collect();
        ids.into_iter()
            .filter(|id| {
                self.specs.get(id).is_some_and(|s| {
                    s.pin.is_some()
                        && s.tool.sources.iter().any(|src| {
                            matches!(src, forge_packs::model::support::SourceSpec::Pinned)
                        })
                })
            })
            .map(|id| self.home.path_dir(id))
            .filter(|d| d.is_dir())
            .collect()
    }
}

/// The session's `PATH`: the exposed directories before the inherited `PATH`, no empty entry (06.101).
pub fn session_path(exposed: &[PathBuf], inherited: &[PathBuf]) -> String {
    exposed
        .iter()
        .chain(inherited.iter())
        .filter(|d| !d.as_os_str().is_empty())
        .map(|d| d.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(":")
}

/// A pin's key in the failure memory.
fn failure_key(pin: &Pin) -> String {
    format!("{}@{}", pin.tool, pin.release)
}

fn package_vars<'a>(
    pin: &'a Pin,
    p: &'a Package,
    i: &'a Installs,
    dir: &'a str,
    tools: &'a str,
) -> Vec<(&'a str, &'a str)> {
    vec![
        ("dir", dir),
        ("tools", tools),
        ("name", pin.tool.as_str()),
        ("package", p.name.as_str()),
        ("version", pin.release.as_str()),
        ("binary", p.binary.as_str()),
        (
            "runtime",
            i.runtime.as_ref().map_or("", |(_, v)| v.as_str()),
        ),
    ]
}

impl fmt::Display for NetPolicy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NetPolicy::Allowed => f.write_str("allowed"),
            NetPolicy::CacheOnly(Offline::Disabled) => f.write_str("cache-only (disabled)"),
            NetPolicy::CacheOnly(Offline::HotPath) => f.write_str("cache-only (hot-path)"),
        }
    }
}
