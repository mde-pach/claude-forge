//! Spec chapter 12: distribution (spec/12-*.md).
//!
//! One test per behaviour, named `s12_<M>_<slug>` after behaviour 12.M. Releases are local: a release directory
//! (archives of the binary under test, `SHA256SUMS`) served over loopback HTTP, which `install.sh`, the launcher and
//! `forge self update` accept as `FORGE_DOWNLOAD_URL`. A pinned version the launcher runs is a file in the test's own
//! cache root (`<cache>/bin/forge-<version>`).

// Not observable: 12.1, 12.2, 12.3, 12.4 (what the release workflow publishes and how it builds), 12.33 (the detached
// download's process group and stdio), 12.44 (the same roots on the other operating system), 12.53 (the minimum
// Rust version of the build).
// Need a harness helper (the npm and PyPI packages built and installed locally): 12.15, 12.16, 12.17, 12.18, 12.19.

mod install;
mod launcher;
mod roots;
mod update;

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use forge_tests::{Project, Run};

pub(crate) use crate::s09_session::support::*;

/// A loopback HTTP server of a directory; it records each request's path and user agent.
pub(crate) struct Server {
    pub(crate) url: String,
    pub(crate) requests: Arc<Mutex<Vec<(String, String)>>>,
}

impl Server {
    pub(crate) fn serve(root: PathBuf) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let url = format!("http://{}", listener.local_addr().expect("addr"));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&requests);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream.try_clone().expect("clone"));
                let mut first = String::new();
                if reader.read_line(&mut first).is_err() {
                    continue;
                }
                let mut agent = String::new();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" || line == "\n" {
                        break;
                    }
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("user-agent:") {
                        agent = v.trim().to_string();
                    }
                }
                let path = first.split_whitespace().nth(1).unwrap_or("/").to_string();
                seen.lock().expect("lock").push((path.clone(), agent));
                let mut stream = stream;
                let file = root.join(path.trim_start_matches('/'));
                let body = if file.is_file() { fs::read(&file).ok() } else { None };
                let _ = match body {
                    Some(bytes) => stream
                        .write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", bytes.len()).as_bytes())
                        .and_then(|()| stream.write_all(&bytes)),
                    None => stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
                };
                let _ = reader.read(&mut [0u8; 0]);
            }
        });
        Server { url, requests }
    }

    pub(crate) fn paths(&self) -> Vec<String> {
        self.requests.lock().expect("lock").iter().map(|(p, _)| p.clone()).collect()
    }
}

/// This machine's platform triple, as `install.sh` names it.
pub(crate) fn triple() -> String {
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

/// The version of the binary under test (`claude-forge --version`).
pub(crate) fn running_version(p: &Project) -> String {
    let out = p.forge(["--version"]).stdout;
    out.split_whitespace().nth(1).unwrap_or_default().to_string()
}

/// A release directory under the sandbox: for each `(version, payload)`, `v<version>/` with the archive of this
/// platform holding `payload` as `claude-forge`, and `SHA256SUMS`. `good_sums: false` writes wrong sums.
pub(crate) fn release_dir(p: &Project, releases: &[(&str, &Path)], good_sums: bool) -> PathBuf {
    let root = p.sandbox().join("releases");
    for (version, payload) in releases {
        let dir = root.join(format!("v{version}"));
        let name = format!("claude-forge-{version}-{}", triple());
        let stage = p.sandbox().join("stage").join(&name);
        fs::create_dir_all(&stage).expect("stage");
        fs::copy(payload, stage.join("claude-forge")).expect("payload");
        fs::set_permissions(stage.join("claude-forge"), fs::Permissions::from_mode(0o755)).expect("chmod");
        fs::create_dir_all(&dir).expect("release dir");
        let asset = format!("{name}.tar.gz");
        let ok = Command::new("tar")
            .args(["-czf"])
            .arg(dir.join(&asset))
            .arg("-C")
            .arg(p.sandbox().join("stage"))
            .arg(&name)
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok, "cannot pack {asset}");
        let sum = if good_sums { file_sha256(&dir.join(&asset)) } else { "0".repeat(64) };
        fs::write(dir.join("SHA256SUMS"), format!("{sum}  {asset}\n")).expect("sums");
    }
    root
}

/// The binary under test, resolved.
pub(crate) fn forge_bin() -> PathBuf {
    forge_tests::paths::require_forge_bin()
}

/// A stand-in for a cached Forge release at `path`: it prints `launched <FORGE_LAUNCHED_VERSION> <args>`.
pub(crate) fn write_stub(path: &Path) {
    fs::create_dir_all(path.parent().expect("parent")).expect("dir");
    fs::write(path, "#!/bin/sh\necho \"launched $FORGE_LAUNCHED_VERSION $*\"\n").expect("stub");
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("chmod");
}

/// `<cache>/bin/forge-<version>` of a project with its own cache.
pub(crate) fn cached(p: &Project, version: &str) -> PathBuf {
    p.cache_root().join("bin").join(format!("forge-{version}"))
}

/// A project with its own cache, applied, whose lock pins `version`, with the launcher stub cached for it.
pub(crate) fn pinned(version: &str) -> Project {
    let p = Project::new();
    p.private_cache();
    p.file("README.txt", "x\n");
    p.pack(&todo_pack());
    p.commit("init");
    apply(&p);
    pin_version(&p, version);
    p.commit("pin");
    write_stub(&cached(&p, version));
    p
}

/// Runs `program` with the project's environment plus `envs`, in `dir`.
pub(crate) fn run_bin(p: &Project, program: &Path, args: &[&str], envs: &[(&str, &str)], dir: &Path) -> Run {
    let mut cmd = Command::new(program);
    cmd.args(args).current_dir(dir).env_clear();
    for (k, v) in p.base_env() {
        cmd.env(k, v);
    }
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let out = cmd.output().unwrap_or_else(|e| panic!("cannot run {}: {e}", program.display()));
    Run {
        command: format!("{} {}", program.display(), args.join(" ")),
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// stdout and stderr together.
pub(crate) fn said(run: &Run) -> String {
    format!("{}\n{}", run.stdout, run.stderr)
}
