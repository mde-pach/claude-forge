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

/// The version of package `name` installed in `dir`'s environment of `eco`, as its manifest
/// says (the ecosystem's `installed`: `node_modules/<name>/package.json`'s `version`).
pub fn installed_version(dir: &Path, eco: &str, name: &str) -> Option<String> {
    let d = data();
    let (env, inst) = (d.environment(eco)?, d.installed(eco)?);
    let text = std::fs::read_to_string(dir.join(&env.dir).join(name).join(&inst.manifest)).ok()?;
    let doc = forge_detect::deps::parse_format_as(inst.format, &text, true).ok()?;
    forge_detect::roles::navigate(&doc, &inst.version)?
        .as_str()
        .map(str::to_owned)
}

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
    // `lib/python{version}/site-packages`: the directory, the entries' prefix, what follows
    let (before, after) = rt
        .packages
        .split_once("{version}")
        .unwrap_or((rt.packages.as_str(), ""));
    let (parent, start) = before.rsplit_once('/').unwrap_or(("", before));
    let after = after.trim_start_matches('/');
    let mut packages = Vec::new();
    let mut version = rt.version.clone();
    if let Ok(rd) = std::fs::read_dir(prefix.join(parent)) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if let Some(v) = name.strip_prefix(start) {
                let dir = e.path().join(after);
                if dir.is_dir() {
                    packages.push(dir);
                    version = v.to_string();
                }
            }
        }
    }
    Some(Interpreter {
        exe,
        prefix,
        packages,
        version,
    })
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
