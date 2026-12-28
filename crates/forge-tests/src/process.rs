//! `Running`: a command started in the background, its output captured as it comes. A test waits for a condition
//! (a marker in the output, a file appearing), sends it a signal, and then collects it as a [`Run`]. A `Running`
//! that is dropped is ended, so nothing outlives its test.

use std::io::{BufReader, Read, Write};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub use rustix::process::Signal;
use serde_json::Value;

use crate::project::Project;
use crate::run::{Forge, Run};

/// How long [`Running::finish`] waits for the process to end before killing it and failing.
pub const FINISH_SECS: u64 = 120;

/// How long a process is given to end after SIGTERM before it is killed.
pub const STOP_SECS: u64 = 10;

/// Sends `signal` to process `pid`. Whether it was delivered.
pub fn send_signal(pid: u32, signal: Signal) -> bool {
    pid_of(pid).is_some_and(|pid| rustix::process::kill_process(pid, signal).is_ok())
}

/// Whether a process `pid` exists (signal 0).
pub fn process_alive(pid: u32) -> bool {
    pid_of(pid).is_some_and(|pid| rustix::process::test_kill_process(pid).is_ok())
}

/// The process `parent` started whose command line holds `command`, while it runs.
pub fn child_of(parent: u32, command: &str) -> Option<u32> {
    let mut pgrep = Command::new("pgrep");
    let out = pgrep.args(["-P", &parent.to_string(), "-f", command]).output().unwrap_or_else(|e| panic!("pgrep: {e}"));
    String::from_utf8_lossy(&out.stdout).lines().next()?.parse().ok()
}

fn pid_of(pid: u32) -> Option<rustix::process::Pid> {
    rustix::process::Pid::from_raw(i32::try_from(pid).ok()?)
}

/// Checks `f` every 20 ms for at most `wait`; whether it ever held. The one wait of the harness.
pub fn poll(wait: Duration, mut f: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + wait;
    loop {
        if f() {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Ends `child` as a person stopping it would, so that it stops what it started: SIGTERM, then SIGKILL when it still
/// runs after [`STOP_SECS`].
pub(crate) fn end(child: &mut Child) {
    let ended = |child: &mut Child| !matches!(child.try_wait(), Ok(None));
    if !ended(child) {
        send_signal(child.id(), Signal::TERM);
        if !poll(Duration::from_secs(STOP_SECS), || ended(child)) {
            let _ = child.kill();
        }
    }
    let _ = child.wait();
}

/// A server a test speaks to over its stdin and stdout ([`crate::lsp`], [`crate::mcp`]). Ended when dropped.
pub(crate) struct Piped {
    child: Child,
    /// Its stdin; `None` once closed.
    input: Option<ChildStdin>,
    /// The messages it wrote on stdout.
    pub(crate) messages: Receiver<Value>,
}

impl Piped {
    /// Starts `forge`, whose stdout a thread reads message by message with `read`, until it gives none.
    pub(crate) fn start(forge: Forge<'_>, read: fn(&mut BufReader<ChildStdout>) -> Option<Value>) -> Piped {
        let (mut cmd, shown, _) = forge.into_command();
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = cmd.spawn().unwrap_or_else(|e| panic!("cannot start `{shown}`: {e}"));
        let input = child.stdin.take().expect("piped stdin");
        let mut output = BufReader::new(child.stdout.take().expect("piped stdout"));
        let (tx, messages) = mpsc::channel();
        std::thread::spawn(move || while read(&mut output).is_some_and(|msg| tx.send(msg).is_ok()) {});
        Piped { child, input: Some(input), messages }
    }

    /// Its stdin.
    #[track_caller]
    pub(crate) fn input(&mut self) -> &mut ChildStdin {
        self.input.as_mut().expect("its stdin is open")
    }

    /// Closes its stdin, as a client that leaves; whether it then ends by itself within `secs`.
    pub(crate) fn ends_once_closed(&mut self, secs: u64) -> bool {
        self.input = None;
        poll(Duration::from_secs(secs), || matches!(self.child.try_wait(), Ok(Some(_))))
    }
}

impl Drop for Piped {
    fn drop(&mut self) {
        end(&mut self.child);
    }
}

/// Runs `cmd`, which must succeed; its stdout.
#[track_caller]
pub(crate) fn must_run(cmd: &mut Command) -> String {
    let out = cmd.output().unwrap_or_else(|e| panic!("cannot run {cmd:?}: {e}"));
    let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{cmd:?} failed ({}):\n{stdout}\n{stderr}", out.status);
    stdout.into_owned()
}

/// The exit code of an ended process: 128 + the signal when a signal ended it.
fn exit_code(status: ExitStatus) -> i32 {
    status.code().unwrap_or_else(|| 128 + status.signal().unwrap_or(0))
}

/// A buffer a reader thread fills.
pub(crate) type Buffer = Arc<Mutex<Vec<u8>>>;

pub(crate) fn text_of(buffer: &Buffer) -> String {
    String::from_utf8_lossy(&buffer.lock().unwrap_or_else(|e| e.into_inner())).into_owned()
}

/// Copies everything `source` gives into `buffer` until it ends.
pub(crate) fn pump(mut source: impl Read + Send + 'static, buffer: Buffer) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let mut chunk = [0u8; 8192];
        loop {
            match source.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => buffer.lock().unwrap_or_else(|e| e.into_inner()).extend_from_slice(&chunk[..n]),
            }
        }
    })
}

/// Waits up to two seconds for reader threads to drain what the ended process left in its pipes. A grandchild that
/// keeps a pipe open (a detached server) never ends a reader: it is left behind, not waited for.
pub(crate) fn drain(readers: &mut Vec<JoinHandle<()>>) {
    poll(Duration::from_secs(2), || readers.iter().all(JoinHandle::is_finished));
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
/// running.wait_for_file(&p.path("started"), 60).signal(Signal::INT);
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
    /// Starts `cmd` with `stdin` written then closed.
    pub(crate) fn start(mut cmd: Command, stdin: Vec<u8>, shown: String) -> Running {
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd.spawn().unwrap_or_else(|e| panic!("cannot start `{shown}`: {e}"));
        if let Some(mut pipe) = child.stdin.take() {
            // A thread writes stdin, so a child that writes before reading cannot deadlock against us; one that exits
            // without reading it closes the pipe, which is not an error of the test.
            std::thread::spawn(move || {
                let _ = pipe.write_all(&stdin);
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
        Running { shown, child: Some(child), stdout, stderr, readers }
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
        self.child.as_mut().is_some_and(|c| c.try_wait().ok().flatten().is_none())
    }

    /// Whether the process ended within `wait`.
    pub fn exited_within(&mut self, wait: Duration) -> bool {
        poll(wait, || !self.is_running())
    }

    /// Waits up to `secs` for `cond`; panics, showing the output so far, when it never holds.
    #[track_caller]
    pub fn wait_for(&mut self, what: &str, secs: u64, cond: impl FnMut() -> bool) -> &mut Self {
        if !poll(Duration::from_secs(secs), cond) {
            let state = if self.is_running() { "still running" } else { "gone" };
            panic!(
                "`{}`: {what} did not happen within {secs} s (the process is {state})\n--- stdout\n{}\n--- stderr\n{}",
                self.shown,
                self.stdout(),
                self.stderr()
            );
        }
        self
    }

    /// Waits up to `secs` for `path` to exist.
    #[track_caller]
    pub fn wait_for_file(&mut self, path: &Path, secs: u64) -> &mut Self {
        self.wait_for(&format!("{} appearing", path.display()), secs, || path.exists())
    }

    /// Sends `signal` to the process.
    #[track_caller]
    pub fn signal(&mut self, signal: Signal) -> &mut Self {
        let pid = self.pid();
        assert!(send_signal(pid, signal), "cannot send {signal:?} to `{}` ({pid})", self.shown);
        self
    }

    /// Waits for the process to end (at most [`FINISH_SECS`]) and returns what it did.
    #[track_caller]
    pub fn finish(self) -> Run {
        self.finish_within(Duration::from_secs(FINISH_SECS))
    }

    /// Waits at most `wait` for the process to end and returns what it did; ends it and panics when it does not.
    #[track_caller]
    pub fn finish_within(mut self, wait: Duration) -> Run {
        if !self.exited_within(wait) {
            panic!(
                "`{}` did not end within {wait:?}\n--- stdout\n{}\n--- stderr\n{}",
                self.shown,
                self.stdout(),
                self.stderr()
            );
        }
        self.done()
    }

    /// Waits, however long, for the process to end and its output to be whole, and returns what it did.
    #[track_caller]
    pub(crate) fn wait(mut self) -> Run {
        for reader in std::mem::take(&mut self.readers) {
            let _ = reader.join();
        }
        self.done()
    }

    /// Stops the process (SIGTERM, then SIGKILL after [`STOP_SECS`]) and returns what it did.
    #[track_caller]
    pub fn stop(mut self) -> Run {
        if let Some(child) = self.child.as_mut() {
            end(child);
        }
        self.done()
    }

    /// What the ended process did.
    #[track_caller]
    fn done(mut self) -> Run {
        let status = self
            .child
            .take()
            .and_then(|mut c| c.wait().ok())
            .unwrap_or_else(|| panic!("cannot wait for `{}`", self.shown));
        drain(&mut self.readers);
        Run { command: self.shown.clone(), code: exit_code(status), stdout: self.stdout(), stderr: self.stderr() }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            end(&mut child);
        }
    }
}

/// A shell action that writes its process id, then becomes a long sleep with that id: what a test interrupts, kills
/// or lets time out, and then looks for ([`Project::sleeper`]).
#[derive(Debug)]
pub struct Sleeper {
    /// The shell script.
    pub action: String,
    /// The file that holds the process id once the action runs.
    pub started: PathBuf,
}

impl Project {
    /// A [`Sleeper`] of this project's sandbox.
    pub fn sleeper(&self) -> Sleeper {
        let started = self.sandbox().join("started");
        let (s, w) = (started.display(), self.sandbox().join("started.tmp"));
        Sleeper { action: format!("echo $$ > {w} && mv {w} {s} && exec sleep 300", w = w.display()), started }
    }
}

impl Sleeper {
    /// The process id the action wrote.
    #[track_caller]
    pub fn pid(&self) -> u32 {
        let text = std::fs::read_to_string(&self.started)
            .unwrap_or_else(|e| panic!("the action never ran: no {}: {e}", self.started.display()));
        text.trim().parse().unwrap_or_else(|e| panic!("the action wrote no process id: {e}: {text:?}"))
    }

    /// Asserts the action's process ends within 10 seconds.
    #[track_caller]
    pub fn assert_stopped(&self) {
        let pid = self.pid();
        assert!(poll(Duration::from_secs(10), || !process_alive(pid)), "the action's process {pid} still runs");
    }
}
