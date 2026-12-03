//! The engine's side of a language's types server (§15): what the daemon keeps of each one (a
//! [`ServerConfig`]: its adapter's `types_engine` section and what the checker resolved of it),
//! how it picks the server and its command from the section, and the narrow interface a pack's
//! code implements ([`TypesServer`], [`Code`]): the questions themselves (an expression's type,
//! a name's declaration, a deprecated use), the diagnostics, and whatever its server's protocol
//! needs beyond LSP. The daemon knows no language: it holds one slot per engine name.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use forge_packs::types_engine::{Run, TypesEngine, TypesServer as ServerDecl};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::DiagFile;
use crate::diag::{Diagnostic, FileDiagnostics};
use crate::spec::{Match, Verdict};

/// One engine of the daemon: its section, and what the checker resolved for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerConfig {
    /// The adapter's `types_engine` section.
    pub section: TypesEngine,
    /// Forge's pinned copy of the adapter's tool: its path, or a launcher and its arguments
    /// (`["uvx", "-q", "--from", "ty==0.0.86", "ty"]`), for a server that runs it (`pinned`).
    #[serde(default)]
    pub command: Vec<String>,
    /// The first of the section's `runtimes` on the PATH.
    #[serde(default)]
    pub runtime: Option<PathBuf>,
    /// Where the section's `package` is installed, as its ecosystem says.
    #[serde(default)]
    pub package: Option<PackageLayout>,
    /// What the pack's code configured it with ([`Code::configure`]).
    #[serde(default)]
    pub settings: Value,
}

/// An ecosystem's installed package: `<dir>/<name>/<manifest>`, its version at the key
/// `version` of the manifest (JSON).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageLayout {
    pub dir: String,
    pub manifest: String,
    pub version: String,
}

/// The project's installed package a server runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    pub dir: PathBuf,
    pub version: String,
    pub major: u32,
}

/// The package `name` installed as `layout` says, from `root` up (as Node resolves it).
pub fn find_package(root: &Path, name: &str, layout: &PackageLayout) -> Option<Package> {
    for d in root.ancestors() {
        let pkg = d.join(&layout.dir).join(name);
        let Some(text) = crate::text::read_text(&pkg.join(&layout.manifest)) else {
            continue;
        };
        let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        let version = layout
            .version
            .split('.')
            .try_fold(&v, |v, k| v.get(k))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let major = forge_packs::version::major(&version).unwrap_or(0);
        return Some(Package {
            dir: std::fs::canonicalize(&pkg).unwrap_or(pkg),
            version,
            major,
        });
    }
    None
}

/// The server of `cfg` to run in `root`: the first whose `version` holds for the project's
/// package, its command line, and the package. Err: why none can run.
pub fn choose<'a>(
    root: &Path,
    cfg: &'a ServerConfig,
) -> Result<(&'a ServerDecl, Vec<String>, Option<Package>), String> {
    let s = &cfg.section;
    let package = match (&s.package, &cfg.package) {
        (Some(p), Some(layout)) => Some(
            find_package(root, &p.name, layout)
                .ok_or_else(|| p.absent.replace("{name}", &p.name))?,
        ),
        (Some(p), None) => return Err(p.absent.replace("{name}", &p.name)),
        _ => None,
    };
    let server = s
        .servers
        .iter()
        .find(|d| match (&d.version, &package) {
            (Some(v), Some(p)) => v.holds(p.major),
            (Some(_), None) => false,
            (None, _) => true,
        })
        .ok_or_else(|| format!("{} has no server for this project", s.server))?;
    let version = package.as_ref().map_or("", |p| p.version.as_str());
    for run in &server.run {
        let program: Option<Vec<String>> = match run {
            Run::Pinned(_) => (!cfg.command.is_empty()).then(|| cfg.command.clone()),
            Run::Native {
                native,
                platforms,
                arches,
            } => package.as_ref().and_then(|p| {
                let modules = cfg.package.as_ref().map_or("", |l| l.dir.as_str());
                let os = std::env::consts::OS;
                let arch = std::env::consts::ARCH;
                let rel = forge_core::template::fill_with(
                    native,
                    &[
                        ("platform", platforms.get(os).map_or(os, String::as_str)),
                        ("arch", arches.get(arch).map_or(arch, String::as_str)),
                    ],
                );
                p.dir
                    .ancestors()
                    .map(|d| d.join(modules).join(&rel))
                    .chain(std::iter::once(p.dir.join(modules).join(&rel)))
                    .find(|x| x.is_file())
                    .map(|x| vec![x.to_string_lossy().into_owned()])
            }),
            Run::Script { script } => match (&cfg.runtime, &package) {
                (Some(rt), Some(p)) => Some(vec![
                    rt.to_string_lossy().into_owned(),
                    p.dir.join(script).to_string_lossy().into_owned(),
                ]),
                _ => None,
            },
        };
        if let Some(mut argv) = program {
            argv.extend(server.args.iter().cloned());
            return Ok((server, argv, package));
        }
    }
    Err(match &server.missing {
        Some(m) => m.replace("{version}", version),
        None => format!("no {} command configured", s.server),
    })
}

/// A types server as the daemon asks it (the pack's code): it answers with the server's types,
/// in the engine's terms.
pub trait TypesServer: Send {
    /// The server's name and version (`ty 0.0.86`, `tsserver 5.9.3`).
    fn name(&self) -> String;
    fn alive(&self) -> bool;
    fn stop(&mut self);
    /// A file changed on disk.
    fn changed(&mut self, path: &Path);
    /// The verdict of each match of rules with `where` (§15.1).
    fn answer(&mut self, matches: &[Match]) -> Result<Vec<Verdict>, String>;
    /// Each file's diagnostics now and with its base text.
    fn diagnose(&mut self, files: &[DiagFile]) -> Result<Vec<FileDiagnostics>, String>;
    /// A change's typecheck through the server (§15.8); Err: the check stage decides.
    fn check_change(&mut self, files: &[DiagFile]) -> Result<Vec<Diagnostic>, String>;
    /// Files to load in the background once started (the section's `preload`).
    fn preload_files(&self) -> Vec<PathBuf> {
        Vec::new()
    }
    /// Loads the project of `file`.
    fn warm(&mut self, _file: &Path) {}
}

/// Starts a server: the repository root, its configuration, where it logs.
pub type Start = fn(&Path, &ServerConfig, &Option<PathBuf>) -> Result<Box<dyn TypesServer>, String>;

/// What the checker gives a pack's code to configure its server with.
#[derive(Debug, Clone, Copy)]
pub struct Context<'a> {
    pub root: &'a Path,
    pub section: &'a TypesEngine,
    /// Forge's pinned tool's command, and its executable when it is one.
    pub command: &'a [String],
    pub exe: Option<&'a Path>,
    /// The project's environment of the language's ecosystem (§5.3), when it has an interpreter.
    pub environment: Option<&'a Environment>,
    /// The packages the active rules' `where` conditions name.
    pub asked: &'a BTreeSet<String>,
    /// The adapter's own configuration lines for the active rules (`own_config`), where the
    /// project does not configure the tool itself.
    pub rules: &'a [String],
}

/// A project's environment: its interpreter, prefix, package directories and version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Environment {
    pub exe: PathBuf,
    pub prefix: PathBuf,
    pub packages: Vec<PathBuf>,
    pub version: String,
}

/// What a pack's code configured: its server's settings, and what it could not set up (notes).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Configured {
    pub settings: Value,
    pub failures: Vec<String>,
}

/// A pack's types code: how its server starts, and what it is configured with.
#[derive(Debug, Clone, Copy)]
pub struct Code {
    pub start: Start,
    pub configure: Option<fn(&Context<'_>) -> Configured>,
}
