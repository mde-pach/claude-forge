//! The `docker` pack's code: the sandbox value `{docker-socket}` (spec 04.117), this machine's Docker socket and
//! every path a sandbox must allow for it. Which sockets, in which order, is the pack's data
//! (`data/sandbox-values.yaml`, `docker-socket`); Docker's own lookup (`DOCKER_HOST`, the CLI's context, the
//! API's `GET /_ping`) is forge-sdk's [`docker`] helper.
//!
//! `DOCKER_HOST` when it names a socket; else the first candidate that is a socket a daemon answers on, else the
//! first that is a socket; else the data's `missing`.

use std::path::{Path, PathBuf};

use forge_sdk::sandbox::{SandboxRequest, SandboxValue};
use forge_sdk::{Ports, Registry, SdkError, docker, kind};
use schemars::JsonSchema;
use serde::Deserialize;

/// The data the code reads.
const DATA: &str = "sandbox-values";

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
            if let Some(ctx) = docker::context(ports)
                && let Some(p) = docker::unix_socket(&ctx.host)
            {
                out.push((p, forge_core::template::fill(&c.runtime, &[("name", &ctx.name)])));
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

/// The socket: `DOCKER_HOST`'s when it names one; else the first present candidate a daemon answers on, else the
/// first present one.
fn socket(data: &DockerSocket, ports: &Ports<'_>) -> Option<PathBuf> {
    if let Some(h) = docker::host_socket(ports) {
        return h;
    }
    let present: Vec<PathBuf> =
        candidates(data, ports).into_iter().map(|(p, _)| p).filter(|p| docker::is_socket(p)).collect();
    let live = present.iter().position(|p| docker::answers(p)).unwrap_or(0);
    present.into_iter().nth(live)
}

/// The socket's path, its real path, and every candidate that is the same socket.
fn sandbox_paths(data: &DockerSocket, ports: &Ports<'_>, sock: &Path) -> Vec<PathBuf> {
    let mut out = vec![sock.to_path_buf()];
    let Ok(real) = std::fs::canonicalize(sock) else {
        return out;
    };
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
