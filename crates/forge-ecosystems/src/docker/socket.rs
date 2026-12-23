//! Looking up Docker's socket on this machine (resolution 82): what Docker itself defines, shared by the pack code
//! that needs a daemon. Its `DOCKER_HOST` endpoint form (`unix://`), the Docker CLI's context files, and the API's
//! `GET /_ping`. Which sockets to try, in which order, is pack data; this module only answers about one.
//!
//! Opening a Unix socket ([`answers`]) is allowed here and nowhere else in pack code.

#[cfg(unix)]
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

use forge_sdk::Ports;

/// How long a daemon has to answer `GET /_ping`.
const PING_TIMEOUT: Duration = Duration::from_millis(400);

/// The socket a Docker endpoint (`unix:///p`) names; `None` for another scheme (`tcp://`, `ssh://`).
pub(super) fn unix_socket(host: &str) -> Option<PathBuf> {
    host.strip_prefix("unix://").map(PathBuf::from)
}

/// The Docker endpoint (`unix:///…`, `tcp://…`) of the Docker CLI's current context, when it is not `default`:
/// `DOCKER_CONTEXT`, else `currentContext` in `config.json` of the CLI's directory (`DOCKER_CONFIG`, else
/// `~/.docker`), looked up by its name under `contexts/meta`.
pub(super) fn context(ports: &Ports<'_>) -> Option<String> {
    let dir =
        ports.var("DOCKER_CONFIG").map(PathBuf::from).or_else(|| ports.env.home_dir().map(|h| h.join(".docker")))?;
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
        let Ok(text) = std::fs::read_to_string(e.path().join("meta.json")) else {
            continue;
        };
        let Ok(meta) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        if meta.get("Name").and_then(Value::as_str) == Some(name.as_str()) {
            return meta.pointer("/Endpoints/docker/Host")?.as_str().map(str::to_owned);
        }
    }
    None
}

/// Whether `p` is a Unix socket.
pub(super) fn is_socket(p: &Path) -> bool {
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

/// Whether a daemon answers `GET /_ping` with 200 on the socket.
#[cfg(unix)]
pub(super) fn answers(socket: &Path) -> bool {
    let Ok(mut s) = std::os::unix::net::UnixStream::connect(socket) else {
        return false;
    };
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
pub(super) fn answers(_: &Path) -> bool {
    false
}
