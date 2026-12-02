//! The projects' environments, as the ecosystem data declares them (§5.3, §16.3): where a
//! place's installed tools are, an interpreter's prefix and packages, an installed package's
//! version. Which directories, variables, files and launchers is the data's
//! (`ecosystems.<id>.environment`, `launchers:`); this is the machinery.

use std::path::{Path, PathBuf};

use forge_packs::ecosystem::{Data, Environment};

/// The built-in ecosystem data (detection's, §5.3).
pub fn data() -> &'static Data {
    forge_packs::ecosystem::builtin()
}

/// `run` with its placeholders filled (`{tool}`, `{package}`, `{version}`).
pub fn fill(run: &[String], vars: &[(&str, &str)]) -> Vec<String> {
    run.iter()
        .map(|w| {
            vars.iter()
                .fold(w.clone(), |w, (k, v)| w.replace(&format!("{{{k}}}"), v))
        })
        .collect()
}

pub use forge_detect::deps::installed_version;

/// An environment's interpreter, found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interpreter {
    pub exe: PathBuf,
    /// The environment's directory.
    pub prefix: PathBuf,
    /// Where its installed packages are.
    pub packages: Vec<PathBuf>,
    /// Its version, as the packages' directory names it (else the runtime's default).
    pub version: String,
}

/// The interpreter of the project's environment of `eco`: the active one (its `variable`)
/// when it has the interpreter, else the root's (`dir`).
pub fn interpreter(root: &Path, eco: &str) -> Option<Interpreter> {
    let env = data().environment(eco)?;
    let rt = env.runtime.as_ref()?;
    let exe_of = |prefix: &Path| prefix.join(&env.bin).join(&rt.exe);
    let prefix = env
        .variable
        .as_ref()
        .and_then(std::env::var_os)
        .map(PathBuf::from)
        .filter(|p| exe_of(p).exists())
        .unwrap_or_else(|| root.join(&env.dir));
    let exe = exe_of(&prefix);
    if !exe.exists() {
        return None;
    }
    let (packages, version) = packages_of(&prefix, rt);
    let version = version.unwrap_or_else(|| rt.version.clone());
    Some(Interpreter {
        exe,
        prefix,
        packages,
        version,
    })
}

/// The package directories below an environment's `prefix` (its runtime's `packages`:
/// `lib/python{version}/site-packages`), and the last one's version.
fn packages_of(
    prefix: &Path,
    rt: &forge_packs::ecosystem::Runtime,
) -> (Vec<PathBuf>, Option<String>) {
    // the directory, the entries' prefix, what follows
    let (before, after) = rt
        .packages
        .split_once("{version}")
        .unwrap_or((rt.packages.as_str(), ""));
    let (parent, start) = before.rsplit_once('/').unwrap_or(("", before));
    let after = after.trim_start_matches('/');
    let mut packages = Vec::new();
    let mut version = None;
    if let Ok(rd) = std::fs::read_dir(prefix.join(parent)) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if let Some(v) = name.strip_prefix(start) {
                let dir = e.path().join(after);
                if dir.is_dir() {
                    packages.push(dir);
                    version = Some(v.to_string());
                }
            }
        }
    }
    (packages, version)
}

/// The package directories of the project's environments of `eco` (§10.4): the active one's
/// (its `variable`) and the root's (`dir`), whether or not they hold an interpreter.
pub fn package_dirs(root: &Path, eco: &str) -> Vec<PathBuf> {
    let Some(env) = data().environment(eco) else {
        return Vec::new();
    };
    let Some(rt) = env.runtime.as_ref() else {
        return Vec::new();
    };
    let mut prefixes: Vec<PathBuf> = Vec::new();
    if let Some(v) = env
        .variable
        .as_ref()
        .and_then(std::env::var_os)
        .filter(|v| !v.is_empty())
    {
        prefixes.push(PathBuf::from(v));
    }
    prefixes.push(root.join(&env.dir));
    prefixes.iter().flat_map(|p| packages_of(p, rt).0).collect()
}

/// The environment `dir` (a directory of the repository, `name` its last segment) is, if any:
/// one holding an environment's marker, else one named as an environment without a marker.
pub fn environment_at<'a>(dir: &Path, name: &str) -> Option<(&'a str, &'a Environment)> {
    if !dir.is_dir() {
        return None;
    }
    let envs = data().environments();
    envs.iter()
        .find(|(_, e)| e.marker.as_ref().is_some_and(|m| dir.join(m).is_file()))
        .or_else(|| {
            envs.iter()
                .find(|(_, e)| e.marker.is_none() && e.dir == name)
        })
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_installed_version_and_an_interpreter() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        std::fs::create_dir_all(root.join("node_modules/@a/b")).unwrap();
        std::fs::write(
            root.join("node_modules/@a/b/package.json"),
            r#"{"name": "@a/b", "version": "1.2.3"}"#,
        )
        .unwrap();
        assert_eq!(
            installed_version(root, "npm", "@a/b").as_deref(),
            Some("1.2.3")
        );
        assert_eq!(installed_version(root, "npm", "c"), None);
        std::fs::create_dir_all(root.join(".venv/bin")).unwrap();
        std::fs::write(root.join(".venv/bin/python"), "").unwrap();
        std::fs::create_dir_all(root.join(".venv/lib/python3.13/site-packages")).unwrap();
        // (an active environment with its interpreter would be the one)
        if std::env::var_os("VIRTUAL_ENV").is_none() {
            let i = interpreter(root, "pypi").unwrap();
            assert_eq!(i.prefix, root.join(".venv"));
            assert_eq!(i.version, "3.13");
            assert_eq!(
                i.packages,
                [root.join(".venv/lib/python3.13/site-packages")]
            );
        }
        assert_eq!(interpreter(root, "npm"), None);
        std::fs::write(root.join(".venv/pyvenv.cfg"), "").unwrap();
        std::fs::create_dir_all(root.join("env")).unwrap();
        std::fs::rename(root.join(".venv"), root.join("env/x")).unwrap();
        assert_eq!(
            environment_at(&root.join("env/x"), "x").map(|(e, _)| e),
            Some("pypi")
        );
        assert_eq!(
            environment_at(&root.join("node_modules"), "node_modules").map(|(e, _)| e),
            Some("npm")
        );
        assert!(environment_at(&root.join("env"), "env").is_none());
    }

    #[test]
    fn placeholders() {
        assert_eq!(
            fill(
                &["uvx".into(), "{package}=={version}".into(), "{tool}".into()],
                &[("package", "ruff"), ("version", "0.1"), ("tool", "ruff")]
            ),
            ["uvx", "ruff==0.1", "ruff"]
        );
    }
}
