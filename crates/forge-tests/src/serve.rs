//! `Served`: `claude-forge serve <…>` running in the background for one test (06 "Servers"), and talking to its
//! socket. Always stopped when the test ends: dropping it ends the process. A type service that Forge itself started,
//! detached, is stopped with its [`Project`] (`stop_left`).

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

use crate::paths;
use crate::process::{Running, STOP_SECS, Signal, poll, process_alive, send_signal};
use crate::project::Project;
use crate::run::Run;
use crate::state::types_socket_of;

/// How long a server is given to answer on its socket: the start wait of 06.117.
pub const START_SECS: u64 = 60;

/// `claude-forge serve <args>` started by [`Project::serve`], with `CLAUDE_PROJECT_DIR` set to the project.
pub struct Served<'p> {
    project: &'p Project,
    running: Running,
}

impl Project {
    /// Starts `claude-forge serve <args>` in the background (e.g. `["types"]`, `["mcp", "serena"]`).
    pub fn serve<I, S>(&self, args: I) -> Served<'_>
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        let running = self
            .forge_cmd()
            .arg("serve")
            .args(args)
            .env("CLAUDE_PROJECT_DIR", self.root().display().to_string())
            .spawn();
        Served { project: self, running }
    }
}

impl Served<'_> {
    /// The process, for its output so far, signals, and waiting on it.
    pub fn running(&mut self) -> &mut Running {
        &mut self.running
    }

    /// Whether the server ended within `wait`.
    pub fn exited_within(&mut self, wait: Duration) -> bool {
        self.running.exited_within(wait)
    }

    /// Waits up to [`START_SECS`] for the type service socket (06.124) to accept a connection.
    #[track_caller]
    pub fn types_socket(&mut self) -> PathBuf {
        let project = self.project;
        let mut found = None;
        self.running.wait_for("the type service's socket answering", START_SECS, || {
            found = project.types_socket().filter(|sock| UnixStream::connect(sock).is_ok());
            found.is_some()
        });
        found.unwrap_or_else(|| panic!("no type service socket"))
    }

    /// Waits for the type service's socket like [`Served::types_socket`], then has the one starter (`forge serve
    /// start types`, 09.29) load the units whose rules need it: the service runs a unit only with the configuration
    /// a starter hands it (06.124). The socket.
    #[track_caller]
    pub fn loaded(&mut self) -> PathBuf {
        let socket = self.types_socket();
        let project = self.project;
        let dir = project.root().display().to_string();
        project.forge_cmd().args(["serve", "start", "types"]).env("CLAUDE_PROJECT_DIR", dir).run().success();
        socket
    }

    /// Stops the server ([`Running::stop`]) and returns what it did.
    pub fn stop(self) -> Run {
        self.running.stop()
    }
}

/// Sends `lines` on one connection to the socket at `sock` and reads one JSON answer line per request (each within
/// [`START_SECS`]). The harness writes the protocol itself, with no Forge crate: the tests hold what is on the socket
/// (06.127), not what Forge's client reads.
#[track_caller]
pub fn ask_socket(sock: &Path, lines: &[&str]) -> Vec<Value> {
    exchange(sock, lines, START_SECS).unwrap_or_else(|e| panic!("{}: {e}", sock.display()))
}

/// [`ask_socket`], each answer within `secs`, or why there is none.
fn exchange(sock: &Path, lines: &[&str], secs: u64) -> Result<Vec<Value>, String> {
    let stream = UnixStream::connect(sock).map_err(|e| format!("no connection: {e}"))?;
    stream.set_read_timeout(Some(Duration::from_secs(secs))).map_err(|e| e.to_string())?;
    let mut writer = stream.try_clone().map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(stream);
    lines
        .iter()
        .map(|line| {
            writer.write_all(format!("{line}\n").as_bytes()).map_err(|e| format!("cannot send {line:?}: {e}"))?;
            let mut answer = String::new();
            reader.read_line(&mut answer).map_err(|e| format!("no answer to {line:?}: {e}"))?;
            serde_json::from_str(answer.trim()).map_err(|e| format!("not JSON ({e}): {answer}"))
        })
        .collect()
}

/// Stops the type services that Forge started, detached, in the sandbox at `base` and left running (06.126): for
/// each repository with state there, the service at its socket under the shared cache, the sandbox's own or one of
/// `caches` (cache roots) is asked to stop, and killed when it still runs after [`STOP_SECS`].
pub(crate) fn stop_left(base: &Path, caches: &[PathBuf]) {
    let known = [paths::shared_cache_root(), base.join("cache/forge")];
    for repo in std::fs::read_dir(base.join("state/forge")).into_iter().flatten().flatten() {
        for cache in known.iter().chain(caches) {
            stop_service(&types_socket_of(cache, &repo.file_name().to_string_lossy(), &base.join("tmp")));
        }
    }
}

/// Stops the type service answering at `sock`, when one does.
fn stop_service(sock: &Path) {
    let ask = |line| exchange(sock, &[line], STOP_SECS).ok().and_then(|answers| answers.into_iter().next());
    let status = ask(r#"{"op":"ping"}"#).unwrap_or_default();
    let Some(pid) = status["status"]["pid"].as_u64().and_then(|pid| u32::try_from(pid).ok()) else { return };
    ask(r#"{"op":"stop"}"#);
    if !poll(Duration::from_secs(STOP_SECS), || !process_alive(pid)) {
        send_signal(pid, Signal::Kill);
    }
}
