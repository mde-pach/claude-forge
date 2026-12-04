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
    /// The workspace packages (relative to the root) the package is looked for in when the
    /// root has none (a project below the repository's root: `clients/apps/web`).
    #[serde(default)]
    pub package_dirs: Vec<String>,
    /// What the pack's code configured it with ([`Code::configure`]).
    #[serde(default)]
    pub settings: Value,
}

/// An ecosystem's installed package: `<dir>/<name>/<manifest>`, its version at the key
/// `version` of the manifest (JSON), its own name at the key `name` (empty: not read).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageLayout {
    pub dir: String,
    pub manifest: String,
    pub version: String,
    #[serde(default)]
    pub name: String,
}

/// The project's installed package a server runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    pub dir: PathBuf,
    pub version: String,
    pub major: u32,
}

/// The package `name` installed as `layout` says, from `root` up (as Node resolves it).
///
/// A package is the one whose manifest names it. A dependency can install another package
/// under the name and the package itself under an alias: TypeScript 7's migration installs
/// `typescript` as an alias of `@typescript/typescript6` (the 6.x API, no server) and the
/// compiler as `"@typescript/native": "npm:typescript@7"`. In each directory, the folder `name`
/// is taken when its manifest names it; otherwise another folder there whose manifest does
/// (`<dir>/<x>`, `<dir>/@<scope>/<x>`); otherwise the folder `name` as it is.
pub fn find_package(root: &Path, name: &str, layout: &PackageLayout) -> Option<Package> {
    root.ancestors().find_map(|d| package_in(d, name, layout))
}

/// The package `name` installed in `dir`'s environment (`<dir>/<layout.dir>`), as
/// [`find_package`] tells it from an alias, without looking further up.
pub fn package_in(dir: &Path, name: &str, layout: &PackageLayout) -> Option<Package> {
    let modules = dir.join(&layout.dir);
    let found = match manifest(&modules.join(name), layout) {
        Some((pkg, v)) if layout.name.is_empty() || key(&v, &layout.name) == name => (pkg, v),
        Some(folder) => aliased(&modules, name, layout).unwrap_or(folder),
        // installed only under an alias
        None if !layout.name.is_empty() && modules.is_dir() => aliased(&modules, name, layout)?,
        None => return None,
    };
    Some(package(found, layout))
}

fn key<'v>(v: &'v Value, path: &str) -> &'v str {
    path.split('.')
        .try_fold(v, |v, k| v.get(k))
        .and_then(Value::as_str)
        .unwrap_or("")
}

fn manifest(pkg: &Path, layout: &PackageLayout) -> Option<(PathBuf, Value)> {
    let text = crate::text::read_text(&pkg.join(&layout.manifest))?;
    Some((
        pkg.to_path_buf(),
        serde_json::from_str(&text).unwrap_or(Value::Null),
    ))
}

/// The folder of `modules` (or of one of its `@scope` folders) whose manifest names `name`.
fn aliased(modules: &Path, name: &str, layout: &PackageLayout) -> Option<(PathBuf, Value)> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for e in std::fs::read_dir(modules).ok()?.flatten() {
        let p = e.path();
        match e.file_name().to_str() {
            Some(n) if n.starts_with('@') => {
                if let Ok(r) = std::fs::read_dir(&p) {
                    dirs.extend(r.flatten().map(|e| e.path()));
                }
            }
            Some(n) if !n.starts_with('.') => dirs.push(p),
            _ => {}
        }
    }
    dirs.sort();
    dirs.into_iter()
        .filter_map(|p| manifest(&p, layout))
        .find(|(_, v)| key(v, &layout.name) == name)
}

fn package((pkg, v): (PathBuf, Value), layout: &PackageLayout) -> Package {
    let version = key(&v, &layout.version).to_owned();
    let major = forge_packs::version::major(&version).unwrap_or(0);
    Package {
        dir: std::fs::canonicalize(&pkg).unwrap_or(pkg),
        version,
        major,
    }
}

/// The package `name` installed in the workspace packages `dirs` of `root`: the newest version.
pub fn in_packages(
    root: &Path,
    dirs: &[String],
    name: &str,
    layout: &PackageLayout,
) -> Option<Package> {
    dirs.iter()
        .filter_map(|d| find_package(&root.join(d), name, layout))
        .max_by(|a, b| forge_packs::version::compare(&a.version, &b.version))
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
                .or_else(|| in_packages(root, &cfg.package_dirs, &p.name, layout))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> PackageLayout {
        PackageLayout {
            dir: "node_modules".into(),
            manifest: "package.json".into(),
            version: "version".into(),
            name: "name".into(),
        }
    }

    fn put(root: &Path, folder: &str, name: &str, version: &str) {
        let d = root.join("node_modules").join(folder);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("package.json"),
            format!(r#"{{"name": "{name}", "version": "{version}"}}"#),
        )
        .unwrap();
    }

    #[test]
    fn a_package_is_the_one_its_manifest_names() {
        let t = tempfile::tempdir().unwrap();
        let app = t.path().join("apps/web");
        std::fs::create_dir_all(&app).unwrap();
        // TypeScript 7's migration: `typescript` is the 6.x API, the compiler an alias
        put(&app, "typescript", "@typescript/typescript6", "6.0.2");
        put(&app, "@typescript/native", "typescript", "7.0.2");
        put(&app, "react", "react", "19.0.0");
        let p = find_package(&app, "typescript", &layout()).unwrap();
        assert_eq!((p.version.as_str(), p.major), ("7.0.2", 7));
        assert!(
            p.dir.ends_with("node_modules/@typescript/native"),
            "{:?}",
            p.dir
        );

        // the folder itself when its manifest names it
        put(&app, "typescript", "typescript", "5.9.3");
        assert_eq!(
            find_package(&app, "typescript", &layout()).unwrap().version,
            "5.9.3"
        );

        // an aliased folder and no package of the name: the folder as it is
        put(&app, "typescript", "@typescript/typescript6", "6.0.2");
        std::fs::remove_dir_all(app.join("node_modules/@typescript")).unwrap();
        assert_eq!(
            find_package(&app, "typescript", &layout()).unwrap().version,
            "6.0.2"
        );

        // from the root up, as Node resolves it; a layout that reads no name takes the folder
        put(t.path(), "typescript", "typescript", "5.8.0");
        std::fs::remove_dir_all(app.join("node_modules")).unwrap();
        assert_eq!(
            find_package(&app, "typescript", &layout()).unwrap().version,
            "5.8.0"
        );
        let unnamed = PackageLayout {
            name: String::new(),
            ..layout()
        };
        assert_eq!(
            find_package(t.path(), "typescript", &unnamed)
                .unwrap()
                .major,
            5
        );
    }

    #[test]
    fn a_package_only_in_workspace_packages_is_the_newest_there() {
        let t = tempfile::tempdir().unwrap();
        put(
            &t.path().join("clients/apps/web"),
            "@typescript/native",
            "typescript",
            "7.0.2",
        );
        put(
            &t.path().join("clients/packages/ui"),
            "typescript",
            "typescript",
            "5.9.3",
        );
        assert!(find_package(t.path(), "typescript", &layout()).is_none());
        let dirs = [
            "clients/packages/ui".to_string(),
            "clients/apps/web".to_string(),
        ];
        let p = in_packages(t.path(), &dirs, "typescript", &layout()).unwrap();
        assert_eq!(p.version, "7.0.2");
        assert!(in_packages(t.path(), &[], "typescript", &layout()).is_none());
    }
}
