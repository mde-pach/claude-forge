//! `Running`: a command started in the background, its output captured as it comes. A test waits for a condition
//! (a marker in the output, a file appearing), sends it a signal, and then collects it as a [`Run`]. A `Running`
//! that is dropped is killed, so nothing outlives its test.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::run::{Run, exit_code};

/// How long [`Running::finish`] waits for the process to end before killing it and failing.
pub const FINISH_SECS: u64 = 120;

/// A signal to send to a running process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    /// SIGINT (Ctrl-C).
    Int,
    /// SIGTERM.
    Term,
    /// SIGHUP.
    Hup,
    /// SIGKILL.
    Kill,
}

impl Signal {
    /// The signal's name, as `kill -s` takes it.
    pub fn name(self) -> &'static str {
        match self {
            Signal::Int => "INT",
            Signal::Term => "TERM",
            Signal::Hup => "HUP",
            Signal::Kill => "KILL",
        }
    }
}

/// Sends `signal` to process `pid` with the system's `kill`. Whether it was delivered.
pub fn send_signal(pid: u32, signal: Signal) -> bool {
    Command::new("kill")
        .args(["-s", signal.name()])
        .arg(pid.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Whether a process `pid` exists (`kill -0`).
pub fn process_alive(pid: u32) -> bool {
    Command::new("kill")
        .arg("-0")
        .arg(pid.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// A buffer a reader thread fills.
type Buffer = Arc<Mutex<Vec<u8>>>;

fn text_of(buffer: &Buffer) -> String {
    String::from_utf8_lossy(&buffer.lock().unwrap_or_else(|e| e.into_inner())).into_owned()
}

/// Copies everything `source` gives into `buffer` until it ends.
fn pump(mut source: impl Read + Send + 'static, buffer: Buffer) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let mut chunk = [0u8; 8192];
        loop {
            match source.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => buffer
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .extend_from_slice(&chunk[..n]),
            }
        }
    })
}

/// Waits up to two seconds for reader threads to drain what the ended process left in its pipes. A grandchild that
/// keeps a pipe open (a detached server) never ends a reader: it is left behind, not waited for.
fn drain(readers: &mut Vec<JoinHandle<()>>) {
    let end = Instant::now() + Duration::from_secs(2);
    while readers.iter().any(|r| !r.is_finished()) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
    for reader in std::mem::take(readers) {
        if reader.is_finished() {
            let _ = reader.join();
        }
    }
}

/// A process started in the background, stdout and stderr captured. See [`crate::Forge::spawn`].
///
/// ```ignore
/// let running = p.forge_cmd().args(["check", "--changed"]).spawn();
/// running.wait_for_file(&p.path("started"), 60).interrupt();
/// running.finish().exit(2);
/// ```
pub struct Running {
    shown: String,
    child: Option<Child>,
    stdout: Buffer,
    stderr: Buffer,
    readers: Vec<JoinHandle<()>>,
}

impl Running {
    /// Starts `cmd` with `stdin` written then closed (no stdin when None).
    pub(crate) fn start(mut cmd: Command, stdin: Option<Vec<u8>>, shown: String) -> Running {
        cmd.stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
        let mut child = cmd
            .spawn()
            .unwrap_or_else(|e| panic!("cannot start `{shown}`: {e}"));
        if let (Some(input), Some(mut pipe)) = (stdin, child.stdin.take()) {
            std::thread::spawn(move || {
                let _ = pipe.write_all(&input);
            });
        }
        let stdout = Buffer::default();
        let stderr = Buffer::default();
        let mut readers = Vec::new();
        if let Some(out) = child.stdout.take() {
            readers.push(pump(out, Arc::clone(&stdout)));
        }
        if let Some(err) = child.stderr.take() {
            readers.push(pump(err, Arc::clone(&stderr)));
        }
        Running {
            shown,
            child: Some(child),
            stdout,
            stderr,
            readers,
        }
    }

    /// The process id.
    pub fn pid(&self) -> u32 {
        self.child.as_ref().map_or(0, Child::id)
    }

    /// Everything on stdout so far.
    pub fn stdout(&self) -> String {
        text_of(&self.stdout)
    }

    /// Everything on stderr so far.
    pub fn stderr(&self) -> String {
        text_of(&self.stderr)
    }

    /// Whether the process is still running.
    pub fn is_running(&mut self) -> bool {
        self.child
            .as_mut()
            .is_some_and(|c| c.try_wait().ok().flatten().is_none())
    }

    /// Whether the process ended within `wait`.
    pub fn exited_within(&mut self, wait: Duration) -> bool {
        let end = Instant::now() + wait;
        while Instant::now() < end {
            if !self.is_running() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        !self.is_running()
    }

    /// Waits up to `secs` for `cond`; panics, showing the output so far, when it never holds.
    #[track_caller]
    pub fn wait_for(&mut self, what: &str, secs: u64, mut cond: impl FnMut() -> bool) -> &mut Self {
        let end = Instant::now() + Duration::from_secs(secs);
        loop {
            if cond() {
                return self;
            }
            if Instant::now() >= end {
                let running = self.is_running();
                panic!(
                    "`{}`: {what} did not happen within {secs} s (the process is {})\n--- stdout\n{}\n--- stderr\n{}",
                    self.shown,
                    if running { "still running" } else { "gone" },
                    self.stdout(),
                    self.stderr()
                );
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Waits up to `secs` for `text` on stdout or stderr.
    #[track_caller]
    pub fn wait_for_output(&mut self, text: &str, secs: u64) -> &mut Self {
        let (out, err) = (Arc::clone(&self.stdout), Arc::clone(&self.stderr));
        self.wait_for(&format!("output {text:?}"), secs, || {
            text_of(&out).contains(text) || text_of(&err).contains(text)
        })
    }

    /// Waits up to `secs` for `path` to exist.
    #[track_caller]
    pub fn wait_for_file(&mut self, path: &Path, secs: u64) -> &mut Self {
        self.wait_for(&format!("{} appearing", path.display()), secs, || {
            path.exists()
        })
    }

    /// Sends `signal` to the process.
    #[track_caller]
    pub fn signal(&mut self, signal: Signal) -> &mut Self {
        let pid = self.pid();
        assert!(
            send_signal(pid, signal),
            "cannot send SIG{} to `{}` ({pid})",
            signal.name(),
            self.shown
        );
        self
    }

    /// Sends SIGINT, as Ctrl-C would.
    #[track_caller]
    pub fn interrupt(&mut self) -> &mut Self {
        self.signal(Signal::Int)
    }

    /// Sends SIGTERM.
    #[track_caller]
    pub fn terminate(&mut self) -> &mut Self {
        self.signal(Signal::Term)
    }

    /// Waits for the process to end (at most [`FINISH_SECS`]) and returns what it did.
    #[track_caller]
    pub fn finish(self) -> Run {
        self.finish_within(Duration::from_secs(FINISH_SECS))
    }

    /// Waits at most `wait` for the process to end and returns what it did; kills it and panics when it does not.
    #[track_caller]
    pub fn finish_within(mut self, wait: Duration) -> Run {
        if !self.exited_within(wait) {
            let _ = self.child.as_mut().map(Child::kill);
            panic!(
                "`{}` did not end within {wait:?}; killed\n--- stdout\n{}\n--- stderr\n{}",
                self.shown,
                self.stdout(),
                self.stderr()
            );
        }
        let status = self
            .child
            .take()
            .and_then(|mut c| c.wait().ok())
            .unwrap_or_else(|| panic!("cannot wait for `{}`", self.shown));
        drain(&mut self.readers);
        Run {
            command: self.shown.clone(),
            code: exit_code(status),
            stdout: self.stdout(),
            stderr: self.stderr(),
        }
    }

    /// Kills the process (SIGKILL) and returns what it did until then.
    pub fn kill(mut self) -> Run {
        let status = self.child.take().and_then(|mut c| {
            let _ = c.kill();
            c.wait().ok()
        });
        drain(&mut self.readers);
        Run {
            command: self.shown.clone(),
            code: status.map_or(-1, exit_code),
            stdout: self.stdout(),
            stderr: self.stderr(),
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
