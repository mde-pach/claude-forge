//! Running processes: the one place Forge starts another program.
//!
//! An [`Invocation`] says everything about a run: program, arguments, working directory, environment changes over
//! Forge's own environment snapshot, standard input, timeout and colour policy. [`Proc::run`] runs it in its own
//! process group, captures stdout and stderr, and on timeout kills the whole group. [`Proc::spawn_piped`] starts a
//! long-lived child (a server) whose standard streams the caller holds for its whole life.

mod capture;
mod watch;

use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use rustix::process::Signal;

use super::clock::Clock;
use crate::world::env::Env;
use capture::Captured;
use watch::Watched;

pub use watch::{reap, watch_groups};

/// A process could not be run at all.
#[derive(Debug, thiserror::Error)]
pub enum ProcError {
    /// The program could not be started (missing, not executable, bad working directory).
    #[error("cannot run {program}: {source}")]
    Spawn {
        /// The program.
        program: String,
        /// Why.
        #[source]
        source: std::io::Error,
    },
    /// Waiting for the process failed.
    #[error("lost track of {program}: {source}")]
    Wait {
        /// The program.
        program: String,
        /// Why.
        #[source]
        source: std::io::Error,
    },
}

/// What the child reads on standard input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stdin {
    /// `/dev/null`.
    Null,
    /// These bytes, then end of file.
    Bytes(Vec<u8>),
}

/// The colour policy of a child: tools' output is parsed or shown inside other text, so colour is off unless asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colour {
    /// `NO_COLOR=1`, and `FORCE_COLOR`, `CLICOLOR_FORCE` removed (the default).
    Off,
    /// The environment's own colour variables are left as they are.
    Inherit,
}

/// One run of a program, built with chained calls.
#[derive(Debug, Clone)]
pub struct Invocation {
    program: PathBuf,
    args: Vec<OsString>,
    cwd: Option<PathBuf>,
    set: Vec<(OsString, OsString)>,
    unset: Vec<OsString>,
    stdin: Stdin,
    timeout: Option<Duration>,
    colour: Colour,
}

impl Invocation {
    /// Runs `program` (a path, or a name looked up in the child's `PATH`) with no arguments, stdin null, no timeout,
    /// colour off, in Forge's working directory.
    pub fn new(program: impl Into<PathBuf>) -> Invocation {
        Invocation {
            program: program.into(),
            args: Vec::new(),
            cwd: None,
            set: Vec::new(),
            unset: Vec::new(),
            stdin: Stdin::Null,
            timeout: None,
            colour: Colour::Off,
        }
    }

    /// Adds an argument.
    pub fn arg(mut self, arg: impl AsRef<OsStr>) -> Invocation {
        self.args.push(arg.as_ref().to_owned());
        self
    }

    /// Adds arguments.
    pub fn args<I, S>(mut self, args: I) -> Invocation
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        self.args.extend(args.into_iter().map(|a| a.as_ref().to_owned()));
        self
    }

    /// Runs in `dir`.
    pub fn cwd(mut self, dir: impl Into<PathBuf>) -> Invocation {
        self.cwd = Some(dir.into());
        self
    }

    /// Sets a variable in the child's environment.
    pub fn env(mut self, name: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> Invocation {
        let name = name.as_ref().to_owned();
        self.unset.retain(|n| *n != name);
        self.set.push((name, value.as_ref().to_owned()));
        self
    }

    /// Removes a variable from the child's environment.
    pub fn env_remove(mut self, name: impl AsRef<OsStr>) -> Invocation {
        let name = name.as_ref().to_owned();
        self.set.retain(|(n, _)| *n != name);
        self.unset.push(name);
        self
    }

    /// Sets each of `variables` in the child's environment, or removes it where it has no value.
    pub fn variables<'v>(self, variables: impl IntoIterator<Item = (&'v String, &'v Option<String>)>) -> Invocation {
        variables.into_iter().fold(self, |inv, (name, value)| match value {
            Some(value) => inv.env(name, value),
            None => inv.env_remove(name),
        })
    }

    /// Feeds these bytes on standard input.
    pub fn stdin(mut self, bytes: impl Into<Vec<u8>>) -> Invocation {
        self.stdin = Stdin::Bytes(bytes.into());
        self
    }

    /// Kills the process group after `limit`.
    pub fn timeout(mut self, limit: Duration) -> Invocation {
        self.timeout = Some(limit);
        self
    }

    /// Sets the colour policy.
    pub fn colour(mut self, colour: Colour) -> Invocation {
        self.colour = colour;
        self
    }

    /// The program.
    pub fn program(&self) -> &Path {
        &self.program
    }

    /// The command line for a person to read (`program arg …`, shell-quoted).
    pub fn display(&self) -> String {
        std::iter::once(self.program.to_string_lossy())
            .chain(self.args.iter().map(|a| a.to_string_lossy()))
            .map(|w| crate::shell::quote(&w))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// How a process ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitStatus {
    /// It exited with this code.
    Exited(i32),
    /// A signal ended it.
    Signalled(i32),
    /// It ran past its timeout; its process group was killed.
    TimedOut,
}

impl ExitStatus {
    /// Whether it exited with code 0.
    pub fn success(self) -> bool {
        self == ExitStatus::Exited(0)
    }
}

/// What a finished run gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcOutput {
    /// How it ended.
    pub status: ExitStatus,
    /// Its standard output (what it wrote before the kill, after a timeout).
    pub stdout: Vec<u8>,
    /// Its standard error.
    pub stderr: Vec<u8>,
    /// When it started.
    pub began: SystemTime,
    /// How long it ran.
    pub took: Duration,
}

impl ProcOutput {
    /// Standard output as text (invalid UTF-8 replaced).
    pub fn stdout_text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    /// Standard error as text (invalid UTF-8 replaced).
    pub fn stderr_text(&self) -> String {
        String::from_utf8_lossy(&self.stderr).into_owned()
    }
}

/// Which process group a child runs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Group {
    /// Its own, so a timeout can kill everything it started.
    Own,
    /// The caller's (an `exec` replacing this process).
    Caller,
}

/// The process runner. Children get Forge's environment snapshot, changed by each invocation; never the live one.
#[derive(Debug, Clone)]
pub struct Proc {
    env: Env,
    /// The process groups of the children [`Proc::run`] is waiting for, shared by every clone.
    running: Arc<Mutex<Vec<u32>>>,
}

impl Proc {
    /// A runner whose children inherit `env`.
    pub fn new(env: &Env) -> Proc {
        Proc { env: env.clone(), running: Arc::default() }
    }

    /// The variables its children inherit.
    pub fn inherited(&self) -> &Env {
        &self.env
    }

    /// Kills the process group of every child [`Proc::run`] is waiting for (an interrupt, 08.38).
    pub fn kill_running(&self) {
        if let Ok(groups) = self.running.lock() {
            groups.iter().copied().for_each(kill_group);
        }
    }

    fn command(&self, inv: &Invocation, group: Group) -> Command {
        #[expect(clippy::disallowed_methods, reason = "the Proc port is the one place processes start")]
        let mut cmd = Command::new(&inv.program);
        cmd.args(&inv.args).env_clear().envs(self.env.vars());
        if inv.colour == Colour::Off {
            cmd.env("NO_COLOR", "1").env_remove("FORCE_COLOR").env_remove("CLICOLOR_FORCE");
        }
        for n in &inv.unset {
            cmd.env_remove(n);
        }
        for (n, v) in &inv.set {
            cmd.env(n, v);
        }
        if let Some(d) = inv.cwd.as_deref().or(self.env.cwd()) {
            cmd.current_dir(d);
        }
        if group == Group::Own {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        cmd
    }

    fn spawn_error(inv: &Invocation, source: std::io::Error) -> ProcError {
        ProcError::Spawn { program: inv.program.display().to_string(), source }
    }

    /// Starts `cmd`. A program another thread has just written can be briefly "busy" (ETXTBSY): a child that thread
    /// started holds the written file open until it execs. Its start is tried again until that child has.
    fn spawn(cmd: &mut Command, inv: &Invocation) -> Result<Child, ProcError> {
        let mut tries = 0;
        loop {
            match cmd.spawn() {
                Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && tries < 20 => {
                    tries += 1;
                    thread::sleep(Duration::from_millis(10 * tries));
                }
                other => return other.map_err(|e| Self::spawn_error(inv, e)),
            }
        }
    }

    /// Runs `inv` to its end (or its timeout) and captures its output.
    pub fn run(&self, inv: &Invocation) -> Result<ProcOutput, ProcError> {
        let (began, started) = (Clock.now(), Instant::now());
        let mut cmd = self.command(inv, Group::Own);
        cmd.stdin(match inv.stdin {
            Stdin::Null => Stdio::null(),
            Stdin::Bytes(_) => Stdio::piped(),
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
        let mut child = Self::spawn(&mut cmd, inv)?;
        let _watched = Watched::new(child.id());
        if let (Stdin::Bytes(bytes), Some(mut pipe)) = (&inv.stdin, child.stdin.take()) {
            let bytes = bytes.clone();
            thread::spawn(move || {
                let _ = pipe.write_all(&bytes);
            });
        }
        let captured = Captured::of(&mut child);
        let deadline = inv.timeout.map(|t| started + t);
        let status = self
            .end_of(&mut child, deadline)
            .map_err(|source| ProcError::Wait { program: inv.program.display().to_string(), source })?;
        // The streams end when every holder of the pipes exits; a grandchild left running can hold them open, so
        // the deadline bounds this wait too.
        if status != ExitStatus::TimedOut {
            captured.wait(deadline);
        }
        let (stdout, stderr) = captured.take();
        let out = ProcOutput { status, stdout, stderr, began, took: started.elapsed() };
        self.log(inv, &out);
        Ok(out)
    }

    /// Waits for `child` until `deadline`, one of the [`Proc::kill_running`] children meanwhile: how it ended. One
    /// still running then is stopped as a person would, then killed.
    fn end_of(&self, child: &mut Child, deadline: Option<Instant>) -> std::io::Result<ExitStatus> {
        let group = child.id();
        if let Ok(mut groups) = self.running.lock() {
            groups.push(group);
        }
        let waited = wait(child, deadline);
        if matches!(waited, Ok(None)) {
            // a test program ends the services it started
            signal_group(group, Signal::INT);
            let _ = wait(child, Some(Instant::now() + STOP_GRACE));
        }
        if !matches!(waited, Ok(Some(_))) {
            end(child);
        }
        if let Ok(mut groups) = self.running.lock() {
            groups.retain(|g| *g != group);
        }
        Ok(waited?.unwrap_or(ExitStatus::TimedOut))
    }

    /// Notes the run in the debug log.
    fn log(&self, inv: &Invocation, out: &ProcOutput) {
        let failed = out.status != ExitStatus::Exited(0);
        let text = |b: &[u8]| failed.then(|| String::from_utf8_lossy(b).into_owned());
        super::debug::log(
            self.env.debug_log().as_deref(),
            serde_json::json!({
                "ran": inv.program.to_string_lossy(),
                "args": inv.args.iter().map(|a| a.to_string_lossy()).collect::<Vec<_>>(),
                "cwd": inv.cwd.as_deref().or(self.env.cwd()).map(|d| d.to_string_lossy()),
                "exit": format!("{:?}", out.status),
                "ms": out.took.as_millis(),
                "stdout_bytes": out.stdout.len(),
                "stderr_bytes": out.stderr.len(),
                // what a failure said, in full: a note shows only its reason (06.73)
                "stdout": text(&out.stdout),
                "stderr": text(&out.stderr),
            }),
        );
    }

    /// Starts `inv` detached (spec 12): its own process group, stdio on `/dev/null`, not waited for by the caller.
    /// Returns its process id.
    pub fn spawn_detached(&self, inv: &Invocation) -> Result<u32, ProcError> {
        let mut cmd = self.command(inv, Group::Own);
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let mut child = Self::spawn(&mut cmd, inv)?;
        let pid = child.id();
        // Reaped while this process lives; re-parented when it exits.
        thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(pid)
    }

    /// Starts `inv` as a long-lived child with piped stdin, stdout and stderr, in its own process group. The
    /// invocation's stdin bytes and timeout do not apply: the caller writes and ends it. Dropping the
    /// [`PipedChild`] kills its group.
    pub fn spawn_piped(&self, inv: &Invocation) -> Result<PipedChild, ProcError> {
        let mut cmd = self.command(inv, Group::Own);
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = Self::spawn(&mut cmd, inv)?;
        Ok(PipedChild {
            _watched: Watched::new(child.id()),
            stdin: child.stdin.take(),
            stdout: child.stdout.take(),
            stderr: child.stderr.take(),
            child,
            ended: false,
            program: inv.program.display().to_string(),
        })
    }

    /// Replaces this process with `inv` (the version launcher, spec 12), standard streams inherited. Returns only on
    /// failure.
    pub fn exec(&self, inv: &Invocation) -> ProcError {
        use std::os::unix::process::CommandExt;
        // The launched binary stays in the caller's process group, so a terminal's signals still reach it.
        let mut cmd = self.command(inv, Group::Caller);
        Self::spawn_error(inv, cmd.exec())
    }
}

/// A long-lived child started by [`Proc::spawn_piped`]: its standard streams (each taken once), and its process.
/// Killed with its process group when dropped, unless it has already been seen to exit.
#[derive(Debug)]
pub struct PipedChild {
    child: Child,
    /// Dropped after the child is killed or seen to exit (fields drop after [`Drop::drop`]).
    _watched: Watched,
    stdin: Option<ChildStdin>,
    stdout: Option<ChildStdout>,
    stderr: Option<ChildStderr>,
    ended: bool,
    program: String,
}

impl PipedChild {
    /// Its standard input; `None` once taken.
    pub fn take_stdin(&mut self) -> Option<ChildStdin> {
        self.stdin.take()
    }

    /// Its standard output; `None` once taken.
    pub fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.stdout.take()
    }

    /// Its standard error; `None` once taken.
    pub fn take_stderr(&mut self) -> Option<ChildStderr> {
        self.stderr.take()
    }

    /// How it ended, reaping it, or `None` while it runs.
    pub fn try_wait(&mut self) -> Result<Option<ExitStatus>, ProcError> {
        match self.child.try_wait() {
            Ok(Some(s)) => {
                self.ended = true;
                Ok(Some(status_of(s)))
            }
            Ok(None) => Ok(None),
            Err(source) => Err(ProcError::Wait { program: self.program.clone(), source }),
        }
    }

    /// Kills its whole process group and reaps it.
    pub fn kill(&mut self) {
        if !self.ended {
            end(&mut self.child);
            self.ended = true;
        }
    }
}

impl Drop for PipedChild {
    fn drop(&mut self) {
        self.kill();
    }
}

/// How long a run stopped at its timeout has to end by itself (08.31).
const STOP_GRACE: Duration = Duration::from_secs(5);

/// Sends SIGKILL to the process group `pid` leads.
pub fn kill_group(pid: u32) {
    signal_group(pid, Signal::KILL);
}

/// Sends `signal` to the process group `pid` leads. A group already gone needs nothing.
fn signal_group(pid: u32, signal: Signal) {
    if let Some(pid) = i32::try_from(pid).ok().and_then(rustix::process::Pid::from_raw) {
        let _ = rustix::process::kill_process_group(pid, signal);
    }
}

/// Kills the child's whole process group, then reaps the child.
fn end(child: &mut Child) {
    kill_group(child.id());
    let _ = child.kill();
    let _ = child.wait();
}

/// Waits for the child until `deadline`; `Ok(None)` when it is still running then.
fn wait(child: &mut Child, deadline: Option<Instant>) -> std::io::Result<Option<ExitStatus>> {
    let Some(deadline) = deadline else {
        return child.wait().map(|s| Some(status_of(s)));
    };
    let mut pause = Duration::from_micros(200);
    loop {
        if let Some(s) = child.try_wait()? {
            return Ok(Some(status_of(s)));
        }
        let now = Instant::now();
        if now >= deadline {
            return Ok(None);
        }
        thread::sleep(pause.min(deadline - now));
        pause = (pause * 2).min(Duration::from_millis(10));
    }
}

fn status_of(s: std::process::ExitStatus) -> ExitStatus {
    use std::os::unix::process::ExitStatusExt;
    match (s.code(), s.signal()) {
        (Some(c), _) => ExitStatus::Exited(c),
        (None, Some(sig)) => ExitStatus::Signalled(sig),
        (None, None) => ExitStatus::Exited(-1),
    }
}
