//! A supervised child with piped standard streams (a language server, an MCP server), the one relay every server
//! kind sits on: started through forge-core's [`Proc::spawn_piped`], its stderr forwarded where the supervisor wants
//! it, its messages read on a thread of their own, its input written in its framing, and ended gracefully.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::ChildStdin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use forge_core::world::proc::{Invocation, PipedChild, Proc, ProcError};

use crate::rpc::read_body;

/// Where a supervised child's standard error goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stderr {
    /// Appended to this log (06.122).
    Log(PathBuf),
    /// This process's own (an MCP server's, which Claude Code keeps in its MCP log).
    Inherit,
}

/// How messages are delimited on a stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Framing {
    /// `Content-Length` frames (LSP).
    Frame,
    /// One message per line.
    Line,
}

impl Stderr {
    /// Where to copy the child's standard error to (nowhere when the log cannot be opened).
    fn writer(self) -> Box<dyn Write + Send> {
        match self {
            Stderr::Inherit => Box::new(std::io::stderr()),
            Stderr::Log(path) => match forge_core::fs::open_append(&path) {
                Ok(f) => Box::new(f),
                Err(_) => Box::new(std::io::sink()),
            },
        }
    }
}

impl Framing {
    /// Writes one message.
    pub(crate) fn write(self, w: &mut impl Write, body: &str) -> std::io::Result<()> {
        let framed = match self {
            Framing::Frame => format!("Content-Length: {}\r\n\r\n{body}", body.len()),
            Framing::Line => format!("{body}\n"),
        };
        w.write_all(framed.as_bytes())?;
        w.flush()
    }

    /// The next message of `r`; `None` at its end or on an error.
    fn read(self, r: &mut impl BufRead) -> Option<String> {
        match self {
            Framing::Frame => read_body(r).ok().flatten().map(|b| String::from_utf8_lossy(&b).into_owned()),
            Framing::Line => {
                let mut line = String::new();
                let n = r.read_line(&mut line).ok()?;
                (n > 0).then(|| line.trim_end_matches(['\n', '\r']).to_owned())
            }
        }
    }
}

/// A child's standard input, shared with its reader: messages written in its framing.
#[derive(Debug, Clone)]
pub struct Input {
    stdin: Arc<Mutex<Option<ChildStdin>>>,
    framing: Framing,
}

impl Input {
    /// Writes one message; `false` when the child's input is gone.
    pub fn send(&self, body: &str) -> bool {
        let Ok(mut guard) = self.stdin.lock() else {
            return false;
        };
        let Some(w) = guard.as_mut() else {
            return false;
        };
        self.framing.write(w, body).is_ok()
    }

    fn close(&self) {
        if let Ok(mut guard) = self.stdin.lock() {
            guard.take();
        }
    }
}

/// How a child is started.
pub struct Spawn<'a> {
    /// The process runner.
    pub proc: &'a Proc,
    /// The command line.
    pub invocation: &'a Invocation,
    /// Where its stderr goes.
    pub stderr: Stderr,
    /// How messages to it are delimited.
    pub writes: Framing,
    /// How messages from it are delimited.
    pub reads: Framing,
}

/// A started child: its input and its process (its group killed when dropped).
#[derive(Debug)]
pub struct Child {
    /// Its input.
    pub input: Input,
    process: Mutex<PipedChild>,
}

impl Child {
    /// Starts the child. Each message it writes is handed to `on_message`, on a thread of its own, until that returns
    /// `false` or its output ends; then `on_end` runs.
    pub fn start(
        spawn: Spawn<'_>,
        mut on_message: impl FnMut(&Input, String) -> bool + Send + 'static,
        on_end: impl FnOnce() + Send + 'static,
    ) -> Result<Child, ProcError> {
        let mut process = spawn.proc.spawn_piped(spawn.invocation)?;
        let (Some(stdin), Some(stdout)) = (process.take_stdin(), process.take_stdout()) else {
            let source = std::io::Error::other("its standard streams were not piped");
            return Err(ProcError::Spawn { program: spawn.invocation.program().display().to_string(), source });
        };
        if let Some(mut from) = process.take_stderr() {
            let mut to = spawn.stderr.writer();
            std::thread::spawn(move || {
                let _ = std::io::copy(&mut from, &mut to);
            });
        }
        let input = Input { stdin: Arc::new(Mutex::new(Some(stdin))), framing: spawn.writes };
        let (reader, reads) = (input.clone(), spawn.reads);
        std::thread::spawn(move || {
            let mut r = BufReader::new(stdout);
            while let Some(m) = reads.read(&mut r) {
                if !on_message(&reader, m) {
                    break;
                }
            }
            on_end();
        });
        Ok(Child { input, process: Mutex::new(process) })
    }

    /// Whether it has exited (reaped when it has; a lost child counts as exited).
    pub fn exited(&self) -> bool {
        self.process.lock().map_or(true, |mut p| !matches!(p.try_wait(), Ok(None)))
    }

    /// Ends it: its input closed, up to `grace` to exit by itself, then its group killed.
    pub fn end(&self, grace: Duration, poll: Duration) {
        self.input.close();
        let until = Instant::now() + grace;
        while Instant::now() < until {
            if self.exited() {
                return;
            }
            std::thread::sleep(poll);
        }
        if let Ok(mut p) = self.process.lock() {
            p.kill();
        }
    }
}
