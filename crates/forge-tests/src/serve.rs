//! `Served`: `claude-forge serve <…>` running in the background for one test (06 "Servers"), and talking to its
//! socket. Always stopped when the test ends: dropping it kills the process.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::process::Running;
use crate::project::Project;
use crate::run::Run;

/// How long a server is given to answer on its socket: the start wait of 06.117.
pub const START_SECS: u64 = 60;

/// `claude-forge serve <args>` started by [`Project::serve`], with `CLAUDE_PROJECT_DIR` set to the project.
pub struct Served<'p> {
    project: &'p Project,
    running: Running,
}

impl Project {
    /// Starts `claude-forge serve <args>` in the background (e.g. `["types"]`, `["lsp", "python", "--hub"]`).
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
        Served {
            project: self,
            running,
        }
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

    /// Waits up to [`START_SECS`] for the root unit's type service socket (06.124) to accept a connection.
    #[track_caller]
    pub fn types_socket(&mut self) -> PathBuf {
        let project = self.project;
        let mut found = None;
        self.running.wait_for("the type service's socket answering", START_SECS, || {
            found = project
                .types_socket()
                .filter(|sock| UnixStream::connect(sock).is_ok());
            found.is_some()
        });
        found.unwrap_or_else(|| panic!("no type service socket"))
    }

    /// Waits up to [`START_SECS`] for the socket at `path` to accept a connection.
    #[track_caller]
    pub fn socket_at(&mut self, path: &Path) -> PathBuf {
        self.running
            .wait_for(&format!("{} answering", path.display()), START_SECS, || {
                UnixStream::connect(path).is_ok()
            });
        path.to_path_buf()
    }

    /// Stops the server (SIGTERM, then SIGKILL after 10 s) and returns what it did.
    pub fn stop(mut self) -> Run {
        self.running.terminate();
        if self.running.exited_within(Duration::from_secs(10)) {
            self.running.finish()
        } else {
            self.running.kill()
        }
    }
}

/// Sends `lines` on one connection to the socket at `sock` and reads one JSON answer line per request (each within
/// [`START_SECS`]).
#[track_caller]
pub fn ask_socket(sock: &Path, lines: &[&str]) -> Vec<Value> {
    let stream = UnixStream::connect(sock)
        .unwrap_or_else(|e| panic!("{} accepts no connection: {e}", sock.display()));
    stream
        .set_read_timeout(Some(Duration::from_secs(START_SECS)))
        .unwrap_or_else(|e| panic!("{e}"));
    let mut writer = stream.try_clone().unwrap_or_else(|e| panic!("{e}"));
    let mut reader = BufReader::new(stream);
    lines
        .iter()
        .map(|line| {
            writer
                .write_all(format!("{line}\n").as_bytes())
                .unwrap_or_else(|e| panic!("cannot send {line:?}: {e}"));
            let mut answer = String::new();
            reader
                .read_line(&mut answer)
                .unwrap_or_else(|e| panic!("no answer to {line:?}: {e}"));
            serde_json::from_str(answer.trim())
                .unwrap_or_else(|e| panic!("not JSON ({e}): {answer}"))
        })
        .collect()
}

/// Waits up to `secs` for a socket at `path` to accept a connection; whether it did.
pub fn socket_answers(path: &Path, secs: u64) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        if UnixStream::connect(path).is_ok() {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}
