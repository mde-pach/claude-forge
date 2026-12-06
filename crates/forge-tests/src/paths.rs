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
//! | `FORGE_TEST_TMPDIR` | `/tmp` | Where each test's temporary root is made (short, so sockets fit). |
//! | `FORGE_TEST_PATH` | `/usr/bin:/bin:/usr/sbin:/sbin` and git's directory | The `PATH` Forge runs with. |

use std::env;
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

/// The schema generator `cargo t` builds with the binary (`forge-packs`' `schemas` example).
pub fn schemas_example() -> PathBuf {
    target_dir().join(BUILD_PROFILE).join("examples").join("schemas")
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

/// Where each test's temporary root is made. Short on purpose: a repository's sockets live under the state root and
/// a Unix socket path holds at most 104 bytes on macOS.
pub fn temp_base() -> PathBuf {
    match non_empty("FORGE_TEST_TMPDIR") {
        Some(dir) => PathBuf::from(dir),
        None if cfg!(unix) => PathBuf::from("/tmp"),
        None => env::temp_dir(),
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
