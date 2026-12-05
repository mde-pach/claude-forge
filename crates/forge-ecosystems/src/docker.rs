//! The `docker` pack's code: the sandbox value `{docker-socket}` (spec 04.117), this machine's Docker socket and
//! every path a sandbox must allow for it. Which sockets, in which order, is the pack's data
//! (`data/sandbox-values.yaml`, `docker-socket`); what is code is Docker's own: its `DOCKER_HOST` endpoint form (`unix://`), the
//! Docker CLI's context files, and the API's `GET /_ping`.
//!
//! `DOCKER_HOST` when it names a socket; else the first candidate that is a socket a daemon answers on, else the
//! first that is a socket; else the data's `missing`.

#[cfg(unix)]
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use forge_sdk::sandbox::{SandboxRequest, SandboxValue};
use forge_sdk::{Ports, Registry, SdkError, kind};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

/// The data the code reads.
const DATA: &str = "sandbox-values";

/// How long a daemon has to answer `GET /_ping`.
const PING_TIMEOUT: Duration = Duration::from_millis(400);

/// Registers the docker pack's code.
pub fn register(r: &mut Registry) {
    r.add::<kind::SandboxValue>("docker-socket", docker_socket).data::<SandboxValues>(DATA);
}

/// `data/sandbox-values.yaml`: each sandbox value's entry, by name.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct SandboxValues {
    /// `{docker-socket}`.
    #[serde(rename = "docker-socket")]
    pub docker_socket: DockerSocket,
}

/// The entry of `{docker-socket}`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DockerSocket {
    /// The well-known sockets, in the order they are preferred.
    pub sockets: Vec<Candidate>,
    /// The warning where this machine has none.
    pub missing: String,
}

/// A well-known socket: `path` below the directory the variable `under` names (absolute without it; its last part
/// may hold a `*`), or the Docker CLI's current context's (`context: true`; `{name}` in `runtime` is its name).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Candidate {
    /// What runs the daemon (`rootless Docker`, `Docker context {name}`).
    pub runtime: String,
    /// The variable naming the directory `path` is under.
    #[serde(default)]
    pub under: Option<String>,
    /// The socket's path.
    #[serde(default)]
    pub path: Option<String>,
    /// The Docker CLI's current context's socket.
    #[serde(default)]
    pub context: bool,
}

fn docker_socket(request: &SandboxRequest, ports: &Ports<'_>) -> Result<SandboxValue, SdkError> {
    let data = request.data.get::<SandboxValues>(DATA)?.docker_socket;
    Ok(match socket(&data, ports) {
        Some(sock) => SandboxValue::Found(sandbox_paths(&data, ports, &sock)),
        None => SandboxValue::Missing(data.missing),
    })
}

/// The socket a Docker endpoint (`unix:///p`) names; `None` for another scheme (`tcp://`, `ssh://`).
fn unix_socket(host: &str) -> Option<PathBuf> {
    host.strip_prefix("unix://").map(PathBuf::from)
}

/// The Docker CLI's current context's name and endpoint, when it is not `default`: `DOCKER_CONTEXT`, else
/// `currentContext` in `config.json` (in `DOCKER_CONFIG`, else `~/.docker`), looked up in
/// `contexts/meta/*/meta.json` by name.
fn context_host(ports: &Ports<'_>) -> Option<(String, String)> {
    let dir = ports
        .var("DOCKER_CONFIG")
        .map(PathBuf::from)
        .or_else(|| ports.var("HOME").map(|h| Path::new(h).join(".docker")))?;
    let name = match ports.var("DOCKER_CONTEXT") {
        Some(n) => n.to_owned(),
        None => {
            let cfg: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("config.json")).ok()?).ok()?;
            cfg.get("currentContext")?.as_str()?.to_owned()
        }
    };
    if name.is_empty() || name == "default" {
        return None;
    }
    for e in std::fs::read_dir(dir.join("contexts/meta")).ok()?.flatten() {
        let Ok(text) = std::fs::read_to_string(e.path().join("meta.json")) else { continue };
        let Ok(meta) = serde_json::from_str::<Value>(&text) else { continue };
        if meta.get("Name").and_then(Value::as_str) == Some(name.as_str()) {
            let host = meta.pointer("/Endpoints/docker/Host")?.as_str()?;
            return Some((name, host.to_owned()));
        }
    }
    None
}

/// The entries of `dir` whose name matches `pattern` (one `*`), by name.
fn matching(dir: &Path, pattern: &str) -> Vec<PathBuf> {
    let (pre, post) = pattern.split_once('*').unwrap_or((pattern, ""));
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.len() >= pre.len() + post.len() && n.starts_with(pre) && n.ends_with(post)
        })
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

/// Each candidate's path on this machine, with its runtime, in the data's order.
fn candidates(data: &DockerSocket, ports: &Ports<'_>) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    for c in &data.sockets {
        if c.context {
            if let Some((name, host)) = context_host(ports)
                && let Some(p) = unix_socket(&host)
            {
                out.push((p, c.runtime.replace("{name}", &name)));
            }
            continue;
        }
        let Some(path) = &c.path else { continue };
        let base = match &c.under {
            Some(var) => match ports.var(var) {
                Some(d) => PathBuf::from(d),
                None => continue,
            },
            None => PathBuf::new(),
        };
        let full = base.join(path);
        match full.file_name().map(|n| n.to_string_lossy().into_owned()) {
            Some(name) if name.contains('*') => {
                let dir = full.parent().map(Path::to_path_buf).unwrap_or_default();
                out.extend(matching(&dir, &name).into_iter().map(|p| (p, c.runtime.clone())));
            }
            _ => out.push((full, c.runtime.clone())),
        }
    }
    out
}

fn is_socket(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        std::fs::metadata(p).is_ok_and(|m| m.file_type().is_socket())
    }
    #[cfg(not(unix))]
    {
        let _ = p;
        false
    }
}

/// The socket: `DOCKER_HOST`'s when it names one; else the first present candidate a daemon answers on, else the
/// first present one.
fn socket(data: &DockerSocket, ports: &Ports<'_>) -> Option<PathBuf> {
    if let Some(h) = ports.var("DOCKER_HOST") {
        return unix_socket(h);
    }
    let present: Vec<PathBuf> = candidates(data, ports).into_iter().map(|(p, _)| p).filter(|p| is_socket(p)).collect();
    let live = present.iter().position(|p| answers(p)).unwrap_or(0);
    present.into_iter().nth(live)
}

/// The socket's path, its real path, and every candidate that is the same socket.
fn sandbox_paths(data: &DockerSocket, ports: &Ports<'_>, sock: &Path) -> Vec<PathBuf> {
    let mut out = vec![sock.to_path_buf()];
    let Ok(real) = std::fs::canonicalize(sock) else { return out };
    if real != sock {
        out.push(real.clone());
    }
    for (p, _) in candidates(data, ports) {
        if !out.contains(&p) && std::fs::canonicalize(&p).is_ok_and(|r| r == real) {
            out.push(p);
        }
    }
    out
}

/// Whether a daemon answers `GET /_ping` with 200 on the socket.
#[cfg(unix)]
fn answers(socket: &Path) -> bool {
    let Ok(mut s) = std::os::unix::net::UnixStream::connect(socket) else { return false };
    if s.set_read_timeout(Some(PING_TIMEOUT)).is_err() || s.set_write_timeout(Some(PING_TIMEOUT)).is_err() {
        return false;
    }
    if s.write_all(b"GET /_ping HTTP/1.0\r\nHost: docker\r\n\r\n").is_err() {
        return false;
    }
    let mut buf = [0u8; 64];
    let mut got = 0;
    while got < 16 {
        match s.read(&mut buf[got..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => got += n,
        }
    }
    let head = String::from_utf8_lossy(&buf[..got]);
    head.starts_with("HTTP/1.") && head.split_whitespace().nth(1) == Some("200")
}

/// No Unix sockets here: nothing answers.
#[cfg(not(unix))]
fn answers(_: &Path) -> bool {
    false
}
