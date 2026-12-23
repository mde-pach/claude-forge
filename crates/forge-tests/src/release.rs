//! Local releases of Forge (spec 12): a release directory of archives of the binary under test with its
//! `SHA256SUMS`, served over loopback HTTP ([`crate::http::HttpServer::files`]), which `install.sh`, the launcher and
//! `forge self update` accept as `FORGE_DOWNLOAD_URL`; and stand-ins for cached releases the version launcher runs.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::files::file_sha256;
use crate::project::Project;
use crate::run::Run;

/// This machine's platform triple, as `install.sh` and the release assets name it.
pub fn triple() -> String {
    let os = match std::env::consts::OS {
        "macos" => "apple-darwin",
        _ => "unknown-linux-musl",
    };
    let arch = match std::env::consts::ARCH {
        "aarch64" => "aarch64",
        _ => "x86_64",
    };
    format!("{arch}-{os}")
}

/// The version of the binary under test (`claude-forge --version`'s second word).
#[track_caller]
pub fn running_version(p: &Project) -> String {
    let out = p.forge(["--version"]).stdout;
    out.split_whitespace().nth(1).unwrap_or_default().to_string()
}

/// A release directory `<sandbox>/releases/`: for each `(version, payload)`, `v<version>/` with this platform's
/// archive holding `payload` as `claude-forge`, and `SHA256SUMS`. `good_sums: false` writes wrong sums.
#[track_caller]
pub fn release_dir(p: &Project, releases: &[(&str, &Path)], good_sums: bool) -> PathBuf {
    let root = p.sandbox().join("releases");
    for (version, payload) in releases {
        let dir = root.join(format!("v{version}"));
        let asset = archive(p, &dir, (version, &triple()), payload);
        let sum = if good_sums { file_sha256(&dir.join(&asset)) } else { "0".repeat(64) };
        fs::write(dir.join("SHA256SUMS"), format!("{sum}  {asset}\n"))
            .unwrap_or_else(|e| panic!("cannot write SHA256SUMS: {e}"));
    }
    root
}

/// Writes a release's archive of one platform (12.1) into `dir`, holding `payload` as `claude-forge`; its file name.
#[track_caller]
pub fn archive(p: &Project, dir: &Path, (version, triple): (&str, &str), payload: &Path) -> String {
    let name = format!("claude-forge-{version}-{triple}");
    let stage = p.sandbox().join("stage").join(&name);
    fs::create_dir_all(&stage).unwrap_or_else(|e| panic!("cannot create the stage: {e}"));
    fs::copy(payload, stage.join("claude-forge")).unwrap_or_else(|e| panic!("cannot copy {}: {e}", payload.display()));
    make_executable(&stage.join("claude-forge"));
    fs::create_dir_all(dir).unwrap_or_else(|e| panic!("cannot create {}: {e}", dir.display()));
    let asset = format!("{name}.tar.gz");
    p.program("tar")
        .arg("-czf")
        .arg(dir.join(&asset))
        .arg("-C")
        .arg(p.sandbox().join("stage"))
        .arg(&name)
        .run()
        .success();
    asset
}

/// `<cache>/bin/forge-<version>`: where the launcher finds a cached release (12.23). Use with a private cache.
pub fn cached_release(p: &Project, version: &str) -> PathBuf {
    p.cache_root().join("bin").join(format!("forge-{version}"))
}

/// A stand-in for a cached Forge release at `path` (a launcher stub): it prints
/// `launched <FORGE_LAUNCHED_VERSION> <args>`.
#[track_caller]
pub fn write_launcher_stub(path: &Path) {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).unwrap_or_else(|e| panic!("cannot create {}: {e}", dir.display()));
    }
    fs::write(path, "#!/bin/sh\necho \"launched $FORGE_LAUNCHED_VERSION $*\"\n")
        .unwrap_or_else(|e| panic!("cannot write {}: {e}", path.display()));
    make_executable(path);
}

/// Whether a run's stdout is a launcher stub's.
pub fn launched(run: &Run) -> bool {
    run.stdout.starts_with("launched ")
}

/// Runs `program` (not the sandbox's `claude-forge`: an installed copy, a script) in `dir` with the project's
/// environment plus `envs`.
pub fn run_program(p: &Project, program: &Path, args: &[&str], envs: &[(&str, &str)], dir: &Path) -> Run {
    envs.iter().fold(p.program(program).args(args).in_dir(dir), |cmd, (k, v)| cmd.env(k, *v)).run()
}

#[track_caller]
fn make_executable(path: &Path) {
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|e| panic!("cannot chmod {}: {e}", path.display()));
}
