//! Python projects installed by a real uv: the one Forge pins ([`crate::pinned`]). Its Pythons and packages come
//! through the release mirror ([`crate::http::package_mirrors`]); its Pythons and download cache are shared by every
//! test.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use crate::paths;
use crate::pinned::pinned;
use crate::process::must_run;
use crate::project::Project;
use crate::run::Forge;

/// Where uv installs the managed Pythons every test shares.
pub(crate) fn python_dir() -> PathBuf {
    paths::shared_cache().join("uv-python")
}

/// What every uv of the harness runs with: the shared Pythons (managed ones only) and download cache.
fn shared_env() -> [(&'static str, String); 3] {
    [
        ("UV_PYTHON_INSTALL_DIR", python_dir().display().to_string()),
        ("UV_CACHE_DIR", paths::shared_cache().join("harness/uv-cache").display().to_string()),
        ("UV_PYTHON_PREFERENCE", "only-managed".to_string()),
    ]
}

/// The pinned uv outside any project, for what every test shares: in a home of the harness's own, since uv links the
/// Pythons it installs into `~/.local/bin` and reads the person's settings there.
fn uv_command(args: &[&str]) -> Command {
    let home = paths::shared_cache().join("harness/home");
    fs::create_dir_all(&home).unwrap_or_else(|e| panic!("cannot create {}: {e}", home.display()));
    let mut cmd = Command::new(pinned("uv"));
    cmd.args(args)
        .current_dir(&home)
        .env_clear()
        .env("HOME", &home)
        .env("PATH", paths::base_path())
        .envs(paths::passed_through())
        .envs(crate::http::package_mirrors())
        .envs(shared_env());
    cmd
}

impl Project {
    /// The pinned uv run in the project with `args`, its Pythons and download cache shared by every test.
    pub fn uv<I, S>(&self, args: I) -> Forge<'_>
    where
        I: IntoIterator<Item = S>,
        S: Into<std::ffi::OsString>,
    {
        shared_env().into_iter().fold(self.program(pinned("uv")).args(args), |cmd, (key, value)| cmd.env(key, value))
    }

    /// An empty virtual environment of the managed Python 3.12 at `dir`.
    #[track_caller]
    pub fn venv(&self, dir: &str) -> &Self {
        self.uv(["venv", "--quiet", "--python", "3.12", dir]).run().success();
        self
    }

    /// [`Project::venv`] with the project itself installed in it, editable.
    #[track_caller]
    pub fn venv_with_project(&self, dir: &str) -> &Self {
        self.venv(dir).uv(["pip", "install", "--quiet", "--python", dir, "-e", "."]).run().success();
        self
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
/// uv as a tool on a managed Python 3.12, shared by every test. Installed in place (its links name the folder), under
/// a lock: a test never runs it while another installs it.
pub fn tool_bin(spec: &str) -> PathBuf {
    let dir = paths::shared_cache().join("harness/uv-tools").join(spec.replace("==", "-"));
    let (bin, done) = (dir.join("bin"), dir.join("installed"));
    fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("cannot create {}: {e}", dir.display()));
    let lock = fs::File::create(dir.join("lock")).unwrap_or_else(|e| panic!("cannot lock {}: {e}", dir.display()));
    lock.lock().unwrap_or_else(|e| panic!("cannot lock {}: {e}", dir.display()));
    if done.is_file() {
        return bin;
    }
    must_run(
        uv_command(&["tool", "install", "--quiet", "--force", "--python", "3.12", spec])
            .env("UV_TOOL_DIR", dir.join("tools"))
            .env("UV_TOOL_BIN_DIR", &bin),
    );
    fs::write(&done, spec).unwrap_or_else(|e| panic!("cannot write {}: {e}", done.display()));
    bin
}

/// The interpreter of the managed Python 3.12 the pinned uv installs (once, shared).
pub fn python312() -> PathBuf {
    python("3.12")
}

/// The interpreter of the managed Python `version` the pinned uv installs (once, shared).
pub fn python(version: &str) -> PathBuf {
    must_run(&mut uv_command(&["python", "install", "--quiet", version]));
    PathBuf::from(must_run(&mut uv_command(&["python", "find", version])).trim())
}

/// The PyPI index of the mirror, as a package manager's index URL.
pub fn pypi_mirror() -> String {
    format!("{}/pypi.org/simple", crate::http::mirror_url())
}
