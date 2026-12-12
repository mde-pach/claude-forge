//! Python projects installed by a real uv: the one Forge pins (`packs/python/uv/tools/uv.yaml`'s `provision`),
//! Forge's cached copy when a test already had Forge download it, else the harness's own, unpacked once from the
//! release mirror and checked against the pin's sha256. Its Pythons and packages come through the mirror
//! ([`crate::http::package_mirrors`]); its Pythons and download cache are shared by every test.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use crate::files::sha256_hex;
use crate::paths;
use crate::project::Project;
use crate::run::Forge;

/// This machine's asset key in a tool file's `provision.release.assets`.
fn asset_key() -> String {
    let os = if std::env::consts::OS == "macos" { "Darwin" } else { "Linux" };
    let arch = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "arm64",
        (_, "aarch64") => "aarch64",
        _ => "x86_64",
    };
    format!("{os}-{arch}")
}

/// The uv Forge pins: Forge's cached copy, else the harness's own, downloaded once.
pub fn pinned_uv() -> PathBuf {
    static UV: OnceLock<PathBuf> = OnceLock::new();
    UV.get_or_init(|| {
        let provision = &crate::fixtures::bundled_tool("uv")["provision"];
        let text = |v: &serde_json::Value| v.as_str().expect("uv's provision field is a string").to_owned();
        let version = text(&provision["version"]);
        let forge_copy = paths::shared_cache_root().join("tools/uv").join(&version).join("uv");
        if forge_copy.is_file() {
            return forge_copy;
        }
        let dir = paths::shared_cache().join("harness").join(format!("uv-{version}"));
        if !dir.join("uv").is_file() {
            let asset = &provision["release"]["assets"][asset_key()];
            let url = format!(
                "{}{}",
                text(&provision["release"]["url"]).replace("{version}", &version),
                text(&asset["file"])
            );
            download(&url, &text(&asset["sha256"]), &dir);
        }
        dir.join("uv")
    })
    .clone()
}

/// Unpacks the release at `url` into `dir`, its `uv` at the top (made whole by a rename, so concurrent tests agree).
fn download(url: &str, sha256: &str, dir: &Path) {
    let tmp = dir.with_extension(format!("tmp-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap_or_else(|e| panic!("cannot create {}: {e}", tmp.display()));
    let archive = crate::http::upstream(url.trim_start_matches("https://"), None)
        .unwrap_or_else(|status| panic!("cannot download {url}: HTTP {status}"));
    let bytes = fs::read(&archive).unwrap_or_else(|e| panic!("cannot read {}: {e}", archive.display()));
    assert_eq!(sha256_hex(&bytes), sha256, "the sha256 of {url}");
    let out = Command::new("tar").arg("-xzf").arg(&archive).arg("-C").arg(&tmp).arg("--strip-components=1").output();
    assert!(out.is_ok_and(|o| o.status.success()), "cannot unpack {}", archive.display());
    if fs::rename(&tmp, dir).is_err() {
        // Another test made it first.
        let _ = fs::remove_dir_all(&tmp);
    }
}

impl Project {
    /// The pinned uv run in the project with `args`, its Pythons and download cache shared by every test.
    pub fn uv<I, S>(&self, args: I) -> Forge<'_>
    where
        I: IntoIterator<Item = S>,
        S: Into<std::ffi::OsString>,
    {
        let shared = paths::shared_cache();
        self.program(pinned_uv())
            .args(args)
            .env("UV_PYTHON_INSTALL_DIR", shared.join("uv-python").display().to_string())
            .env("UV_CACHE_DIR", shared.join("harness/uv-cache").display().to_string())
            .env("UV_PYTHON_PREFERENCE", "only-managed")
    }
}

/// A uv project declaring `six`, locked for Python 3.12, with `pyproject_extra` after its `[project]` table: `app.py`
/// uses six (committed, then changed and staged), and pack `pack` has ty's rule `types`. Nothing is installed yet.
pub fn six_project(pack: &str, pyproject_extra: &str) -> Project {
    let p = Project::new();
    p.pack(&crate::Pack::new(pack).rule("types", crate::fixtures::ty_rule()));
    p.file(".gitignore", ".venv/\n");
    p.file(
        "pyproject.toml",
        &format!(
            "[project]\nname = \"app\"\nversion = \"0\"\nrequires-python = \">=3.12\"\ndependencies = [\"six\"]\n{pyproject_extra}"
        ),
    );
    p.uv(["lock", "--quiet", "--python", "3.12"]).run().success();
    p.file("app.py", "import six\n\nsix.ensure_text(b\"a\")\n").commit("init");
    p.file("app.py", "import six\n\nsix.ensure_text(b\"b\")\n").stage(&["app.py"]);
    p
}

/// The directory holding the executables of the PyPI package `spec` (`poetry==2.5.3`), installed once by the pinned
/// uv as a tool on a managed Python 3.12, shared by every test. Installed in place (its links name the folder), so one
/// test per tool: a test that finds it half made installs again, which uv allows.
pub fn tool_bin(spec: &str) -> PathBuf {
    let dir = paths::shared_cache().join("harness/uv-tools").join(spec.replace("==", "-"));
    let (bin, done) = (dir.join("bin"), dir.join("installed"));
    if done.is_file() {
        return bin;
    }
    let shared = paths::shared_cache();
    let mut cmd = Command::new(pinned_uv());
    cmd.args(["tool", "install", "--quiet", "--force", "--python", "3.12", spec])
        .env("UV_TOOL_DIR", dir.join("tools"))
        .env("UV_TOOL_BIN_DIR", &bin)
        .env("UV_PYTHON_INSTALL_DIR", shared.join("uv-python"))
        .env("UV_CACHE_DIR", shared.join("harness/uv-cache"))
        .env("UV_PYTHON_PREFERENCE", "only-managed")
        .envs(crate::http::package_mirrors());
    let out = cmd.output().unwrap_or_else(|e| panic!("cannot run {cmd:?}: {e}"));
    assert!(out.status.success(), "{cmd:?} failed: {}", String::from_utf8_lossy(&out.stderr));
    fs::write(&done, spec).unwrap_or_else(|e| panic!("cannot write {}: {e}", done.display()));
    bin
}

/// The interpreter of the managed Python 3.12 the pinned uv installs (once, shared).
pub fn python312() -> PathBuf {
    let shared = paths::shared_cache();
    let mut cmd = Command::new(pinned_uv());
    cmd.args(["python", "find", "--managed-python", "3.12"])
        .env("UV_PYTHON_INSTALL_DIR", shared.join("uv-python"))
        .env("UV_CACHE_DIR", shared.join("harness/uv-cache"))
        .envs(crate::http::package_mirrors());
    let found = cmd.output().ok().filter(|o| o.status.success());
    if found.is_none() {
        let mut install = Command::new(pinned_uv());
        install
            .args(["python", "install", "--quiet", "3.12"])
            .env("UV_PYTHON_INSTALL_DIR", shared.join("uv-python"))
            .env("UV_CACHE_DIR", shared.join("harness/uv-cache"))
            .envs(crate::http::package_mirrors());
        let out = install.output().unwrap_or_else(|e| panic!("cannot run {install:?}: {e}"));
        assert!(out.status.success(), "{install:?} failed: {}", String::from_utf8_lossy(&out.stderr));
    }
    let out = cmd.output().unwrap_or_else(|e| panic!("cannot run {cmd:?}: {e}"));
    assert!(out.status.success(), "{cmd:?} failed: {}", String::from_utf8_lossy(&out.stderr));
    PathBuf::from(String::from_utf8_lossy(&out.stdout).trim())
}

/// The PyPI index of the mirror, as a package manager's index URL.
pub fn pypi_mirror() -> String {
    format!("{}/pypi.org/simple", crate::http::mirror_url())
}
