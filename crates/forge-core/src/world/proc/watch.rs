//! The watcher of the process groups Forge starts (08.68): a program of its own, which kills those still running when
//! this process ends, however it ends.

use std::collections::BTreeSet;
use std::io::{BufRead, PipeWriter, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::thread;

use super::kill_group;
use crate::world::env::Env;

/// This process's watcher of the process groups it starts (08.68): set up by the binary, started with the first
/// group.
static WATCHER: OnceLock<Watcher> = OnceLock::new();

/// The watcher: the program that runs it, the environment it gets, and the pipe it reads once started.
struct Watcher {
    program: PathBuf,
    env: Env,
    pipe: Mutex<Pipe>,
}

/// The watcher's pipe: not yet started, open, or not to be tried again.
enum Pipe {
    Unstarted,
    Open(PipeWriter),
    Failed,
}

/// Has the process groups this process starts watched by `program reap` (08.68), with `env` (a snapshot, as every
/// child gets). Without it, as in a library or a test of one, no group is watched.
pub fn watch_groups(program: PathBuf, env: &Env) {
    let _ = WATCHER.set(Watcher { program, env: env.clone(), pipe: Mutex::new(Pipe::Unstarted) });
}

impl Watcher {
    /// Starts the watcher when it has not started.
    fn ready(&self) {
        if let Ok(mut pipe) = self.pipe.lock()
            && matches!(*pipe, Pipe::Unstarted)
        {
            *pipe = self.start().map_or(Pipe::Failed, Pipe::Open);
        }
    }

    /// Writes one line to the watcher, once started.
    fn tell(&self, line: &str) {
        let Ok(mut pipe) = self.pipe.lock() else { return };
        if let Pipe::Open(w) = &mut *pipe
            && w.write_all(line.as_bytes()).is_err()
        {
            *pipe = Pipe::Failed;
        }
    }

    /// Starts the watcher in its own process group, reading the pipe whose writing end only this process holds
    /// (both ends close on exec): it reads the end of the pipe when this process ends, however it ends.
    fn start(&self) -> Option<PipeWriter> {
        use std::os::unix::process::CommandExt;
        let (reader, writer) = std::io::pipe().ok()?;
        #[expect(clippy::disallowed_methods, reason = "the Proc port is the one place processes start")]
        let mut cmd = Command::new(&self.program);
        cmd.arg("reap")
            .env_clear()
            .envs(self.env.vars())
            .current_dir("/")
            .stdin(reader)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0);
        let mut child = cmd.spawn().ok()?;
        thread::spawn(move || {
            let _ = child.wait();
        });
        Some(writer)
    }
}

/// A process group the watcher knows of, from its start until this is dropped (its process ended or was killed).
#[derive(Debug)]
pub(super) struct Watched(u32);

impl Watched {
    /// The child `spawn` starts in a group of its own, watched: the watcher runs before the child does, so nothing of
    /// Forge's own start is between the child's and its being known.
    pub(super) fn start<E>(spawn: impl FnOnce() -> Result<Child, E>) -> Result<(Child, Watched), E> {
        let watcher = WATCHER.get();
        if let Some(w) = watcher {
            w.ready();
        }
        let child = spawn()?;
        if let Some(w) = watcher {
            w.tell(&format!("+{}\n", child.id()));
        }
        let watched = Watched(child.id());
        Ok((child, watched))
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        if let Some(w) = WATCHER.get() {
            w.tell(&format!("-{}\n", self.0));
        }
    }
}

/// The watcher itself (`forge reap`, 08.68): reads `+<group>` and `-<group>` lines until the end of `input`, the
/// end of the Forge process that started it, then kills every group still named.
pub fn reap(input: impl BufRead) {
    let mut groups = BTreeSet::new();
    for line in input.lines() {
        let Ok(line) = line else { break };
        let (sign, group) = line.split_at_checked(1).unwrap_or_default();
        match (sign, group.parse::<u32>()) {
            ("+", Ok(g)) => {
                groups.insert(g);
            }
            ("-", Ok(g)) => {
                groups.remove(&g);
            }
            _ => {}
        }
    }
    groups.into_iter().for_each(kill_group);
}
