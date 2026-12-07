//! Where things are: the binary under test, the target directory, the shared tool cache, the temp roots.
//!
//! Every location can be overridden by one environment variable, read here and nowhere else:
//!
//! | Variable | Default | What |
//! |---|---|---|
//! | `FORGE_BIN` | `<target>/debug/claude-forge` | The binary under test. |
//! | `CARGO_TARGET_DIR` | `<workspace>/target`, else derived from the test executable's path | The target directory. |
//! | `FORGE_TEST_CACHE` | `<target>/forge-test-cache` | The shared, writable cache: real tools are downloaded here once. |
//! | `FORGE_TEST_TOOL_CACHE` | unset | A read-only tool cache (CI's restored cache), passed as `FORGE_TOOL_CACHE`. |
//! | `FORGE_TEST_TMPDIR` | `/tmp` | Where `ft/<run>/` holds each test's temporary root (short, so sockets fit). |
//! | `FORGE_TEST_PATH` | `/usr/bin:/bin:/usr/sbin:/sbin` and git's directory | The `PATH` Forge runs with. |

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The workspace root (two levels above this crate).
pub fn workspace_root() -> PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest.ancestors().nth(2).unwrap_or(manifest).to_path_buf()
}

fn non_empty(name: &str) -> Option<String> {
    env::var(name).ok().filter(|v| !v.is_empty())
}

/// The target directory: `CARGO_TARGET_DIR` (relative to the workspace root when relative), else the directory
/// holding this test executable's profile directory (`<target>/<profile>/deps/<exe>`), else `<workspace>/target`.
pub fn target_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        if let Some(dir) = non_empty("CARGO_TARGET_DIR") {
            return workspace_root().join(dir);
        }
        if let Some(profile) = profile_dir_of_exe()
            && let Some(target) = profile.parent()
        {
            return target.to_path_buf();
        }
        workspace_root().join("target")
    })
    .clone()
}

/// `<target>/<profile>` from `<target>/<profile>/deps/<exe>`.
fn profile_dir_of_exe() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    let deps = exe.parent()?;
    if deps.file_name()? != "deps" {
        return None;
    }
    Some(deps.parent()?.to_path_buf())
}

/// The Cargo profile `cargo t` builds the binary under test with (`Cargo.toml`): optimised, since the suite runs
/// the binary thousands of times.
pub const BUILD_PROFILE: &str = "forge-test";

/// The binary under test: `FORGE_BIN`, else `<target>/forge-test/claude-forge`. Not checked here; see [`forge_bin`].
pub fn forge_bin_path() -> PathBuf {
    match non_empty("FORGE_BIN") {
        Some(bin) => workspace_root().join(bin),
        None => target_dir().join(BUILD_PROFILE).join("claude-forge"),
    }
}

/// The binary under test, or the reason it cannot be run.
pub fn forge_bin() -> Result<PathBuf, String> {
    let bin = forge_bin_path();
    if bin.is_file() {
        Ok(bin)
    } else {
        Err(format!(
            "the binary under test is missing: {} does not exist.\n\
             Run `cargo t`, which builds it (`cargo build --profile forge-test -p forge-cli`), or set FORGE_BIN to a built claude-forge.",
            bin.display()
        ))
    }
}

/// The binary under test; panics with how to build it when it is missing.
pub fn require_forge_bin() -> PathBuf {
    forge_bin().unwrap_or_else(|why| panic!("{why}"))
}

/// The shared writable cache: `FORGE_TEST_CACHE`, else `<target>/forge-test-cache`. Created on first use.
///
/// Forge runs with `XDG_CACHE_HOME` set to it, so its cache root is `<this>/forge/`: tools land in
/// `<this>/forge/tools/<tool>/<version>/`, keyed by their pin, downloaded by the first test that needs them (under
/// Forge's own per-release lock, so concurrent tests download once) and reused by every later test and run.
pub fn shared_cache() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = match non_empty("FORGE_TEST_CACHE") {
            Some(dir) => workspace_root().join(dir),
            None => target_dir().join("forge-test-cache"),
        };
        std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("cannot create the test cache {}: {e}", dir.display()));
        dir
    })
    .clone()
}

/// Forge's cache root inside the shared cache (`$XDG_CACHE_HOME/forge`, spec 12.42).
pub fn shared_cache_root() -> PathBuf {
    shared_cache().join("forge")
}

/// A read-only tool cache to pass as `FORGE_TOOL_CACHE`, when `FORGE_TEST_TOOL_CACHE` names one.
pub fn readonly_tool_cache() -> Option<PathBuf> {
    non_empty("FORGE_TEST_TOOL_CACHE").map(|dir| workspace_root().join(dir))
}

/// `<FORGE_TEST_TMPDIR, else /tmp>/ft/`: one directory per test run. Short on purpose: a repository's sockets live
/// under the state root and a Unix socket path holds at most 104 bytes on macOS.
fn runs_dir() -> PathBuf {
    let base = match non_empty("FORGE_TEST_TMPDIR") {
        Some(dir) => PathBuf::from(dir),
        None if cfg!(unix) => PathBuf::from("/tmp"),
        None => env::temp_dir(),
    };
    base.join("ft")
}

/// The lock file of a run's directory: each test process holds it shared while it lives, so that `cargo t` clears
/// only the runs no process uses ([`clear_old_runs`]).
const RUN_LOCK: &str = ".lock";

/// This test run's directory, `<runs dir>/<first 8 characters of NEXTEST_RUN_ID>/`, where each test makes its
/// temporary root. A test nextest kills never removes its root; `cargo t` removes the whole run later. This process
/// holds the run's lock (shared) until it exits.
pub fn run_root() -> PathBuf {
    static ROOT: OnceLock<(PathBuf, fs::File)> = OnceLock::new();
    let (dir, _lock) = ROOT.get_or_init(|| {
        let run = non_empty("NEXTEST_RUN_ID").map_or_else(|| "local".to_owned(), |id| id.chars().take(8).collect());
        let dir = runs_dir().join(run);
        let locked = || -> std::io::Result<fs::File> {
            fs::create_dir_all(&dir)?;
            let lock = fs::File::create(dir.join(RUN_LOCK))?;
            lock.lock_shared()?;
            Ok(lock)
        };
        loop {
            let lock = locked().unwrap_or_else(|e| panic!("cannot lock {}: {e}", dir.display()));
            // `cargo t` may have removed the run while this process waited for the lock: then lock a new one.
            if same_file(&lock, &dir.join(RUN_LOCK)) {
                return (dir.clone(), lock);
            }
        }
    });
    dir.clone()
}

#[cfg(unix)]
fn same_file(file: &fs::File, path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (file.metadata(), fs::metadata(path)) {
        (Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
        _ => false,
    }
}

#[cfg(not(unix))]
fn same_file(_: &fs::File, path: &Path) -> bool {
    path.exists()
}

/// How long a project that `forge pack test` installed stays in the shared cache (`<cache root>/test-projects/`).
/// Forge keys them by their manifests and never removes one, so each change of a case's manifests adds one.
const TEST_PROJECT_DAYS: u64 = 2;

/// Removes what earlier test runs left: the runs' directories that no test process holds (a test nextest killed
/// leaves its temporary root), and the shared cache's test projects older than [`TEST_PROJECT_DAYS`] (installed
/// again when a case needs one), unless a pack test run is going. `cargo t` calls it before nextest.
pub fn clear_old_runs() {
    for run in fs::read_dir(runs_dir()).into_iter().flatten().flatten() {
        let Ok(lock) = fs::File::create(run.path().join(RUN_LOCK)) else { continue };
        if lock.try_lock().is_ok() {
            let _ = fs::remove_dir_all(run.path());
        }
    }
    let Some(_idle) = crate::pack_test::lock_if_idle() else { return };
    let max_age = std::time::Duration::from_secs(TEST_PROJECT_DAYS * 24 * 3600);
    for project in fs::read_dir(shared_cache_root().join("test-projects")).into_iter().flatten().flatten() {
        let age = project.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if age.is_some_and(|age| age > max_age) {
            let _ = fs::remove_dir_all(project.path());
        }
    }
}

/// The `PATH` Forge and git run with: `FORGE_TEST_PATH`, else the system directories and git's own directory.
/// The developer's `PATH` is not passed: a tool installed on this machine must not change a test's outcome.
pub fn base_path() -> String {
    static PATH: OnceLock<String> = OnceLock::new();
    PATH.get_or_init(|| {
        if let Some(path) = non_empty("FORGE_TEST_PATH") {
            return path;
        }
        let mut dirs: Vec<PathBuf> = ["/usr/bin", "/bin", "/usr/sbin", "/sbin"].iter().map(PathBuf::from).collect();
        if let Some(git_dir) = find_on_path("git").and_then(|git| git.parent().map(Path::to_path_buf))
            && !dirs.contains(&git_dir)
        {
            dirs.push(git_dir);
        }
        env::join_paths(dirs).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
    })
    .clone()
}

/// The machine's `PATH` (the test process's own), for the `packs` binary, whose cases run the machine's real tools
/// (resolution 225); else `base_path()`.
pub fn machine_path() -> String {
    env::var("PATH").ok().filter(|p| !p.is_empty()).unwrap_or_else(base_path)
}

/// The machine's docker configuration directory (`DOCKER_CONFIG`, else `~/.docker` when it exists): where docker finds
/// its CLI plugins, such as Compose, under the sandbox's HOME.
pub fn machine_docker_config() -> Option<PathBuf> {
    non_empty("DOCKER_CONFIG")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".docker")).filter(|d| d.is_dir()))
}

fn find_on_path(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    env::split_paths(&path).map(|dir| dir.join(name)).find(|p| p.is_file())
}

/// Variables passed through from the test process to Forge: proxies and certificates (downloads must work behind
/// them), the user name, and Rust's backtrace switch.
pub const PASSED_THROUGH: &[&str] = &[
    "HTTPS_PROXY",
    "https_proxy",
    "HTTP_PROXY",
    "http_proxy",
    "ALL_PROXY",
    "all_proxy",
    "NO_PROXY",
    "no_proxy",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "USER",
    "LOGNAME",
    "RUST_BACKTRACE",
];

/// The passed-through variables that are set.
pub fn passed_through() -> Vec<(String, String)> {
    PASSED_THROUGH.iter().filter_map(|name| env::var(name).ok().map(|v| ((*name).to_string(), v))).collect()
}
