//! Provisioning (spec 06.84–06.103): Forge's pinned releases installed into the tool cache under a lock, checked
//! against their sha256 before anything is extracted or run, package pins installed by their ecosystem's
//! installer, the install state of each pin as a value, under the downloads of the invocation's trigger (06.96),
//! and the PATH directories that expose pins to a session.
//!
//! Every install holds `<cache>/tools/<tool>/.<version>.lock`, checks the state again once it has the lock, and
//! builds the release beside its directory before renaming it into place, so `tools/<tool>/<version>/` exists
//! only when complete (06.86, 06.88). A package install cannot move once built (installers record absolute
//! paths): it is built in place and counts only once its marker is written, last (06.91).

mod path;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use forge_core::archive::ArchiveError;
use forge_core::fs::{Lock, LockError, Mode, WriteError, is_executable, write_atomic};
use forge_core::hash::Sha256Hex;
use forge_core::ids::{EcosystemId, ReleaseVersion, ToolId};
use forge_core::output::{Note, NoteKind};
use forge_core::platform::{Libc, Platform};
use forge_core::release::{self, FetchError};
use forge_core::state::StateFile;
use forge_core::template::Template;
use forge_core::world::home::{Home, LayerAccess, RepoId};
use forge_core::world::http::{Http, HttpError};
use forge_core::world::proc::Proc;
use forge_packs::model::support::Tool;
pub use forge_packs::model::tool_provision::{Asset, Installs, Package, PinSource, Provision, Release};
use forge_packs::model::tool_provision::{InstallHole, LauncherHole, VersionHole};
use forge_sdk::action::Downloads;
use serde::{Deserialize, Serialize};

use crate::runner::{RunFailure, SearchPath, ToolRunner};
use crate::spec::ToolSpecs;

/// Written last into a package install: its presence means the install completed (06.91).
pub const MARKER: &str = ".forge-installed";

// ---------------------------------------------------------------------------------------------------------------
// The pin

/// The asset keys of `platform`, most specific first (`Linux-x86_64-musl`, then `Linux-x86_64`).
pub fn platform_keys(platform: Platform) -> Vec<String> {
    let base = format!("{}-{}", platform.os_name(), platform.arch_name());
    match platform.libc {
        Libc::Musl => vec![format!("{base}-musl"), base],
        Libc::System => vec![base],
    }
}

/// How long an installer may run (06.165): Forge's pins' and a pack test case's packages (04.83) alike.
pub const INSTALL_TIMEOUT: Duration = Duration::from_secs(15 * 60);

/// A failed install, as remembered (06.94) and reported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallFailure {
    /// The note kind (06.93).
    pub kind: NoteKind,
    /// The note's text.
    pub text: String,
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
    #[error("{}", no_platform(tool, version, &platform_name(*platform)))]
    NoPlatform {
        /// The tool.
        tool: ToolId,
        /// Its pin.
        version: ReleaseVersion,
        /// The machine, when Forge knows it.
        platform: Option<Platform>,
    },
    /// The invocation's downloads are `forbidden` (06.96).
    #[error("Forge's {tool} {version} is not installed and downloads are off here")]
    Offline {
        /// The tool.
        tool: ToolId,
        /// Its pin.
        version: ReleaseVersion,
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
        ecosystem: EcosystemId,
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
        /// Why, as its output says (06.73), or the reason it could not run.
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
    /// Another process held the release's lock past the wait.
    #[error("could not install {tool} {version}: {source}")]
    Locked {
        /// The tool.
        tool: ToolId,
        /// Its pin.
        version: ReleaseVersion,
        /// Why.
        #[source]
        source: LockError,
    },
    /// The last install failed, and this invocation does not retry (06.94).
    #[error("{}", .0.text)]
    Remembered(InstallFailure),
}

impl ProvisionError {
    /// Its note kind (06.93).
    pub fn note_kind(&self) -> NoteKind {
        match self {
            ProvisionError::NoPlatform { .. } | ProvisionError::Offline { .. } => NoteKind::MissingTool,
            ProvisionError::Download { .. } | ProvisionError::Installer { .. } => NoteKind::Machine,
            ProvisionError::Checksum { .. }
            | ProvisionError::Extract { .. }
            | ProvisionError::NoExecutable { .. }
            | ProvisionError::Repackaged { .. } => NoteKind::Config,
            ProvisionError::NoInstaller { .. } | ProvisionError::Cache { .. } | ProvisionError::Locked { .. } => {
                NoteKind::ForgeFailure
            }
            ProvisionError::Remembered(f) => f.kind,
        }
    }

    /// The note it gives, about its tool.
    pub fn note(&self, tool: &ToolId) -> Note {
        Note::new(self.note_kind(), self.to_string()).about(tool)
    }

    /// What is remembered of it; `None` for what is not a failure of the install itself (the policy, a
    /// remembered failure).
    fn remembered(&self) -> Option<InstallFailure> {
        match self {
            ProvisionError::Offline { .. } | ProvisionError::Remembered(_) => None,
            e => Some(InstallFailure { kind: e.note_kind(), text: e.to_string() }),
        }
    }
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
    /// `installed <tool> <version>, …`, when anything was installed.
    pub fn installed_line(&self) -> Option<String> {
        (!self.installed.is_empty()).then(|| {
            let list: Vec<String> = self.installed.iter().map(|(t, v)| format!("{t} {v}")).collect();
            format!("installed {}", list.join(", "))
        })
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The provisioner

/// Installs and finds Forge's pins in the tool cache, under the invocation's downloads. Built by the tool table
/// alone ([`crate::ToolTable`]).
#[derive(Debug)]
pub struct Provisioner<'w> {
    home: &'w Home,
    /// The repository whose failure memory it keeps (06.94); none outside a repository.
    repo: Option<RepoId>,
    http: &'w Http,
    proc: &'w Proc,
    /// The `PATH` installers run with.
    search: SearchPath,
    specs: ToolSpecs,
    platform: Option<Platform>,
    downloads: Downloads,
    /// The pins it installed, whoever asked (a resolution installs a pin first, 06.24): `ensure_all` reports them, so
    /// `forge apply` says what it installed even when its analysis did the download (06.99).
    installed: Mutex<Vec<(ToolId, ReleaseVersion)>>,
}

/// What a provisioner works with: the World's parts it uses, the pins it knows and the downloads it is under.
#[derive(Debug)]
pub(crate) struct ProvisionWorld<'w> {
    /// The cache and state roots.
    pub(crate) home: &'w Home,
    /// The repository whose failure memory it keeps (06.94).
    pub(crate) repo: Option<RepoId>,
    /// Downloads.
    pub(crate) http: &'w Http,
    /// Installers.
    pub(crate) proc: &'w Proc,
    /// The `PATH` installers run with.
    pub(crate) search: SearchPath,
    /// The tools, with their pins.
    pub(crate) specs: ToolSpecs,
    /// This machine.
    pub(crate) platform: Option<Platform>,
    /// The invocation's downloads (06.96).
    pub(crate) downloads: Downloads,
}

impl<'w> Provisioner<'w> {
    /// A provisioner.
    pub(crate) fn new(world: ProvisionWorld<'w>) -> Provisioner<'w> {
        Provisioner {
            home: world.home,
            repo: world.repo,
            http: world.http,
            proc: world.proc,
            search: world.search,
            specs: world.specs,
            platform: world.platform,
            downloads: world.downloads,
            installed: Mutex::new(Vec::new()),
        }
    }

    fn installed(&self) -> std::sync::MutexGuard<'_, Vec<(ToolId, ReleaseVersion)>> {
        self.installed.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The invocation's downloads (06.96).
    pub fn downloads(&self) -> Downloads {
        self.downloads
    }

    /// The home whose cache it uses.
    pub fn home(&self) -> &'w Home {
        self.home
    }

    fn cache_err(pin: &Provision, what: impl Into<String>) -> impl FnOnce(io::Error) -> ProvisionError + '_ {
        let what = what.into();
        move |source| ProvisionError::Cache { tool: pin.tool.clone(), version: pin.version.clone(), what, source }
    }

    fn write_err(pin: &Provision, what: impl Into<String>) -> impl FnOnce(WriteError) -> ProvisionError + '_ {
        let cache = Self::cache_err(pin, what);
        move |e| cache(e.source)
    }

    /// The pinned tool installing `p`'s ecosystem: its spec, its pin and what it installs (06.89).
    fn installer_of(&self, pin: &Provision, p: &Package) -> Result<(&Tool, &Provision, &Installs), ProvisionError> {
        self.specs
            .installer(&p.ecosystem)
            .and_then(|s| Some((s.as_ref(), s.provision.as_ref()?)))
            .and_then(|(s, ip)| ip.installs.as_ref().map(|i| (s, ip, i)))
            .ok_or_else(|| ProvisionError::NoInstaller {
                tool: pin.tool.clone(),
                version: pin.version.clone(),
                ecosystem: p.ecosystem.clone(),
            })
    }

    /// `{tools}`: the installer's shared cache and runtimes (`tools/.shared/<installer>/`).
    fn shared(&self, installer: &Provision) -> PathBuf {
        self.home.tool_shared_dir(&installer.tool)
    }

    /// The executable of `pin` installed in `dir`.
    fn exe_in(&self, pin: &Provision, dir: &Path) -> Result<PathBuf, ProvisionError> {
        match &pin.source {
            PinSource::Release(r) => Ok(dir.join(r.files.first().map_or(pin.tool.as_str(), String::as_str))),
            PinSource::Package(p) => {
                let (_, installer, i) = self.installer_of(pin, p)?;
                if i.launch.is_some() {
                    return Ok(dir.join("bin").join(&p.binary));
                }
                Ok(Installing { pin, package: p, installs: i, dir, tools: self.shared(installer) }.built())
            }
        }
    }

    fn complete(&self, pin: &Provision, dir: &Path) -> Option<PathBuf> {
        let exe = self.exe_in(pin, dir).ok()?;
        let done = match &pin.source {
            PinSource::Release(r) => r.files.iter().all(|f| is_executable(&dir.join(f))),
            PinSource::Package(_) => dir.join(MARKER).is_file() && is_executable(&exe),
        };
        done.then_some(exe)
    }

    /// The repository's failure memory (06.94), by `<tool>@<version>`; none outside a repository.
    fn failures(&self) -> Option<StateFile<BTreeMap<String, InstallFailure>>> {
        self.repo.as_ref().map(|repo| StateFile::new(self.home, self.home.tool_failures(repo)))
    }

    /// Remembers `failure` for `pin`, or forgets the pin's failure (`None`). A memory that cannot be written only
    /// costs a retry: the install's own result is what the caller gets.
    fn remember(&self, pin: &Provision, failure: Option<InstallFailure>) {
        let key = failure_key(pin);
        let Some(memory) = self.failures() else { return };
        let _ = memory.update(|all| match failure {
            Some(f) => {
                all.insert(key, f);
            }
            None => {
                all.remove(&key);
            }
        });
    }

    /// The pin's install state: a few `stat`s and at most one small read, safe on a hook's hot path.
    pub fn state(&self, pin: &Provision) -> InstallState {
        for layer in self.home.tool_cache_layers() {
            let dir = layer.tool_dir(&pin.tool, &pin.version);
            if let Some(exe) = self.complete(pin, &dir) {
                return InstallState::Installed { exe, layer: layer.access() };
            }
        }
        if let Some(f) = self.failures().and_then(|m| m.read().remove(&failure_key(pin))) {
            return InstallState::Failed(f);
        }
        if self.home.writable_tool_cache().tool_dir(&pin.tool, &pin.version).exists() {
            return InstallState::Incomplete;
        }
        InstallState::Absent
    }

    /// The pin's executable, installing it first (and its installer) where downloads are allowed (06.24, 06.86).
    pub fn ensure(&self, pin: &Provision) -> Result<PathBuf, ProvisionError> {
        match (self.state(pin), self.downloads) {
            (InstallState::Installed { exe, .. }, _) => return Ok(exe),
            (InstallState::Failed(f), Downloads::Forbidden) => {
                return Err(ProvisionError::Remembered(f));
            }
            (_, Downloads::Forbidden) => {
                return Err(ProvisionError::Offline { tool: pin.tool.clone(), version: pin.version.clone() });
            }
            (_, Downloads::Allowed) => {}
        }
        let layer = self.home.writable_tool_cache();
        let dir = layer.tool_dir(&pin.tool, &pin.version);
        let lock = Lock::of(&dir, release::INSTALL_WAIT).map_err(|source| ProvisionError::Locked {
            tool: pin.tool.clone(),
            version: pin.version.clone(),
            source,
        })?;
        // Another process may have installed it while this one waited for the lock.
        if let Some(exe) = self.complete(pin, &dir) {
            return Ok(exe);
        }
        let result = self.install(pin, &dir);
        match result.as_ref().map_err(ProvisionError::remembered) {
            Ok(_) => {
                self.remember(pin, None);
                self.installed().push((pin.tool.clone(), pin.version.clone()));
            }
            Err(Some(f)) => self.remember(pin, Some(f)),
            Err(None) => {}
        }
        drop(lock);
        result
    }

    fn install(&self, pin: &Provision, dir: &Path) -> Result<PathBuf, ProvisionError> {
        match &pin.source {
            PinSource::Release(r) => self.install_release(pin, r, dir),
            PinSource::Package(p) => self.install_package(pin, p, dir),
        }
    }

    fn install_release(&self, pin: &Provision, r: &Release, dir: &Path) -> Result<PathBuf, ProvisionError> {
        let no_platform = || ProvisionError::NoPlatform {
            tool: pin.tool.clone(),
            version: pin.version.clone(),
            platform: self.platform,
        };
        let platform = self.platform.ok_or_else(no_platform)?;
        let asset = platform_keys(platform).iter().find_map(|k| r.assets.get(k)).ok_or_else(no_platform)?;
        let at = |t: &Template<VersionHole>| t.fill(|VersionHole::Version| pin.version.as_str().into());
        let url = format!("{}{}", at(&r.url), at(&asset.file));
        let names: Vec<&str> = r.files.iter().map(String::as_str).collect();
        let (tool, version) = (pin.tool.clone(), pin.version.clone());
        let stage = release::fetch(self.http, &url, &asset.sha256, &names, dir).map_err(|e| match e {
            FetchError::Download(HttpError::Checksum { expected, actual }) => {
                ProvisionError::Checksum { tool, version, url: url.clone(), want: expected, got: actual }
            }
            FetchError::Download(source) => ProvisionError::Download { tool, version, url: url.clone(), source },
            FetchError::Extract(source) => ProvisionError::Extract { tool, version, source },
            FetchError::Cache { what, source } => Self::cache_err(pin, what)(source),
        })?;
        if dir.exists() {
            fs::remove_dir_all(dir).map_err(Self::cache_err(pin, "cannot remove an incomplete install"))?;
        }
        fs::rename(stage.keep(), dir).map_err(Self::cache_err(pin, "cannot move it into place"))?;
        self.complete(pin, dir).ok_or_else(|| {
            Self::cache_err(pin, "it is incomplete after its install")(io::Error::other("missing executable"))
        })
    }

    fn install_package(&self, pin: &Provision, p: &Package, dir: &Path) -> Result<PathBuf, ProvisionError> {
        let (installer_spec, installer, i) = self.installer_of(pin, p)?;
        let installer_exe = self.ensure(installer)?;
        if dir.exists() {
            fs::remove_dir_all(dir).map_err(Self::cache_err(pin, "cannot remove an incomplete install"))?;
        }
        forge_core::fs::private_dir(dir).map_err(Self::write_err(pin, "cannot create its directory"))?;
        let installing = Installing { pin, package: p, installs: i, dir, tools: self.shared(installer) };
        if let Some(m) = &i.manifest {
            let text = installing.fill(&m.text);
            write_atomic(&dir.join(&m.file), text.as_bytes(), Mode::Private)
                .map_err(Self::write_err(pin, format!("cannot write {}", m.file)))?;
        }
        // From the tool's directory, so no project's or person's config of the installer applies (06.89).
        let argv: Vec<String> = std::iter::once(installer_exe.to_string_lossy().into_owned())
            .chain(i.args.iter().map(|a| installing.fill(a)))
            .collect();
        let runner = ToolRunner::new(self.proc, &self.search, None);
        let mut inv = runner.invocation(installer_spec, &argv).cwd(dir).timeout(INSTALL_TIMEOUT);
        for (k, v) in &i.env {
            inv = inv.env(k, installing.fill(v));
        }
        for k in &i.unset {
            inv = inv.env_remove(k);
        }
        let failed = |why: String| ProvisionError::Installer {
            by: installer.tool.clone(),
            tool: pin.tool.clone(),
            version: pin.version.clone(),
            why,
        };
        let out = runner.run(&installer.tool, &inv).map_err(|e| match e {
            RunFailure::CouldNotStart { error, .. } => failed(error),
            stopped => failed(stopped.to_string()),
        })?;
        if !out.status.success() {
            return Err(failed(installer_spec.failure(&out.stdout, &out.stderr)));
        }
        let built = installing.built();
        let missing = || {
            let _ = fs::remove_dir_all(dir);
            ProvisionError::NoExecutable {
                by: installer.tool.clone(),
                package: p.name.clone(),
                version: pin.version.clone(),
                binary: p.binary.clone(),
            }
        };
        // a launched binary need not be executable itself
        let present = if i.launch.is_some() { built.exists() } else { is_executable(&built) };
        if !present {
            return Err(missing());
        }
        let exe = match &i.launch {
            None => built.clone(),
            Some(words) => {
                let word = |h: &LauncherHole| match h {
                    LauncherHole::Installer => installer_exe.to_string_lossy(),
                    LauncherHole::Bin => built.to_string_lossy(),
                };
                let argv: Vec<String> = words.iter().map(|w| w.fill(word)).collect();
                let exe = dir.join("bin").join(&p.binary);
                forge_core::shell::write_launcher(&exe, &argv)
                    .map_err(Self::write_err(pin, "cannot write its launcher"))?;
                exe
            }
        };
        if !p.sha256.is_empty() {
            let no_platform = || {
                let _ = fs::remove_dir_all(dir);
                ProvisionError::NoPlatform {
                    tool: pin.tool.clone(),
                    version: pin.version.clone(),
                    platform: self.platform,
                }
            };
            let platform = self.platform.ok_or_else(no_platform)?;
            let want = platform_keys(platform).iter().find_map(|k| p.sha256.get(k)).ok_or_else(no_platform)?;
            let got = Sha256Hex::of_file(&built).map_err(Self::cache_err(pin, "cannot read the installed binary"))?;
            if &got != want {
                let _ = fs::remove_dir_all(dir);
                return Err(ProvisionError::Repackaged {
                    by: installer.tool.clone(),
                    tool: pin.tool.clone(),
                    version: pin.version.clone(),
                    want: want.clone(),
                    got,
                });
            }
        }
        write_atomic(&dir.join(MARKER), format!("{} {}\n", pin.tool, pin.version).as_bytes(), Mode::Private)
            .map_err(Self::write_err(pin, "cannot finish the install"))?;
        Ok(exe)
    }

    /// The tools among `tools` that `ensure_all` installs or finds: those with a pin, each once, in order.
    pub fn pinned<'a>(&self, tools: impl IntoIterator<Item = &'a ToolId>) -> Vec<&'a ToolId> {
        let wanted: BTreeSet<&ToolId> = tools.into_iter().collect();
        wanted.into_iter().filter(|id| self.specs.get(id).is_some_and(|s| s.provision.is_some())).collect()
    }

    /// Installs the pins of `tools` and of every installer they need (06.99), never stopping at a failure, and
    /// links the PATH directories. A shared failure (an installer's) is reported once. `on` hears each pin's progress.
    pub fn ensure_all<'a>(
        &self,
        tools: impl IntoIterator<Item = &'a ToolId>,
        on: &mut dyn FnMut(&ToolId, Progress),
    ) -> ProvisionReport {
        let mut report = ProvisionReport::default();
        let mut failed_installers: BTreeSet<ToolId> = BTreeSet::new();
        for pin in self.pinned(tools).into_iter().filter_map(|id| self.specs.get(id)?.provision.as_ref()) {
            let before = self.installed().len();
            on(&pin.tool, Progress::Installing);
            let result = self.ensure(pin);
            on(
                &pin.tool,
                match &result {
                    Ok(_) if self.installed().len() > before => Progress::Installed,
                    Ok(_) => Progress::Ready,
                    Err(_) => Progress::Failed,
                },
            );
            match result {
                Ok(_) if self.installed().iter().any(|(t, v)| *t == pin.tool && *v == pin.version) => {
                    report.installed.push((pin.tool.clone(), pin.version.clone()));
                }
                Ok(_) => {}
                Err(e) => {
                    let repeated =
                        matches!(&e, ProvisionError::Installer { by, .. } if !failed_installers.insert(by.clone()));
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
}

/// Where `ensure_all` stands with a tool: told before (`Installing`) and after each pin (10.84).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    /// Being looked for, and downloaded when missing.
    Installing,
    /// Downloaded and installed now.
    Installed,
    /// Already in place.
    Ready,
    /// Not installed: the report says why.
    Failed,
}

/// The text of a pin without an asset for this platform (06.29 `no-platform`, 06.93).
pub(crate) fn no_platform(tool: &ToolId, version: &ReleaseVersion, platform: &str) -> String {
    format!("Forge has no pinned {tool} {version} for {platform}; the checks that use it are skipped")
}

/// How notes name the machine: its platform, else "this platform".
pub(crate) fn platform_name(platform: Option<Platform>) -> String {
    platform.map_or_else(|| "this platform".to_owned(), |p| p.to_string())
}

/// A pin's key in the failure memory.
fn failure_key(pin: &Provision) -> String {
    format!("{}@{}", pin.tool, pin.version)
}

/// What the texts installing a pinned package name.
struct Installing<'a> {
    pin: &'a Provision,
    package: &'a Package,
    installs: &'a Installs,
    dir: &'a Path,
    tools: PathBuf,
}

impl Installing<'_> {
    fn fill(&self, text: &Template<InstallHole>) -> String {
        text.fill(|h| match h {
            InstallHole::Name => self.pin.tool.as_str().into(),
            InstallHole::Dir => self.dir.to_string_lossy(),
            InstallHole::Tools => self.tools.to_string_lossy(),
            InstallHole::Package(h) => h.value(self.package, &self.pin.version, self.installs.runtime.as_ref()).into(),
        })
    }

    /// The executable the installer makes.
    fn built(&self) -> PathBuf {
        self.dir.join(self.fill(&self.installs.bin))
    }
}
