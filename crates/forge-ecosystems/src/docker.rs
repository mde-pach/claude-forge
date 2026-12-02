//! The docker pack's code: this machine's Docker daemon (machine state, never a repository's),
//! where its socket is and whether a daemon answers there, for the sandbox value
//! `{docker-socket}` (§7.2). Which sockets, in which order, is the docker pack's data (the
//! builtin data `sandbox_values`, `docker-socket.sockets`); what is code is Docker's own: its
//! `DOCKER_HOST` endpoint form, the Docker CLI's context files, and the API's `GET /_ping`.
//! Nothing here starts a process.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;

use crate::Env;

/// How long a daemon has to answer `GET /_ping`.
const PING_TIMEOUT: Duration = Duration::from_millis(400);

/// Where a Docker API is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Endpoint {
    /// A Unix socket.
    Unix(PathBuf),
    /// `tcp://host:port`, as `host:port`.
    Tcp(String),
    /// Another scheme (`ssh://`, `npipe://`): not checked.
    Other(String),
}

/// A socket found on this machine, and the runtime it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Socket {
    pub path: PathBuf,
    /// `DOCKER_HOST`, or the data's `runtime` (`rootless Docker`, `Docker context <name>` …).
    pub runtime: String,
}

/// The data `docker-socket` reads: the well-known sockets, in the order they are preferred.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Data {
    pub code: String,
    pub missing: String,
    pub sockets: Vec<Candidate>,
}

/// A well-known socket: `path` below the directory the variable `under` names (absolute
/// without it; its last part may hold a `*`: each such entry of the directory, by name), or the
/// Docker CLI's current context's (`context`, `{name}` in `runtime` its name).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Candidate {
    pub runtime: String,
    #[serde(default)]
    pub under: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub context: bool,
}

/// `unix:///p` → a socket; `tcp://h:p` → TCP; anything else as it is.
pub fn parse_host(host: &str) -> Endpoint {
    if let Some(p) = host.strip_prefix("unix://") {
        Endpoint::Unix(PathBuf::from(p))
    } else if let Some(a) = host.strip_prefix("tcp://") {
        Endpoint::Tcp(a.trim_end_matches('/').to_string())
    } else {
        Endpoint::Other(host.to_string())
    }
}

/// The Docker CLI's current context's endpoint, when it is not `default`: `DOCKER_CONTEXT`, else
/// `currentContext` in `config.json` (in `DOCKER_CONFIG`, else `~/.docker`), looked up in
/// `contexts/meta/*/meta.json` by name.
pub fn context_host(env: Env<'_>) -> Option<(String, String)> {
    let dir = env("DOCKER_CONFIG")
        .map(PathBuf::from)
        .or_else(|| env("HOME").map(|h| Path::new(&h).join(".docker")))?;
    let name = match env("DOCKER_CONTEXT") {
        Some(n) => n,
        None => {
            let cfg: Value =
                serde_json::from_str(&std::fs::read_to_string(dir.join("config.json")).ok()?)
                    .ok()?;
            cfg.get("currentContext")?.as_str()?.to_string()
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
        if meta.get("Name").and_then(|v| v.as_str()) == Some(name.as_str()) {
            let host = meta.pointer("/Endpoints/docker/Host")?.as_str()?;
            return Some((name, host.to_string()));
        }
    }
    None
}

/// The entries of `dir` matching `pattern` (one `*`), by name.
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

/// Every well-known socket path of `data`, in its order; whether each exists is not checked.
pub fn candidates(data: &Data, env: Env<'_>) -> Vec<(PathBuf, String)> {
    let mut out: Vec<(PathBuf, String)> = Vec::new();
    for c in &data.sockets {
        if c.context {
            if let Some((name, host)) = context_host(env)
                && let Endpoint::Unix(p) = parse_host(&host)
            {
                out.push((p, c.runtime.replace("{name}", &name)));
            }
            continue;
        }
        let Some(path) = &c.path else { continue };
        let base = match &c.under {
            Some(var) => match env(var) {
                Some(d) => PathBuf::from(d),
                None => continue,
            },
            None => PathBuf::new(),
        };
        let full = base.join(path);
        match full.file_name().map(|n| n.to_string_lossy().into_owned()) {
            Some(name) if name.contains('*') => {
                let dir = full.parent().map(Path::to_path_buf).unwrap_or_default();
                for p in matching(&dir, &name) {
                    out.push((p, c.runtime.clone()));
                }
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

/// The socket tests on this machine reach Docker through: `DOCKER_HOST`'s when it names one
/// (taken as it is), else the first [`candidates`] entry that is a socket a daemon answers on,
/// else the first that is a socket (a runtime that is stopped: a stale Docker Desktop socket
/// beside a running OrbStack is passed over).
pub fn socket(data: &Data, env: Env<'_>) -> Option<Socket> {
    if let Some(h) = env("DOCKER_HOST") {
        return match parse_host(&h) {
            Endpoint::Unix(path) => Some(Socket {
                path,
                runtime: "DOCKER_HOST".into(),
            }),
            _ => None,
        };
    }
    let present: Vec<(PathBuf, String)> = candidates(data, env)
        .into_iter()
        .filter(|(p, _)| is_socket(p))
        .collect();
    let live = present
        .iter()
        .position(|(p, _)| answers(&Endpoint::Unix(p.clone())))
        .unwrap_or(0);
    present
        .into_iter()
        .nth(live)
        .map(|(path, runtime)| Socket { path, runtime })
}

/// The paths a sandbox must allow for `sock`: the socket, the file it links to, and each other
/// well-known path that is the same socket (Docker Desktop's `/var/run/docker.sock` links to
/// `~/.docker/run/docker.sock`; Testcontainers for Python only knows the former).
pub fn sandbox_paths(data: &Data, env: Env<'_>, sock: &Socket) -> Vec<PathBuf> {
    let mut out = vec![sock.path.clone()];
    let real = std::fs::canonicalize(&sock.path).ok();
    if let Some(r) = &real
        && *r != sock.path
    {
        out.push(r.clone());
    }
    if let Some(r) = &real {
        for (p, _) in candidates(data, env) {
            if !out.contains(&p) && std::fs::canonicalize(&p).ok().as_ref() == Some(r) {
                out.push(p);
            }
        }
    }
    out
}

/// Whether a Docker API answers `GET /_ping` at `ep` within [`PING_TIMEOUT`]. An endpoint Forge
/// cannot check (`ssh://`) counts as answering.
pub fn answers(ep: &Endpoint) -> bool {
    fn ping(mut s: impl Read + Write) -> bool {
        if s.write_all(b"GET /_ping HTTP/1.0\r\nHost: docker\r\n\r\n")
            .is_err()
        {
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
    match ep {
        #[cfg(unix)]
        Endpoint::Unix(p) => {
            let Ok(s) = std::os::unix::net::UnixStream::connect(p) else {
                return false;
            };
            let _ = s.set_read_timeout(Some(PING_TIMEOUT));
            let _ = s.set_write_timeout(Some(PING_TIMEOUT));
            ping(s)
        }
        #[cfg(not(unix))]
        Endpoint::Unix(_) => false,
        Endpoint::Tcp(addr) => {
            use std::net::ToSocketAddrs;
            let Some(a) = addr.to_socket_addrs().ok().and_then(|mut a| a.next()) else {
                return false;
            };
            let Ok(s) = std::net::TcpStream::connect_timeout(&a, PING_TIMEOUT) else {
                return false;
            };
            let _ = s.set_read_timeout(Some(PING_TIMEOUT));
            let _ = s.set_write_timeout(Some(PING_TIMEOUT));
            ping(s)
        }
        Endpoint::Other(_) => true,
    }
}

/// The sandbox value `docker-socket` (§7.2): each path a sandbox must allow for this machine's
/// Docker socket; `None`: no socket found.
pub fn docker_socket(data: &Value, env: Env<'_>) -> Option<Vec<PathBuf>> {
    let data: Data = serde_json::from_value(data.clone()).ok()?;
    let sock = socket(&data, env)?;
    Some(sandbox_paths(&data, env, &sock))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::os::unix::net::UnixListener;

    /// The docker pack's data.
    fn data() -> Data {
        let all = forge_packs::builtin_data::builtin("sandbox_values").unwrap();
        serde_json::from_value(all["docker-socket"].clone()).unwrap()
    }

    fn env<'a>(vars: &'a HashMap<&'static str, String>) -> impl Fn(&str) -> Option<String> + 'a {
        move |k| vars.get(k).cloned()
    }

    #[test]
    fn hosts_parse() {
        assert_eq!(
            parse_host("unix:///var/run/docker.sock"),
            Endpoint::Unix("/var/run/docker.sock".into())
        );
        assert_eq!(
            parse_host("tcp://127.0.0.1:2375"),
            Endpoint::Tcp("127.0.0.1:2375".into())
        );
        assert!(matches!(parse_host("ssh://me@box"), Endpoint::Other(_)));
    }

    #[test]
    fn the_context_names_the_socket() {
        let t = tempfile_dir();
        let d = t.join(".docker");
        std::fs::create_dir_all(d.join("contexts/meta/abc")).unwrap();
        std::fs::write(d.join("config.json"), r#"{"currentContext":"colima"}"#).unwrap();
        std::fs::write(
            d.join("contexts/meta/abc/meta.json"),
            r#"{"Name":"colima","Endpoints":{"docker":{"Host":"unix:///x/colima.sock"}}}"#,
        )
        .unwrap();
        let vars = HashMap::from([("HOME", t.display().to_string())]);
        assert_eq!(
            context_host(&env(&vars)),
            Some(("colima".into(), "unix:///x/colima.sock".into()))
        );
        // in the data's order: after Podman, before Docker Desktop
        let c = candidates(&data(), &env(&vars));
        let at = c
            .iter()
            .position(|(p, _)| p == Path::new("/x/colima.sock"))
            .unwrap();
        assert_eq!(c[at].1, "Docker context colima");
        assert_eq!(c[at - 1].1, "Podman");
        assert_eq!(c[at + 1].1, "Docker Desktop");
        assert_eq!(c.last().unwrap().0, Path::new("/var/run/docker.sock"));
        std::fs::write(d.join("config.json"), r#"{"currentContext":"default"}"#).unwrap();
        assert_eq!(context_host(&env(&vars)), None);
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn podman_machines_are_found_by_name() {
        let t = tempfile_dir();
        std::fs::create_dir_all(t.join("podman")).unwrap();
        for n in ["b-api.sock", "a-api.sock", "gvproxy.sock"] {
            std::fs::write(t.join("podman").join(n), "").unwrap();
        }
        let vars = HashMap::from([("TMPDIR", t.display().to_string())]);
        let c = candidates(&data(), &env(&vars));
        let podman: Vec<_> = c.iter().filter(|(p, _)| p.starts_with(&t)).collect();
        assert_eq!(
            podman,
            [
                &(t.join("podman/a-api.sock"), "Podman".to_string()),
                &(t.join("podman/b-api.sock"), "Podman".to_string())
            ]
        );
        let _ = std::fs::remove_dir_all(&t);
    }

    /// A daemon that answers the ping on `n` connections.
    fn serve(l: UnixListener, n: usize) -> std::thread::JoinHandle<()> {
        std::thread::spawn(move || {
            for _ in 0..n {
                let (mut c, _) = l.accept().unwrap();
                let mut b = [0u8; 256];
                let _ = c.read(&mut b);
                let _ = c.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nOK");
            }
        })
    }

    #[test]
    fn a_live_socket_is_preferred_rootless_first() {
        let t = tempfile_dir();
        let run = t.join("run");
        std::fs::create_dir_all(&run).unwrap();
        std::fs::create_dir_all(t.join(".docker/run")).unwrap();
        let desktop = t.join(".docker/run/docker.sock");
        let h = serve(UnixListener::bind(&desktop).unwrap(), 1);
        let mut vars = HashMap::from([("HOME", t.display().to_string())]);
        assert_eq!(
            socket(&data(), &env(&vars)).unwrap().runtime,
            "Docker Desktop"
        );
        h.join().unwrap();
        let rootless = run.join("docker.sock");
        let h = serve(UnixListener::bind(&rootless).unwrap(), 2);
        vars.insert("XDG_RUNTIME_DIR", run.display().to_string());
        let s = socket(&data(), &env(&vars)).unwrap();
        assert_eq!(
            (s.path.clone(), s.runtime.as_str()),
            (rootless.clone(), "rootless Docker")
        );
        assert!(answers(&Endpoint::Unix(rootless)));
        h.join().unwrap();
        // no socket there: no answer, at once
        let started = std::time::Instant::now();
        assert!(!answers(&Endpoint::Unix(t.join("missing.sock"))));
        assert!(started.elapsed() < Duration::from_millis(100));
        vars.insert("DOCKER_HOST", "unix:///nowhere.sock".into());
        assert_eq!(
            socket(&data(), &env(&vars)).unwrap().path,
            PathBuf::from("/nowhere.sock")
        );
        let _ = std::fs::remove_dir_all(&t);
    }

    fn tempfile_dir() -> PathBuf {
        // short: a Unix socket path is limited to about 100 bytes
        let p = std::env::temp_dir().join(format!(
            "fd{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .subsec_nanos()
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }
}
