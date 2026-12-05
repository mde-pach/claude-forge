//! Installing the pinned tools into the cache and finding them again: a generic downloader and
//! verifier of what the built-in adapters' `provision` sections say (§17, [`crate::catalog`]).
//!
//! Layout under `<cache>/tools/<name>/<version>/`:
//!
//! | source        | contents                                         | executable              |
//! |---------------|--------------------------------------------------|-------------------------|
//! | release asset | its `files` (`uv`, `uvx`; `bun`; the binary)     | the first file          |
//! | package       | what its installer leaves, a launcher, marker    | `bin/<binary>`, or the installer's `bin` |
//!
//! Downloads are built in a temporary sibling and renamed into place, so their directory
//! exists only when complete. A package install cannot be moved after the fact (installers
//! record absolute paths), so it is built in place and counts as installed only once its
//! `.forge-installed` marker is written last. Every install runs under the tool version's lock
//! file. `<cache>/path/` holds only the pinned tools' `path` executables (uv's `uv` and `uvx`).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use forge_core::{Note, NoteKind};
use forge_home::Home;

use crate::archive::{self, Kind};
use crate::catalog::{Catalog, Installs, Package, Pin, Source};
use crate::env_file::sh_quote;
use crate::fsutil::{self, FileLock, TempPath};
use crate::http::{self, Http};
use crate::platform::Platform;

/// Written last into a package install: its presence means the install completed.
pub const MARKER: &str = ".forge-installed";

/// One tool after [`Provisioner::ensure_all`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provisioned {
    pub name: String,
    pub version: String,
    pub path: PathBuf,
    /// Installed by this call (rather than found in the cache).
    pub installed_now: bool,
}

/// What [`Provisioner::ensure_all`] did: the tools it has, and a note for each it has not.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProvisionReport {
    pub tools: Vec<Provisioned>,
    pub notes: Vec<Note>,
}

/// Installs and finds the tools of a [`Catalog`] in a [`Home`]'s cache.
#[derive(Debug)]
pub struct Provisioner {
    home: Home,
    catalog: Catalog,
    platform: Option<Platform>,
    http: Http,
}

/// `{key}` placeholders of an installer's texts replaced by their values; other braces are kept.
fn fill(text: &str, vars: &[(&str, &str)]) -> String {
    forge_core::template::fill_with(text, vars)
}

/// A launcher word, quoted for sh unless it is plain.
fn sh_word(w: &str) -> String {
    if !w.is_empty()
        && w.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_./=-".contains(&b))
    {
        w.to_owned()
    } else {
        sh_quote(w)
    }
}

impl Provisioner {
    /// Forge's tool table, this machine's platform, HTTPS downloads.
    pub fn new(home: Home) -> Provisioner {
        Provisioner::with(home, Catalog::builtin(), Platform::current(), Http::new())
    }

    pub fn with(
        home: Home,
        catalog: Catalog,
        platform: Option<Platform>,
        http: Http,
    ) -> Provisioner {
        Provisioner {
            home,
            catalog,
            platform,
            http,
        }
    }

    pub fn home(&self) -> &Home {
        &self.home
    }

    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    fn spec(&self, name: &str) -> Option<Pin> {
        self.catalog.get(name).copied()
    }

    fn dir(&self, spec: &Pin) -> Option<PathBuf> {
        self.home.tool_dir(spec.tool, spec.version).ok()
    }

    /// The installer of a package's ecosystem, and what it installs as.
    fn installer(&self, p: &Package) -> Option<(Pin, Installs)> {
        let i = self.catalog.installer(p.ecosystem).copied()?;
        Some((i, i.installs?))
    }

    /// The placeholders of an installer's texts for a package (`{installer}` and `{bin}` aside).
    fn vars<'a>(
        &'a self,
        spec: &'a Pin,
        p: &'a Package,
        i: &'a Installs,
        dir: &'a str,
        tools: &'a str,
    ) -> Vec<(&'a str, &'a str)> {
        vec![
            ("dir", dir),
            ("tools", tools),
            ("name", spec.tool),
            ("package", p.name),
            ("version", spec.version),
            ("binary", p.binary),
            ("runtime", i.runtime.map_or("", |r| r.1)),
        ]
    }

    fn exe(&self, spec: &Pin, dir: &Path) -> Option<PathBuf> {
        match spec.source {
            Source::Release(r) => Some(dir.join(r.files.first().copied().unwrap_or(spec.tool))),
            Source::Package(p) => {
                let (_, i) = self.installer(&p)?;
                if !i.launch.is_empty() {
                    return Some(dir.join("bin").join(p.binary));
                }
                let d = dir.to_str()?;
                let tools = self.home.tools_dir();
                let t = tools.to_str()?;
                Some(dir.join(fill(i.bin, &self.vars(spec, &p, &i, d, t))))
            }
        }
    }

    fn complete(&self, spec: &Pin, dir: &Path) -> bool {
        let Some(exe) = self.exe(spec, dir) else {
            return false;
        };
        match spec.source {
            Source::Release(r) => {
                fsutil::is_executable(&exe)
                    && r.files.iter().all(|f| fsutil::is_executable(&dir.join(f)))
            }
            Source::Package(_) => dir.join(MARKER).is_file() && fsutil::is_executable(&exe),
        }
    }

    /// Makes sure the pinned tool is installed and `<cache>/path` holds its `path` executables,
    /// and nothing but the pinned tools'. What `forge apply` calls for uv.
    pub fn ensure_on_path(&self, tool: &str) -> Result<PathBuf, Note> {
        let spec = self.spec(tool).ok_or_else(|| unknown(tool))?;
        let exe = self.ensure(spec.tool)?;
        self.link_path_dir(&spec, &exe).map_err(|e| {
            io_note(
                &spec,
                &format!("cannot link it into {}", self.home.path_dir().display()),
                e,
            )
        })?;
        Ok(exe)
    }

    /// Links the tool's `path` executables into its own directory of the PATH directory,
    /// `<cache>/path/<tool>/`: a session puts on the agent's PATH only the tools it should have
    /// (ty without uv in a Poetry project).
    fn link_path_dir(&self, spec: &Pin, exe: &Path) -> io::Result<()> {
        let path_dir = self.home.path_dir();
        let dir = path_dir.join(spec.tool);
        fs::create_dir_all(&dir)?;
        for name in spec.path {
            let target = exe.with_file_name(name);
            let link = dir.join(name);
            if fs::read_link(&link).is_ok_and(|t| t == target) {
                continue;
            }
            fsutil::replace_symlink(&target, &link)?;
        }
        // Only the pinned tools' own: anything else there would also land on the agent's PATH.
        let keep = self.catalog.path_tools();
        for entry in fs::read_dir(&path_dir)? {
            let entry = entry?;
            let p = entry.path();
            let own = keep.iter().find(|(t, _)| entry.file_name() == **t);
            match own {
                Some((_, names)) if p.is_dir() && !p.is_symlink() => {
                    for e in fs::read_dir(&p)?.flatten() {
                        if !names.iter().any(|n| e.file_name() == **n) {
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

    /// Ensures each tool (for `forge apply`), a tool with `path` executables linked into
    /// `<cache>/path`. Never stops at the first failure.
    pub fn ensure_all<'a>(&self, names: impl IntoIterator<Item = &'a str>) -> ProvisionReport {
        let mut report = ProvisionReport::default();
        for name in names {
            let Some(spec) = self.spec(name) else {
                report.notes.push(unknown(name));
                continue;
            };
            let before = self.resolve(name).is_some();
            let r = if spec.path.is_empty() {
                self.ensure(name)
            } else {
                self.ensure_on_path(name)
            };
            match r {
                Ok(path) => report.tools.push(Provisioned {
                    name: spec.tool.to_owned(),
                    version: spec.version.to_owned(),
                    path,
                    installed_now: !before,
                }),
                Err(n) => report.notes.push(n),
            }
        }
        report
    }

    fn install(&self, spec: &Pin, dir: &Path) -> Result<(), Note> {
        match spec.source {
            Source::Release(r) => {
                let files: Vec<&str> = if r.files.is_empty() {
                    vec![spec.tool]
                } else {
                    r.files.to_vec()
                };
                self.install_asset(spec, dir, &files)
            }
            Source::Package(p) => {
                let (installer, i) = self.installer(&p).ok_or_else(|| {
                    needs(
                        spec,
                        &format!("an installer of {} packages", p.ecosystem),
                        "Forge's tool table has none",
                    )
                })?;
                let exe = self.ensure(installer.tool)?;
                self.install_package(spec, dir, &p, &installer, &i, &exe)
            }
        }
    }

    fn install_asset(&self, spec: &Pin, dir: &Path, names: &[&str]) -> Result<(), Note> {
        let platform = self.platform.ok_or_else(|| no_platform(spec, None))?;
        let (base, asset) = spec
            .asset_for(&platform.lookup_keys())
            .ok_or_else(|| no_platform(spec, Some(platform)))?;
        let parent = dir.parent().expect("tool dirs have a parent");
        let url = format!("{base}{}", asset.file);
        let dl = TempPath::new(fsutil::temp_sibling(parent, "download"));
        let got = self
            .http
            .download(&url, dl.path(), http::MAX_DOWNLOAD)
            .map_err(|e| {
                Note::new(
                    NoteKind::Environment,
                    format!(
                        "Could not download {} {} ({url}): {e}. The checks that use it are skipped until it is downloaded; `forge apply` tries again.",
                        spec.tool, spec.version
                    ),
                )
            })?;
        if got != asset.sha256 {
            return Err(Note::new(
                NoteKind::Setup,
                format!(
                    "The downloaded {} {} ({url}) does not match its pinned sha256 {} (got {got}), so it was not installed. The checks that use it are skipped.",
                    spec.tool, spec.version, asset.sha256
                ),
            ));
        }
        let stage = TempPath::new(fsutil::temp_sibling(parent, "stage"));
        fs::create_dir(stage.path())
            .map_err(|e| io_note(spec, "cannot create its directory", e))?;
        archive::extract(dl.path(), Kind::of(asset.file), names, stage.path()).map_err(|e| {
            Note::new(
                NoteKind::Setup,
                format!(
                    "Could not unpack {} {} ({url}): {e}. The checks that use it are skipped.",
                    spec.tool, spec.version
                ),
            )
        })?;
        fsutil::replace_dir(stage, dir).map_err(|e| io_note(spec, "cannot move it into place", e))
    }

    fn fresh_dir(spec: &Pin, dir: &Path) -> Result<(), Note> {
        if dir.exists() {
            fs::remove_dir_all(dir)
                .map_err(|e| io_note(spec, "cannot remove an incomplete install", e))?;
        }
        fs::create_dir_all(dir).map_err(|e| io_note(spec, "cannot create its directory", e))
    }

    /// A package, installed by its ecosystem's installer as the installer's `installs` says.
    fn install_package(
        &self,
        spec: &Pin,
        dir: &Path,
        p: &Package,
        installer: &Pin,
        i: &Installs,
        installer_exe: &Path,
    ) -> Result<(), Note> {
        Self::fresh_dir(spec, dir)?;
        let utf8 = |p: &Path| -> Result<String, Note> {
            p.to_str().map(str::to_owned).ok_or_else(|| {
                io_note(
                    spec,
                    "its path is not UTF-8",
                    io::Error::other("non-UTF-8 cache path"),
                )
            })
        };
        let d = utf8(dir)?;
        let tools = utf8(&self.home.tools_dir())?;
        let vars = self.vars(spec, p, i, &d, &tools);
        if let Some((file, text)) = i.manifest {
            fs::write(dir.join(file), fill(text, &vars))
                .map_err(|e| io_note(spec, &format!("cannot write its {file}"), e))?;
        }
        let mut cmd = Command::new(installer_exe);
        cmd.args(i.args.iter().map(|a| fill(a, &vars)))
            // Run from the tool's directory, so no project's configuration applies.
            .current_dir(dir);
        for (k, v) in i.env {
            cmd.env(k, fill(v, &vars));
        }
        for k in i.unset {
            cmd.env_remove(k);
        }
        run(spec, installer.tool, cmd)?;
        let built = dir.join(fill(i.bin, &vars));
        let missing = || {
            let _ = fs::remove_dir_all(dir);
            Note::new(
                NoteKind::Setup,
                format!(
                    "{} installed {} {} but it has no `{}` executable; the checks that use it are skipped.",
                    installer.tool, p.name, spec.version, p.binary
                ),
            )
        };
        let exe = if i.launch.is_empty() {
            if !fsutil::is_executable(&built) {
                return Err(missing());
            }
            built
        } else {
            if !built.exists() {
                return Err(missing());
            }
            let inst = utf8(installer_exe)?;
            let bin = utf8(&built)?;
            let mut all = vars.clone();
            all.push(("installer", &inst));
            all.push(("bin", &bin));
            let words: Vec<String> = i.launch.iter().map(|w| sh_word(&fill(w, &all))).collect();
            let wrapper = format!("#!/bin/sh\nexec {} \"$@\"\n", words.join(" "));
            let exe = dir.join("bin").join(p.binary);
            fs::create_dir_all(dir.join("bin"))
                .and_then(|()| fs::write(&exe, wrapper))
                .and_then(|()| archive::set_executable(&exe))
                .map_err(|e| io_note(spec, "cannot write its launcher", e))?;
            exe
        };
        if !p.sha256.is_empty() {
            self.check_binary(spec, dir, &exe, installer.tool, p.sha256)?;
        }
        write_marker(spec, dir)
    }

    /// For a package that repackages an upstream binary: it must be that binary.
    fn check_binary(
        &self,
        spec: &Pin,
        dir: &Path,
        exe: &Path,
        by: &str,
        shas: &[(&str, &str)],
    ) -> Result<(), Note> {
        let platform = self.platform.ok_or_else(|| no_platform(spec, None))?;
        let keys = platform.lookup_keys();
        let Some(want) = keys
            .iter()
            .find_map(|k| shas.iter().find(|(p, _)| p == k).map(|(_, s)| *s))
        else {
            let _ = fs::remove_dir_all(dir);
            return Err(no_platform(spec, Some(platform)));
        };
        let got = http::sha256_file(exe).map_err(|e| io_note(spec, "cannot read it", e))?;
        if got != want {
            let _ = fs::remove_dir_all(dir);
            return Err(Note::new(
                NoteKind::Setup,
                format!(
                    "The {} {} binary {by} installed does not match the upstream release's sha256 {want} (got {got}), so it was removed. The checks that use it are skipped.",
                    spec.tool, spec.version
                ),
            ));
        }
        Ok(())
    }
}

impl Provisioner {
    /// The tool's executable when it is already installed. Never downloads: a couple of
    /// `stat` calls, safe on a hook's hot path.
    pub fn resolve(&self, tool: &str) -> Option<PathBuf> {
        let spec = self.spec(tool)?;
        let dir = self.dir(&spec)?;
        if self.complete(&spec, &dir) {
            self.exe(&spec, &dir)
        } else {
            None
        }
    }

    /// The tool's executable, installing it (and its package's installer first) if
    /// it is missing. May download: call it only where a person waits anyway (`forge
    /// apply`, session start in the background, `forge check`). A failure is a note for
    /// the person: the checks that need the tool are skipped, never failed.
    pub fn ensure(&self, tool: &str) -> Result<PathBuf, Note> {
        let spec = self.spec(tool).ok_or_else(|| unknown(tool))?;
        let dir = self.dir(&spec).ok_or_else(|| {
            Note::new(
                NoteKind::ForgeFailure,
                format!("Forge's tool table pins {tool} to an invalid version."),
            )
        })?;
        let exe = self.exe(&spec, &dir).ok_or_else(|| {
            needs(
                &spec,
                "an installer of its packages",
                "Forge's tool table has none",
            )
        })?;
        if self.complete(&spec, &dir) {
            return Ok(exe);
        }
        let parent = dir.parent().expect("tool dirs have a parent");
        let _lock = FileLock::acquire(&parent.join(format!(".{}.lock", spec.version)))
            .map_err(|e| io_note(&spec, "cannot lock its directory", e))?;
        // Another process may have installed it while we waited.
        if !self.complete(&spec, &dir) {
            self.install(&spec, &dir)?;
        }
        Ok(exe)
    }
}

fn run(spec: &Pin, by: &str, mut cmd: Command) -> Result<(), Note> {
    let out = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| {
            Note::new(
                NoteKind::ForgeFailure,
                format!(
                    "Could not run {by} to install {} {}: {e}.",
                    spec.tool, spec.version
                ),
            )
        })?;
    if out.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    let why = stderr
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("no error message");
    Err(Note::new(
        NoteKind::Environment,
        format!(
            "{by} could not install {} {} ({why}). The checks that use it are skipped until it is installed; `forge apply` tries again.",
            spec.tool, spec.version
        ),
    ))
}

fn write_marker(spec: &Pin, dir: &Path) -> Result<(), Note> {
    fs::write(
        dir.join(MARKER),
        format!("{} {}\n", spec.tool, spec.version),
    )
    .map_err(|e| io_note(spec, "cannot finish the install", e))
}

fn unknown(name: &str) -> Note {
    Note::new(
        NoteKind::ForgeFailure,
        format!("Forge has no pinned tool named {name}."),
    )
}

fn needs(spec: &Pin, what: &str, why: &str) -> Note {
    Note::new(
        NoteKind::ForgeFailure,
        format!("{} {} needs {what}: {why}.", spec.tool, spec.version),
    )
}

fn no_platform(spec: &Pin, platform: Option<Platform>) -> Note {
    let on = platform.map_or_else(|| "this platform".to_owned(), |p| p.to_string());
    Note::new(
        NoteKind::MissingTool,
        format!(
            "Forge has no pinned {} {} for {on}; the checks that use it are skipped.",
            spec.tool, spec.version
        ),
    )
}

fn io_note(spec: &Pin, what: &str, e: io::Error) -> Note {
    Note::new(
        NoteKind::ForgeFailure,
        format!(
            "Could not install {} {} into Forge's cache: {what} ({e}).",
            spec.tool, spec.version
        ),
    )
}

/// Forge's pinned tools from the cache, as forge-core's [`forge_core::tools::ToolResolver`]
/// answers them: what the checker and the engine ask. `pinned` never downloads; `ensure`
/// installs a missing tool only when `download` is set (`forge apply`, `forge check`, Stop).
#[derive(Debug)]
pub struct PinnedTools {
    pub provisioner: Provisioner,
    pub download: bool,
}

impl PinnedTools {
    pub fn new(provisioner: Provisioner, download: bool) -> PinnedTools {
        PinnedTools {
            provisioner,
            download,
        }
    }

    /// The tool of this Forge's table at `version`; another version is not Forge's pin.
    fn spec_at(&self, name: &str, version: &str) -> Result<Pin, String> {
        let spec = self
            .provisioner
            .spec(name)
            .ok_or_else(|| format!("Forge has no pinned tool named {name}"))?;
        if spec.version != version {
            return Err(format!(
                "{name} {version} is not this Forge's pin ({name} {})",
                spec.version
            ));
        }
        Ok(spec)
    }
}

impl forge_core::tools::ToolResolver for PinnedTools {
    fn pinned(&self, name: &str, version: &str) -> Result<forge_core::tools::ToolCmd, String> {
        let spec = self.spec_at(name, version)?;
        self.provisioner
            .resolve(spec.tool)
            .map(forge_core::tools::ToolCmd::exe)
            .ok_or_else(|| format!("{name} {version} is not installed in Forge's cache"))
    }

    fn ensure(&self, name: &str, version: &str) -> Result<forge_core::tools::ToolCmd, String> {
        if !self.download {
            return self.pinned(name, version);
        }
        let spec = self.spec_at(name, version)?;
        self.provisioner
            .ensure(spec.tool)
            .map(forge_core::tools::ToolCmd::exe)
            .map_err(|n| n.text)
    }
}
