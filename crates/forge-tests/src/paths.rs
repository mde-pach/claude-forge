//! Where things are: the binary under test, the target directory, the shared tool cache, the temp roots.
//!
//! Every location can be overridden by one environment variable, read here and nowhere else:
//!
//! | Variable | Default | What |
//! |---|---|---|
//! | `FORGE_BIN` | `<target>/forge-test/claude-forge` | The binary under test. |
//! | `FORGE_TEST_CACHE` | `<target>/forge-test-cache` | The shared, writable cache: real tools are downloaded here once. |
//! | `FORGE_TEST_TOOL_CACHE` | unset | A read-only tool cache (CI's restored cache), passed as `FORGE_TOOL_CACHE`. |
//! | `FORGE_TEST_TMPDIR` | `/tmp` | Where `ft/<run>/` holds each test's temporary root (short, so sockets fit). |
//! | `FORGE_TEST_PATH` | `/usr/bin:/bin:/usr/sbin:/sbin`, and git's directory where none of them has git | The `PATH` Forge runs with. |
//!
//! `<target>` is the target directory this test executable was built into.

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

/// The target directory, from this test executable's own path (`<target>/<profile>/deps/<exe>`).
fn target_dir() -> PathBuf {
    let exe = env::current_exe().unwrap_or_else(|e| panic!("this test executable has no path: {e}"));
    let deps = exe.parent().filter(|dir| dir.file_name().is_some_and(|n| n == "deps"));
    deps.and_then(|dir| dir.ancestors().nth(2))
        .unwrap_or_else(|| panic!("{} is not <target>/<profile>/deps/<test executable>", exe.display()))
        .to_path_buf()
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
        None => PathBuf::from("/tmp"),
    };
    base.join("ft")
}

/// The lock file of a run's directory: each test process holds it shared while it lives, so that another run clears
/// only the runs no process uses (`clear_old_runs`).
const RUN_LOCK: &str = ".lock";

/// This test run's directory, `<runs dir>/<first 8 characters of NEXTEST_RUN_ID>/`, where each test makes its
/// temporary root. This process holds the run's lock (shared) until it exits. A test nextest kills never removes its
/// root: the first process of the next run does (`clear_old_runs`).
pub fn run_root() -> PathBuf {
    static ROOT: OnceLock<(PathBuf, fs::File)> = OnceLock::new();
    let (dir, _lock) = ROOT.get_or_init(|| {
        let run = non_empty("NEXTEST_RUN_ID").map_or_else(|| "local".to_owned(), |id| id.chars().take(8).collect());
        let dir = runs_dir().join(run);
        if !dir.is_dir() {
            clear_old_runs();
        }
        let locked = || -> std::io::Result<fs::File> {
            fs::create_dir_all(&dir)?;
            let lock = fs::File::create(dir.join(RUN_LOCK))?;
            lock.lock_shared()?;
            Ok(lock)
        };
        loop {
            match locked() {
                Ok(lock) if same_file(&lock, &dir.join(RUN_LOCK)) => return (dir.clone(), lock),
                // Another run removed the directory before this process held its lock: make it again.
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => panic!("cannot lock {}: {e}", dir.display()),
            }
        }
    });
    dir.clone()
}

/// Where `FORGE_TEST_KEEP=1` puts the temporary roots it keeps: `<runs dir>/kept/`, which no run clears.
pub fn kept_root() -> PathBuf {
    let dir = runs_dir().join(KEPT);
    fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("cannot create {}: {e}", dir.display()));
    dir
}

/// [`kept_root`]'s name.
const KEPT: &str = "kept";

fn same_file(file: &fs::File, path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (file.metadata(), fs::metadata(path)) {
        (Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
        _ => false,
    }
}

/// Removes what killed tests left: the runs' directories that no test process holds, once the servers their
/// sandboxes started are stopped.
fn clear_old_runs() {
    for run in fs::read_dir(runs_dir()).into_iter().flatten().flatten().filter(|run| run.file_name() != KEPT) {
        let Ok(lock) = fs::File::create(run.path().join(RUN_LOCK)) else { continue };
        if lock.try_lock().is_err() {
            continue;
        }
        for root in fs::read_dir(run.path()).into_iter().flatten().flatten().filter(|root| root.path().is_dir()) {
            crate::serve::stop_left(&root.path(), &[]);
        }
        let _ = fs::remove_dir_all(run.path());
    }
}

/// The `PATH` Forge and git run with: `FORGE_TEST_PATH`, else the system directories, and git's own where none of
/// them has git. The machine's `PATH` is not passed, nor a package manager's directory that has git too: a tool installed on this machine must not change a test's outcome.
pub fn base_path() -> String {
    static PATH: OnceLock<String> = OnceLock::new();
    PATH.get_or_init(|| {
        if let Some(path) = non_empty("FORGE_TEST_PATH") {
            return path;
        }
        let mut dirs: Vec<PathBuf> = ["/usr/bin", "/bin", "/usr/sbin", "/sbin"].iter().map(PathBuf::from).collect();
        if !dirs.iter().any(|dir| dir.join("git").is_file()) {
            dirs.extend(find_in(&machine_path(), "git").and_then(|git| git.parent().map(Path::to_path_buf)));
        }
        env::join_paths(dirs).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
    })
    .clone()
}

/// The machine's `PATH` (the test process's own), for the cases of packs, which run the machine's real tools.
pub fn machine_path() -> String {
    non_empty("PATH").unwrap_or_default()
}

/// The machine's directories that its programs read under a sandbox's HOME, by the variable that names each: where
/// docker finds its CLI plugins, such as Compose, and rustup's `cargo` its toolchains. Each is the variable's own
/// value, else the one in the person's HOME, when there is one.
pub fn machine_dirs() -> impl Iterator<Item = (&'static str, PathBuf)> {
    [("DOCKER_CONFIG", ".docker"), ("RUSTUP_HOME", ".rustup")].into_iter().filter_map(|(variable, dir)| {
        let in_home = || env::var_os("HOME").map(|home| PathBuf::from(home).join(dir)).filter(|d| d.is_dir());
        Some((variable, non_empty(variable).map(PathBuf::from).or_else(in_home)?))
    })
}

/// The first executable file named `name` in the directories of `path` (a `PATH` value).
pub fn find_in(path: &str, name: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let executable = |p: &PathBuf| fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
    env::split_paths(path).map(|dir| dir.join(name)).find(executable)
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
