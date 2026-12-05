//! Local releases of Forge (spec 12): a release directory of archives of the binary under test with its
//! `SHA256SUMS`, served over loopback HTTP, which `install.sh`, the launcher and `forge self update` accept as
//! `FORGE_DOWNLOAD_URL`; and stand-ins for cached releases the version launcher runs.
//!
//! [`HttpServer`] serves any directory and records every request it gets (method, path, user agent, body), so a test
//! can also see what Forge sent to an endpoint.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use crate::files::file_sha256;
use crate::project::Project;
use crate::run::{Run, run_command};

/// One request an [`HttpServer`] got.
#[derive(Debug, Clone, Default)]
pub struct Request {
    /// `GET`, `POST`, …
    pub method: String,
    /// The request target (`/v1.2.3/SHA256SUMS`).
    pub path: String,
    /// The `User-Agent` header (lowercase name), empty when absent.
    pub user_agent: String,
    /// Every header, names lowercased, in order.
    pub headers: Vec<(String, String)>,
    /// The body (per `Content-Length`), as text.
    pub body: String,
}

/// A loopback HTTP/1.1 server of a directory, one thread, `Connection: close`. A request for an existing file gets
/// it with 200; anything else gets 404. Every request is recorded. It lives as long as the test process; nothing
/// connects to it once the test's `HttpServer` is gone.
pub struct HttpServer {
    /// `http://127.0.0.1:<port>`.
    pub url: String,
    requests: Arc<Mutex<Vec<Request>>>,
}

impl HttpServer {
    /// Serves the files below `root`.
    pub fn serve(root: PathBuf) -> HttpServer {
        let listener =
            TcpListener::bind("127.0.0.1:0").unwrap_or_else(|e| panic!("cannot bind loopback: {e}"));
        let url = format!(
            "http://{}",
            listener
                .local_addr()
                .unwrap_or_else(|e| panic!("no local address: {e}"))
        );
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&requests);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let Some(request) = read_request(&stream) else {
                    continue;
                };
                let file = root.join(request.path.trim_start_matches('/'));
                seen.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(request);
                let body = if file.is_file() {
                    fs::read(&file).ok()
                } else {
                    None
                };
                let mut stream = stream;
                let _ = match body {
                    Some(bytes) => stream
                        .write_all(
                            format!(
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                bytes.len()
                            )
                            .as_bytes(),
                        )
                        .and_then(|()| stream.write_all(&bytes)),
                    None => stream.write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    ),
                };
                let _ = stream.flush();
            }
        });
        HttpServer { url, requests }
    }

    /// Every request so far, in order.
    pub fn requests(&self) -> Vec<Request> {
        self.requests
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// The paths requested so far, in order.
    pub fn paths(&self) -> Vec<String> {
        self.requests().into_iter().map(|r| r.path).collect()
    }
}

/// Reads one request: its line, headers and body.
pub(crate) fn read_request(stream: &TcpStream) -> Option<Request> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut first = String::new();
    reader.read_line(&mut first).ok()?;
    let mut parts = first.split_whitespace();
    let mut request = Request {
        method: parts.next().unwrap_or_default().to_string(),
        path: parts.next().unwrap_or("/").to_string(),
        ..Request::default()
    };
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            let (name, value) = (name.trim().to_ascii_lowercase(), value.trim().to_string());
            if name == "user-agent" {
                request.user_agent = value.to_ascii_lowercase();
            }
            request.headers.push((name, value));
        }
    }
    let length = request
        .headers
        .iter()
        .find(|(n, _)| n == "content-length")
        .and_then(|(_, v)| v.parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = vec![0u8; length];
    if reader.read_exact(&mut body).is_ok() {
        request.body = String::from_utf8_lossy(&body).into_owned();
    }
    Some(request)
}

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
        let name = format!("claude-forge-{version}-{}", triple());
        let stage = p.sandbox().join("stage").join(&name);
        fs::create_dir_all(&stage).unwrap_or_else(|e| panic!("cannot create the stage: {e}"));
        fs::copy(payload, stage.join("claude-forge"))
            .unwrap_or_else(|e| panic!("cannot copy {}: {e}", payload.display()));
        make_executable(&stage.join("claude-forge"));
        fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("cannot create {}: {e}", dir.display()));
        let asset = format!("{name}.tar.gz");
        let mut tar = Command::new("tar");
        tar.arg("-czf")
            .arg(dir.join(&asset))
            .arg("-C")
            .arg(p.sandbox().join("stage"))
            .arg(&name);
        let run = run_command(tar, None, format!("tar -czf {asset}"));
        assert_eq!(run.code, 0, "cannot pack {asset}\n{run:?}");
        let sum = if good_sums {
            file_sha256(&dir.join(&asset))
        } else {
            "0".repeat(64)
        };
        fs::write(dir.join("SHA256SUMS"), format!("{sum}  {asset}\n"))
            .unwrap_or_else(|e| panic!("cannot write SHA256SUMS: {e}"));
    }
    root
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
    fs::write(
        path,
        "#!/bin/sh\necho \"launched $FORGE_LAUNCHED_VERSION $*\"\n",
    )
    .unwrap_or_else(|e| panic!("cannot write {}: {e}", path.display()));
    make_executable(path);
}

/// Whether a run's stdout is a launcher stub's.
pub fn launched(run: &Run) -> bool {
    run.stdout.starts_with("launched ")
}

/// Runs `program` (not the sandbox's `claude-forge`: an installed copy, a script) in `dir` with the project's
/// environment plus `envs`.
pub fn run_program(
    p: &Project,
    program: &Path,
    args: &[&str],
    envs: &[(&str, &str)],
    dir: &Path,
) -> Run {
    let mut cmd = Command::new(program);
    cmd.args(args).current_dir(dir).env_clear();
    for (k, v) in p.base_env() {
        cmd.env(k, v);
    }
    for (k, v) in envs {
        cmd.env(k, v);
    }
    run_command(
        cmd,
        None,
        format!("{} {}", program.display(), args.join(" ")),
    )
}

#[track_caller]
fn make_executable(path: &Path) {
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
        .unwrap_or_else(|e| panic!("cannot chmod {}: {e}", path.display()));
}
