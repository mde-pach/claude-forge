//! Where a tool is: the project's own install, the executable on PATH, or Forge's pinned
//! release. The question is forge-core's [`ToolResolver`]; [`LocalTools`] answers it from what
//! is on the machine, and asks a pinned-tools resolver (forge-tools' cache) first when it is
//! given one. Which tools a check names is forge-detect's ([`forge_detect::tools`]).

use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use forge_core::tools::{ToolCmd, ToolResolver};
use forge_packs::adapter::{Adapter, Adapters, Present, Runner};

/// The ecosystem whose project environment (a virtualenv, uv) this resolver knows how to look
/// in. Its layout and runners are still the engine's: the checker-environments stage moves them
/// to the ecosystem data (spec/notes/engine-audit.md).
pub const PYTHON_ENV: &str = "pypi";

/// The adapter of a tool found in the project's Python environment (its `environment`).
fn python_adapter(root: &Path, name: &str) -> Option<std::sync::Arc<Adapter>> {
    Adapters::of(root)
        .get(name)
        .filter(|a| a.environment.as_ref().is_some_and(|e| *e == PYTHON_ENV))
}

/// Set (to `1`) for the builtins of a run that may download a missing pinned tool (Stop and
/// `forge check`); unset after an edit.
pub const ENV_DOWNLOAD: &str = "FORGE_TOOL_DOWNLOAD";

/// What is on this machine: the project's installs, PATH, and for Forge's pinned tools, the
/// pinned-tools resolver it was given (forge-tools' cache), else uvx for the ones PyPI
/// distributes. Downloads nothing itself; its pinned resolver may, when `download` is set.
#[derive(Clone, Default)]
pub struct LocalTools {
    /// PATH, when not the process's.
    pub path: Option<String>,
    /// Forge's pinned tools (forge-tools' cache).
    pub pinned: Option<Arc<dyn ToolResolver>>,
    /// A missing pinned tool may be installed (Stop, `forge check`, `forge apply`).
    pub download: bool,
}

impl std::fmt::Debug for LocalTools {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalTools")
            .field("path", &self.path)
            .field("pinned", &self.pinned.is_some())
            .field("download", &self.download)
            .finish()
    }
}

impl LocalTools {
    /// With Forge's pinned tools; `download`: a missing one may be installed.
    pub fn with_pinned(pinned: Arc<dyn ToolResolver>, download: bool) -> LocalTools {
        LocalTools {
            path: None,
            pinned: Some(pinned),
            download,
        }
    }

    fn path_var(&self) -> String {
        self.path
            .clone()
            .or_else(|| std::env::var("PATH").ok())
            .unwrap_or_default()
    }

    /// A tool of the project's Python environment: the active virtualenv's, else on `PATH` (by
    /// its adapter's `path_names`).
    fn python_tool(&self, root: &Path, name: &str) -> Option<ToolCmd> {
        let a = python_adapter(root, name)?;
        if let Some(venv) = std::env::var_os("VIRTUAL_ENV").filter(|v| !v.is_empty()) {
            let exe = PathBuf::from(venv).join("bin").join(name);
            if is_exe(&exe) {
                return Some(ToolCmd::exe(exe));
            }
        }
        a.path_names()
            .into_iter()
            .find_map(|n| self.on_path(n))
            .map(ToolCmd::exe)
    }
}

impl LocalTools {
    /// A Python tool the project declares (a dependency, optional or in a group) and its
    /// environment does not have, run through uv as the project's packaging says (§16):
    /// `uv run --frozen` where the project uses uv (its environment, its lock as it is: a check
    /// never rewrites uv.lock), `uv run --isolated` where its pyproject.toml names no package
    /// manager (a temporary environment with the project and its dev group: no lock is written,
    /// so the project is not switched to uv). None for a tool it does not declare (uv could not
    /// run it; the adapter's fallback, Forge's own release, may), for another package manager,
    /// or without uv.
    fn through_uv(&self, root: &Path, cwd: &Path, name: &str) -> Option<ToolCmd> {
        use forge_detect::deps::{declared, read_toml};
        // a tool of the Python environment that is a package a project declares
        let package = python_adapter(root, name)?
            .environment_package()?
            .to_string();
        let pyproject = read_toml(&cwd.join("pyproject.toml"));
        let root_pyproject = (cwd != root)
            .then(|| read_toml(&root.join("pyproject.toml")))
            .flatten();
        let declared = [&pyproject, &root_pyproject]
            .into_iter()
            .flatten()
            .any(|t| {
                let names = forge_packs::ecosystem::builtin().names(PYTHON_ENV);
                declared("pyproject.toml", t)
                    .keys()
                    .any(|k| names.normalise(k) == names.normalise(&package))
            });
        if !declared {
            return None;
        }
        let facts = forge_detect::signals::facts_of(cwd, root, &[]);
        let manager = forge_packs::ecosystem::builtin().manager_fact(PYTHON_ENV)?;
        let how = match facts.get(manager).map(String::as_str) {
            Some("uv") => "--frozen",
            Some("pyproject") => "--isolated",
            _ => return None,
        };
        let uv = self.on_path("uv")?;
        Some(ToolCmd {
            argv: vec![
                uv.to_string_lossy().into_owned(),
                "run".into(),
                "-q".into(),
                how.into(),
                name.into(),
            ],
            bin: uv,
        })
    }
}

/// Whether `cmd` runs its tool through `uv run` ([`LocalTools`]): its executable is uv, so the
/// version cache, which goes by executable, does not tell its tools apart.
pub fn through_uv(cmd: &ToolCmd) -> bool {
    cmd.argv.get(1).is_some_and(|w| w == "run") && cmd.bin.file_name().is_some_and(|n| n == "uv")
}

pub fn is_exe(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata()
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

impl ToolResolver for LocalTools {
    fn project(&self, root: &Path, cwd: &Path, name: &str) -> Option<ToolCmd> {
        let nm = cwd.join("node_modules/.bin").join(name);
        let venv = cwd.join(".venv/bin").join(name);
        let bun_repo = cwd.join("bun.lock").is_file() || cwd.join("bun.lockb").is_file();
        if bun_repo {
            if is_exe(&nm)
                && let Some(bun) = self.on_path("bun")
            {
                return Some(ToolCmd {
                    argv: vec![
                        bun.to_string_lossy().into_owned(),
                        "run".into(),
                        "--bun".into(),
                        name.into(),
                    ],
                    bin: nm,
                });
            }
        } else if cwd.join("uv.lock").is_file() {
            if is_exe(&venv) {
                return Some(ToolCmd::exe(venv));
            }
            return self
                .python_tool(root, name)
                .or_else(|| self.through_uv(root, cwd, name));
        } else if is_exe(&nm) {
            return Some(ToolCmd::exe(nm));
        } else if is_exe(&venv) {
            return Some(ToolCmd::exe(venv));
        }
        // in a workspace package: the root's install (hoisted by bun, npm and Yarn; uv's .venv)
        if cwd != root {
            return self.project(root, root, name);
        }
        if bun_repo {
            None
        } else {
            self.python_tool(root, name)
                .or_else(|| self.through_uv(root, cwd, name))
        }
    }

    fn on_path(&self, name: &str) -> Option<PathBuf> {
        if name.contains('/') {
            let p = PathBuf::from(name);
            return is_exe(&p).then_some(p);
        }
        self.path_var()
            .split(':')
            .filter(|d| !d.is_empty())
            .map(|d| Path::new(d).join(name))
            .find(|p| is_exe(p))
    }

    fn pinned(&self, name: &str, version: &str) -> Result<ToolCmd, String> {
        let mut why = None;
        if let Some(p) = &self.pinned {
            let r = if self.download {
                p.ensure(name, version)
            } else {
                p.pinned(name, version)
            };
            match r {
                Ok(c) => return Ok(c),
                Err(e) => why = Some(e),
            }
        }
        // without Forge's cache, the machine's uvx (which may download: never with the cache,
        // whose own downloads are allowed only where the person waits)
        // a pinned tool PyPI distributes (its built-in adapter's `pypi`: a pin is the built-in
        // adapter's, §17)
        if self.pinned.is_none()
            && let Some(pkg) = Adapter::builtin(name)
                .filter(|a| a.runner == Runner::Pinned)
                .and_then(|a| a.packages.get(PYTHON_ENV).cloned())
            && let Some(uvx) = self.on_path("uvx")
        {
            return Ok(ToolCmd {
                argv: vec![
                    uvx.to_string_lossy().into_owned(),
                    "-q".into(),
                    "--from".into(),
                    format!("{pkg}=={version}"),
                    name.to_string(),
                ],
                bin: uvx,
            });
        }
        let why = why.unwrap_or_else(|| format!("{name} {version} is not installed"));
        // a machine's copy stands for Forge's pin only when it is that very release: another one
        // may not know what Forge's rules ask of it (ruff 0.9.3 rejects the codes 0.17 has), and
        // whatever it reported would be put down to the pinned release
        match self.on_path(name) {
            Some(p) => match crate::adapters::exe_version(name, &p) {
                Some(found) if found == version => Ok(ToolCmd::exe(p)),
                found => Err(format!(
                    "{why}; the {name} on PATH ({}) is {}, not Forge's {version}",
                    p.display(),
                    found
                        .as_deref()
                        .unwrap_or("of a version that could not be read")
                )),
            },
            None => Err(why),
        }
    }

    fn ensure(&self, name: &str, version: &str) -> Result<ToolCmd, String> {
        LocalTools {
            download: true,
            ..self.clone()
        }
        .pinned(name, version)
    }
}

/// Whether a check's tool is here (`forge_has_tool`), as its adapter says: a pinned one through
/// the pinned-tools resolver; one on `PATH` (its pick's: the project's Terraform CLI, kustomize
/// or kubectl), and with a range covering its version where the adapter says an older release
/// is another tool (Yarn 1); a project tool as the project installs it, or Forge's fallback
/// release.
pub fn has_tool(tools: &dyn ToolResolver, root: &Path, cwd: &Path, name: &str) -> bool {
    let Some(a) = Adapters::of(root).get(name) else {
        return tools.project(root, cwd, name).is_some();
    };
    if let Some(pin) = &a.pinned {
        return tools.pinned(name, pin).is_ok();
    }
    match a.runner {
        Runner::Path => {
            let picked = crate::adapters::picked(name, root, tools);
            let Some(bin) = tools.on_path(&picked) else {
                return false;
            };
            a.present == Present::Found
                || crate::adapters::ask_version(&ToolCmd::exe(bin), a.version_args())
                    .is_some_and(|v| a.covers(&v))
        }
        Runner::Pinned => tools.pinned(name, &a.verified).is_ok(),
        Runner::Project => match crate::adapters::fallback_pin(&a, cwd, root) {
            Some(v) => tools.pinned(name, v).is_ok(),
            None => {
                tools.project(root, cwd, name).is_some()
                    || a.fallback
                        .as_ref()
                        .is_some_and(|v| tools.pinned(name, v).is_ok())
            }
        },
    }
}

/// How a missing tool is named to the person (`forge_tool_label`): its adapter's `label`, else
/// its pick's choice.
pub fn tool_label(root: &Path, name: &str) -> String {
    let a = Adapters::of(root).get(name);
    match a.as_ref().and_then(|a| a.label.clone()) {
        Some(l) => l,
        None if a.as_ref().is_some_and(|a| !a.pick.is_empty()) => {
            crate::adapters::picked(name, root, &LocalTools::default())
        }
        None => name.to_string(),
    }
}

/// The tools a check target runs (forge-detect's `check_tools`), by the adapters of `root`.
pub fn check_tools(root: &Path, commands: &[&str]) -> Vec<String> {
    forge_detect::tools::tools_of_commands(&Adapters::of(root), commands)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project with `files`, and a PATH holding only a fake `uv` (or nothing).
    fn project_with(files: &[(&str, &str)], uv: bool) -> (tempfile::TempDir, PathBuf, LocalTools) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        for (f, text) in files {
            std::fs::write(root.join(f), text).unwrap();
        }
        let bin = root.join("bin");
        std::fs::create_dir(&bin).unwrap();
        if uv {
            use std::os::unix::fs::PermissionsExt;
            std::fs::write(bin.join("uv"), "#!/bin/sh\n").unwrap();
            std::fs::set_permissions(bin.join("uv"), std::fs::Permissions::from_mode(0o755))
                .unwrap();
        }
        let tools = LocalTools {
            path: Some(bin.display().to_string()),
            ..LocalTools::default()
        };
        (dir, root, tools)
    }

    const PYPROJECT: &str =
        "[project]\nname = \"x\"\nversion = \"0\"\n\n[dependency-groups]\ndev = [\"pytest>=8\"]\n";

    #[test]
    fn a_python_tool_not_installed_runs_through_uv_as_the_project_packaging_says() {
        let words = |cmd: Option<ToolCmd>| cmd.map(|c| c.argv[1..].join(" "));
        // uv is set up: the project's environment, its lock as it is
        let (_d, root, tools) =
            project_with(&[("pyproject.toml", PYPROJECT), ("uv.lock", "")], true);
        assert_eq!(
            words(tools.project(&root, &root, "pytest")).as_deref(),
            Some("run -q --frozen pytest")
        );
        // a pyproject.toml naming no tool: a temporary environment, no lock written
        let (_d, root, tools) = project_with(&[("pyproject.toml", PYPROJECT)], true);
        let cmd = tools.project(&root, &root, "pytest").unwrap();
        assert_eq!(cmd.argv[1..].join(" "), "run -q --isolated pytest");
        assert!(through_uv(&cmd));
        // python itself is never run through uv, nor a tool the project does not declare (the
        // adapter's fallback, Forge's own release, runs it)
        assert_eq!(words(tools.project(&root, &root, "python")), None);
        assert_eq!(words(tools.project(&root, &root, "ruff")), None);
        // another package manager, or no uv: not run
        let (_d, root, tools) =
            project_with(&[("pyproject.toml", PYPROJECT), ("poetry.lock", "")], true);
        assert_eq!(words(tools.project(&root, &root, "pytest")), None);
        let (_d, root, tools) = project_with(&[("pyproject.toml", PYPROJECT)], false);
        assert_eq!(words(tools.project(&root, &root, "pytest")), None);
        // installed in the project's environment: that one
        let (_d, root, tools) = project_with(&[("pyproject.toml", PYPROJECT)], true);
        std::fs::create_dir_all(root.join(".venv/bin")).unwrap();
        std::fs::copy(root.join("bin/uv"), root.join(".venv/bin/pytest")).unwrap();
        let cmd = tools.project(&root, &root, "pytest").unwrap();
        assert!(!through_uv(&cmd) && cmd.bin.ends_with(".venv/bin/pytest"));
    }

    /// A fake `ruff` on a PATH of its own that says `version`.
    fn path_ruff(version: &str) -> (tempfile::TempDir, LocalTools) {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("ruff");
        std::fs::write(&f, format!("#!/bin/sh\necho 'ruff {version}'\n")).unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
        let tools = LocalTools {
            path: Some(d.path().display().to_string()),
            ..Default::default()
        };
        (d, tools)
    }

    #[test]
    fn a_copy_on_path_stands_for_the_pin_only_when_it_is_that_release() {
        let (_d, same) = path_ruff("0.17.1");
        assert!(same.pinned("ruff", "0.17.1").is_ok());
        let (d, older) = path_ruff("0.9.3");
        let err = older.pinned("ruff", "0.17.1").unwrap_err();
        assert!(err.starts_with("ruff 0.17.1 is not installed"), "{err}");
        assert!(
            err.contains(&format!(
                "the ruff on PATH ({}) is 0.9.3",
                d.path().join("ruff").display()
            )),
            "{err}"
        );
    }

    #[test]
    fn tools_of_commands() {
        let root = Path::new("/nonexistent");
        assert_eq!(check_tools(root, &["forge_do ruff lint {files}"]), ["ruff"]);
        assert_eq!(
            check_tools(root, &["echo 'the pnpm field'; forge_do pnpm lock-check"]),
            ["pnpm"]
        );
        assert_eq!(
            check_tools(root, &["forge_do sqlfluff lint {files}"]),
            ["sqlfluff"]
        );
        // Forge's pinned npm tools run through bun (its run_by)
        assert_eq!(
            check_tools(root, &["forge_do lockfile-lint lint"]),
            ["lockfile-lint", "bun"]
        );
        assert!(check_tools(root, &["forge_large_files 1048576"]).is_empty());
    }
}
