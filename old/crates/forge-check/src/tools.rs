//! Where a tool is: the project's own install, the executable on PATH, or Forge's pinned
//! release. The question is forge-core's [`ToolResolver`]; [`LocalTools`] answers it from what
//! is on the machine, and asks a pinned-tools resolver (forge-tools' cache) first when it is
//! given one. Which tools a check names is forge-detect's ([`forge_detect::tools`]).

use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use forge_core::tools::{ToolCmd, ToolResolver};
use forge_packs::adapter::{Adapter, Adapters, Present, Runner};

/// The adapter of `name` when its tool is a package of `eco`'s environment (its `environment`).
fn environment_adapter(root: &Path, eco: &str, name: &str) -> Option<Arc<Adapter>> {
    Adapters::of(root)
        .get(name)
        .filter(|a| a.environment.as_ref().is_some_and(|e| *e == eco))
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

    /// `run` (a launcher's) with `tool`, its program found on PATH; `bin`: the executable the
    /// command stands for (by default the program's).
    fn launch(&self, run: &[String], tool: &str, bin: Option<PathBuf>) -> Option<ToolCmd> {
        let (program, args) = run.split_first()?;
        let program = self.on_path(program)?;
        let mut argv = vec![program.to_string_lossy().into_owned()];
        argv.extend(crate::environment::fill(args, &[("tool", tool)]));
        Some(ToolCmd {
            argv,
            bin: bin.unwrap_or(program),
        })
    }

    /// A tool of the project's environment of `eco` that the place does not have installed: the
    /// active environment's (its `variable`), else on `PATH` (by its adapter's `path_names`),
    /// else through a launcher of the ecosystem's package manager ([`LocalTools::through_manager`]).
    fn elsewhere(&self, root: &Path, cwd: &Path, eco: &str, name: &str) -> Option<ToolCmd> {
        let a = environment_adapter(root, eco, name)?;
        let env = crate::environment::data().environment(eco)?;
        if let Some(active) = env
            .variable
            .as_ref()
            .and_then(std::env::var_os)
            .filter(|v| !v.is_empty())
        {
            let exe = PathBuf::from(active).join(&env.bin).join(name);
            if is_exe(&exe) {
                return Some(ToolCmd::exe(exe));
            }
        }
        a.path_names()
            .into_iter()
            .find_map(|n| self.on_path(n))
            .map(ToolCmd::exe)
            .or_else(|| self.through_manager(root, cwd, eco, &a))
    }

    /// A tool the project declares (a dependency, optional or in a group, in a launcher's
    /// `declared` manifest, here or at the root) and its environment does not have, run as the
    /// place's package manager says (§16.3), by the ecosystem's launchers with a `manager`:
    /// uv's `uv run --frozen` where the project uses uv (its environment, its lock as it is: a
    /// check never rewrites uv.lock), `uv run --isolated` where its pyproject.toml names no
    /// package manager (no lock is written, so the project is not switched to uv). None for a
    /// tool it does not declare (the launcher could not run it; the adapter's fallback, Forge's
    /// own release, may), for another package manager, or without the launcher's program.
    fn through_manager(&self, root: &Path, cwd: &Path, eco: &str, a: &Adapter) -> Option<ToolCmd> {
        let data = crate::environment::data();
        let launchers: Vec<_> = data
            .launchers
            .iter()
            .filter(|l| l.ecosystem == eco && l.manager.is_some())
            .collect();
        if launchers.is_empty() {
            return None;
        }
        // a tool of the environment that is a package a project declares
        let package = a.environment_package()?;
        let names = forge_ecosystems::names(data.names(eco));
        let declares = |file: &str, dir: &Path| {
            std::fs::read_to_string(dir.join(file))
                .ok()
                .and_then(|t| forge_detect::deps::parse_manifest(file, &t))
                .is_some_and(|doc| {
                    forge_detect::deps::declared_with(data, file, &doc)
                        .keys()
                        .any(|k| names.normalise(k) == names.normalise(package))
                })
        };
        let dirs: Vec<&Path> = if cwd != root {
            vec![cwd, root]
        } else {
            vec![cwd]
        };
        let declared: Vec<_> = launchers
            .into_iter()
            .filter(|l| {
                l.declared
                    .as_deref()
                    .is_some_and(|f| dirs.iter().any(|d| declares(f, d)))
            })
            .collect();
        if declared.is_empty() {
            return None;
        }
        let facts = forge_detect::signals::facts_of(cwd, root, &[]);
        let manager = facts.get(data.manager_fact(eco)?)?;
        let l = declared
            .into_iter()
            .find(|l| l.manager.as_ref() == Some(manager))?;
        self.launch(&l.run, &a.tool, None)
    }
}

/// Whether `cmd` runs its tool through a package manager's launcher ([`LocalTools`]: `uv run`):
/// its executable is the launcher's, so the version cache, which goes by executable, does not
/// tell its tools apart.
pub fn launched(cmd: &ToolCmd) -> bool {
    crate::environment::data()
        .launchers
        .iter()
        .filter(|l| l.manager.is_some())
        .any(|l| {
            let Some((program, args)) = l.run.split_first() else {
                return false;
            };
            let fixed: Vec<&String> = args.iter().take_while(|w| !w.contains('{')).collect();
            cmd.bin.file_name().is_some_and(|n| n == program.as_str())
                && cmd.argv.len() > fixed.len()
                && cmd.argv[1..=fixed.len()].iter().eq(fixed.iter().copied())
        })
}

pub use forge_core::text::is_exe;

impl ToolResolver for LocalTools {
    /// The place's install of `name`, as the ecosystems' environments and launchers say
    /// (§16.3): where a launcher's lock is (bun.lock, uv.lock), its ecosystem's environment
    /// only, an installed tool run through the launcher's `run` (bun's `bun run --bun`); else
    /// each environment by rank (node_modules/.bin, then .venv/bin). In a workspace package, the
    /// install of each directory above it up to the root (hoisted by bun, npm, pnpm and Yarn;
    /// uv's .venv), unless the lock's launcher is `alone`. Then a tool of an environment the place lacks ([`LocalTools::elsewhere`]).
    fn project(&self, root: &Path, cwd: &Path, name: &str) -> Option<ToolCmd> {
        let data = crate::environment::data();
        let claim = data
            .launchers
            .iter()
            .find(|l| !l.lock.is_empty() && l.lock.iter().any(|f| cwd.join(f).is_file()));
        let envs: Vec<_> = data
            .environments()
            .into_iter()
            .filter(|(eco, _)| claim.is_none_or(|l| l.ecosystem == *eco))
            .collect();
        for (_, e) in &envs {
            let exe = cwd.join(e.bin_dir()).join(name);
            if !is_exe(&exe) {
                continue;
            }
            match claim.filter(|l| !l.run.is_empty()) {
                Some(l) => {
                    // a tool that needs Node's runtime (its adapter's `node`)
                    let node = !l.node_run.is_empty()
                        && crate::adapters::Adapters::of(root)
                            .get(name)
                            .is_some_and(|a| a.node);
                    let run = if node { &l.node_run } else { &l.run };
                    if let Some(cmd) = self.launch(run, name, Some(exe)) {
                        return Some(cmd);
                    }
                }
                None => return Some(ToolCmd::exe(exe)),
            }
        }
        // the install of a directory above, up to the root: a workspace's hoisted tools, in a
        // project below the repository's root (`clients/node_modules/.bin` for `clients/apps/web`)
        if cwd != root
            && !claim.is_some_and(|l| l.alone)
            && let Some(up) = cwd.parent().filter(|p| p.starts_with(root))
        {
            return self.project(root, up, name);
        }
        envs.iter()
            .find_map(|(eco, _)| self.elsewhere(root, cwd, eco, name))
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
        // without Forge's cache, a pinned tool an ecosystem distributes runs as the ecosystem's
        // `run_pinned` says (PyPI's: the machine's uvx, which may download: never with the
        // cache, whose own downloads are allowed only where the person waits); its package is the
        // built-in adapter's (a pin is the built-in adapter's, §17)
        if self.pinned.is_none()
            && let Some(a) = Adapter::builtin(name).filter(|a| a.runner == Runner::Pinned)
            && let Some(cmd) = crate::environment::data()
                .ecosystems
                .iter()
                .filter(|(_, e)| !e.run_pinned.is_empty())
                .find_map(|(eco, e)| {
                    let pkg = a.packages.get(eco)?;
                    let run = crate::environment::fill(
                        &e.run_pinned,
                        &[("package", pkg), ("version", version)],
                    );
                    self.launch(&run, name, None)
                })
        {
            return Ok(cmd);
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
        assert!(launched(&cmd));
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
        assert!(!launched(&cmd) && cmd.bin.ends_with(".venv/bin/pytest"));
    }

    #[test]
    fn installs_are_found_as_the_environments_and_launchers_say() {
        use std::os::unix::fs::PermissionsExt;
        let exe = |p: &Path| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "#!/bin/sh\n").unwrap();
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        let (_d, root, tools) = project_with(&[("package.json", "{}")], false);
        // node_modules/.bin before .venv/bin
        exe(&root.join("node_modules/.bin/tool"));
        exe(&root.join(".venv/bin/tool"));
        let cmd = tools.project(&root, &root, "tool").unwrap();
        assert!(cmd.bin.ends_with("node_modules/.bin/tool") && cmd.argv.len() == 1);
        // where bun's lock is: run by bun (the executable stays the tool's), and only
        // node_modules' (without bun: not run from there)
        std::fs::write(root.join("bun.lock"), "{}").unwrap();
        assert!(tools.project(&root, &root, "tool").is_none());
        exe(&root.join("bin/bun"));
        let cmd = tools.project(&root, &root, "tool").unwrap();
        assert_eq!(cmd.argv[1..].join(" "), "run --bun tool");
        assert!(cmd.bin.ends_with("node_modules/.bin/tool") && !launched(&cmd));
        // a tool that needs Node's runtime (its adapter's `node`): bun runs it without --bun
        exe(&root.join("node_modules/.bin/playwright"));
        let cmd = tools.project(&root, &root, "playwright").unwrap();
        assert_eq!(cmd.argv[1..].join(" "), "run playwright");
        std::fs::remove_file(root.join("node_modules/.bin/tool")).unwrap();
        assert!(tools.project(&root, &root, "tool").is_none());
        // a workspace package: the root's install; where uv's lock is, never the root's
        let pkg = root.join("packages/a");
        std::fs::create_dir_all(&pkg).unwrap();
        std::fs::remove_file(root.join("bun.lock")).unwrap();
        let cmd = tools.project(&root, &pkg, "tool").unwrap();
        assert!(cmd.bin.ends_with(".venv/bin/tool"));
        std::fs::write(pkg.join("uv.lock"), "").unwrap();
        assert!(tools.project(&root, &pkg, "tool").is_none());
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
        // Forge's pinned npm tools run on Forge's own Bun, installed with them: no bun on PATH
        assert_eq!(
            check_tools(root, &["forge_do lockfile-lint lint"]),
            ["lockfile-lint"]
        );
        assert_eq!(check_tools(root, &["forge_lock bun"]), ["bun"]);
        assert!(check_tools(root, &["forge_large_files 1048576"]).is_empty());
    }
}
