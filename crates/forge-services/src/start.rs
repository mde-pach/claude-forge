//! The starter side of a socket server (the type service, the LSP hub): make sure the server with the wanted
//! fingerprint answers, starting it detached through `forge serve …` when it does not (06.114–06.116, R37).
//!
//! The socket is the truth; the server's supervision record (`<state>/<repo-id>/<server>.supervision.json`) keeps
//! what starters need between processes: a recent failure (retried after the wait), the restarts within the window,
//! a server that gave up. A server records itself `absent` when it stops on its own.

use std::path::{Path, PathBuf};
use std::time::Instant;

use forge_core::output::Note;
use forge_core::world::clock::Clock;
use forge_core::world::env::Switch;
use forge_core::world::proc::{Invocation, Proc};

use crate::control;
use crate::error::ServiceError;
use crate::lifecycle::{Event, Runtime, State, Supervisor};
use crate::lock::StartLock;
use crate::policy::{Supervision, Waits};
use crate::server::{Fingerprint, Place, ServerName};

/// What starting a server needs from the World and the composition root.
#[derive(Debug, Clone, Copy)]
pub struct Starter<'a> {
    /// The process runner.
    pub proc: &'a Proc,
    /// The clock.
    pub clock: &'a Clock,
    /// `FORGE_SERVERS` (06.119), read once at the root.
    pub servers: Switch,
    /// This Forge's executable: what runs `forge serve …`.
    pub forge: &'a Path,
    /// The supervision table.
    pub supervision: &'a Supervision,
    /// The waits.
    pub waits: &'a Waits,
}

/// A server that answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Running {
    /// Its socket.
    pub socket: PathBuf,
    /// What starting it said for the person (restarts, 06.118).
    pub notes: Vec<Note>,
}

/// A server as `forge status` shows it (06.118, 06.119): its state and what its supervision said for the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerStatus {
    /// Its state.
    pub state: State,
    /// Its notes: its supervision record's, then those the running server gives in its `ping`, the newest last.
    pub notes: Vec<String>,
}

/// Reads a server's supervision record; a missing or unreadable one is a server never started.
pub fn load_record(place: &Place, label: &str) -> Supervisor {
    std::fs::read(&place.record)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| Supervisor::new(label))
}

/// Writes a server's supervision record.
pub fn save_record(place: &Place, supervisor: &Supervisor) -> Result<(), ServiceError> {
    let bytes = serde_json::to_vec(supervisor).map_err(|e| ServiceError::state(&place.record, e))?;
    if let Some(dir) = place.record.parent() {
        std::fs::create_dir_all(dir).map_err(|e| ServiceError::state(dir, e))?;
    }
    forge_core::fs::write_atomic(&place.record, &bytes).map_err(|e| ServiceError::state(&place.record, e.source))
}

/// Records that a server ended on its own (stopped, idle, orphaned): it is `absent`, with nothing to say.
pub fn save_ended(place: &Place, label: &str) {
    let _ = save_record(place, &Supervisor::new(label));
}

/// A starter performing a server's effects.
struct Starting<'s, 'a> {
    starter: &'s Starter<'a>,
    name: &'s ServerName,
    place: &'s Place,
    socket: &'s Path,
    fingerprint: &'s Fingerprint,
    notes: Vec<Note>,
}

impl Runtime for Starting<'_, '_> {
    fn spawn(&mut self) -> Option<Event> {
        Some(self.starter.spawn(self.name, self.place, self.socket, self.fingerprint))
    }

    fn stop(&mut self) {
        let w = self.starter.waits;
        let _ = control::stop(self.socket, w.question, w.socket_gone, w.poll);
    }

    fn note(&mut self, note: Note) {
        self.notes.push(note);
    }
}

impl<'a> Starter<'a> {
    /// The World's starter, with Forge's supervision and waits; `forge` is this Forge's executable.
    pub fn of(world: &'a forge_core::world::World, forge: &'a Path) -> Starter<'a> {
        Starter {
            proc: &world.proc,
            clock: &world.clock,
            servers: world.env.servers(),
            forge,
            supervision: &crate::policy::SUPERVISION,
            waits: &crate::policy::WAITS,
        }
    }

    /// Makes sure `name` answers on its socket with `fingerprint`, starting it (or replacing a stale one) when needed.
    pub fn ensure(
        &self,
        name: &ServerName,
        place: &Place,
        label: &str,
        fingerprint: &Fingerprint,
    ) -> Result<Running, ServiceError> {
        let socket = place.socket.clone().ok_or_else(|| ServiceError::Unknown(name.to_string()))?;
        let mut sup = load_record(place, label);
        let now = || self.clock.since_epoch();
        if self.servers == Switch::Off {
            sup.step(Event::SwitchedOff, now(), self.supervision);
            save_record(place, &sup)?;
            return Err(ServiceError::Disabled);
        }
        let event = match control::ping(&socket, self.waits.ping) {
            Ok(health) => {
                sup.step(Event::Answering(health.fingerprint), now(), self.supervision);
                Event::Wanted(fingerprint.clone())
            }
            Err(e) => match sup.state {
                State::Ready { .. } => Event::Exited(e.to_string()),
                _ => Event::StartRequested,
            },
        };
        let mut run = Starting { starter: self, name, place, socket: &socket, fingerprint, notes: Vec::new() };
        let result = sup.drive(event, self.clock, self.supervision, &mut run);
        let notes = run.notes;
        save_record(place, &sup)?;
        result.map_err(|r| ServiceError::refused(r, label))?;
        match &sup.state {
            State::Ready { .. } => Ok(Running { socket, notes }),
            State::Failed { why, .. } => Err(ServiceError::Failed { label: label.to_owned(), why: why.clone() }),
            State::GaveUp { why } => Err(ServiceError::GaveUp { label: label.to_owned(), why: why.clone() }),
            State::Disabled => Err(ServiceError::Disabled),
            State::Absent | State::Starting => Err(ServiceError::NotReady {
                label: label.to_owned(),
                secs: self.supervision.start_wait.as_secs(),
                log: place.log.clone(),
            }),
        }
    }

    /// Starts the server under the start lock (06.115) and waits for its ready check: the event that ends `starting`.
    fn spawn(&self, name: &ServerName, place: &Place, socket: &Path, fingerprint: &Fingerprint) -> Event {
        let until = Instant::now() + self.supervision.start_wait;
        let lock = match StartLock::take(&place.lock, until, self.waits) {
            Ok(l) => l,
            Err(e) => return Event::StartFailed(e.to_string()),
        };
        // Another starter may have started it while this one waited for the lock.
        if let Ok(h) = control::ping(socket, self.waits.ping)
            && h.fingerprint == *fingerprint
        {
            return Event::ReadyCheckPassed(h.fingerprint);
        }
        let inv = Invocation::new(self.forge).args(name.serve_args()).cwd(&place.root);
        if let Err(e) = self.proc.spawn_detached(&inv) {
            return Event::StartFailed(e.to_string());
        }
        while Instant::now() < until {
            if let Ok(h) = control::ping(socket, self.waits.ping)
                && h.fingerprint == *fingerprint
            {
                drop(lock);
                return Event::ReadyCheckPassed(h.fingerprint);
            }
            std::thread::sleep(self.waits.poll);
        }
        drop(lock);
        Event::StartFailed(format!(
            "not ready within {} s; see {}",
            self.supervision.start_wait.as_secs(),
            place.log.display()
        ))
    }

    /// The state `forge status` reports for a server (06.119: `disabled` when servers are off).
    pub fn status(&self, place: &Place, label: &str) -> ServerStatus {
        if self.servers == Switch::Off {
            return ServerStatus { state: State::Disabled, notes: Vec::new() };
        }
        let running = place.socket.as_deref().and_then(|s| control::ping(s, self.waits.ping).ok());
        let record = load_record(place, label);
        let mut notes = record.notes().to_vec();
        let state = match running {
            Some(h) => {
                notes.extend(h.notes.into_iter().filter(|n| !record.notes().contains(n)));
                State::Ready { fingerprint: h.fingerprint }
            }
            None => match record.state {
                State::Ready { .. } | State::Starting => State::Absent,
                other => other,
            },
        };
        ServerStatus { state, notes }
    }
}
