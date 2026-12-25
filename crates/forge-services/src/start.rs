//! The starter side of a socket server (the type service): make sure the server with the wanted
//! fingerprint answers, starting it detached through `forge serve …` when it does not (06.114–06.116).
//!
//! The socket is the truth: a starter first asks the socket, and a server answering with the wanted fingerprint is
//! used as it is. Only a start takes the server's supervision record (`<state>/<repo-id>/<server>.supervision.json`),
//! which keeps what starters need between processes: a recent failure (retried after the wait), the restarts within
//! the window, a server that gave up. A starter changes it under its lock, held while it starts the server: that lock
//! serialises the server's starters (06.115). Everything a holder does is bounded by one deadline, the start wait
//! from when it took the lock, and a waiter waits that long and a margin, so it gets the lock and checks again. A
//! server records itself `absent` when it stops on its own.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use forge_core::fs::LockError;
use forge_core::output::Note;
use forge_core::state::{StateError, StateFile};
use forge_core::world::clock::Clock;
use forge_core::world::env::Switch;
use forge_core::world::home::Home;
use forge_core::world::proc::{Invocation, Proc};

use crate::control;
use crate::error::ServiceError;
use crate::lifecycle::{Event, Refusal, Runtime, State, Supervisor};
use crate::policy::{Supervision, Waits};
use crate::server::{Fingerprint, Place, ServerName};

/// The one starter of every server (06.115): what starting one needs from the World. Only forge-project's runtime
/// makes one ([`Starter::of`] is clippy-disallowed elsewhere), so every start goes through its record, its lock,
/// its backoff and its one deadline.
#[derive(Debug, Clone, Copy)]
pub struct Starter<'a> {
    /// The cache and state roots.
    home: &'a Home,
    /// The process runner.
    proc: &'a Proc,
    /// The clock.
    clock: &'a Clock,
    /// `FORGE_SERVERS` (06.119), read once at the root.
    servers: Switch,
    /// This Forge's executable: what runs `forge serve …`.
    forge: &'a Path,
    /// The supervision table.
    supervision: &'a Supervision,
    /// The waits.
    waits: &'a Waits,
}

/// What a starter asks of a server.
#[derive(Debug, Clone, Copy)]
pub struct Wanted<'a> {
    /// How notes name it.
    pub label: &'a str,
    /// What it must run with.
    pub fingerprint: &'a Fingerprint,
    /// The session it is asked for, when one asks (06.118).
    pub session: Option<&'a str>,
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
    /// Its state; `None` while servers are off.
    pub state: Option<State>,
    /// Its notes: its supervision record's, then those the running server gives in its `ping`, the newest last.
    pub notes: Vec<Note>,
}

/// A server's supervision record (absent: a server never started), its changes waiting as long as a starter may
/// hold its lock (06.115).
pub fn record(home: &Home, place: &Place, supervision: &Supervision) -> StateFile<Option<Supervisor>> {
    StateFile::new(home, place.record.clone()).waiting(supervision.lock_wait())
}

/// Records that the server answering with `fingerprint` ended on its own (stopped, idle, orphaned): `absent`, its
/// restarts and notes kept. A record another server's starter changed since is left as it is.
pub fn save_ended(home: &Home, place: &Place, fingerprint: &Fingerprint, clock: &Clock, supervision: &Supervision) {
    let _ = record(home, place, supervision).update(|rec| {
        if let Some(sup) = rec.as_mut()
            && sup.state == (State::Ready { fingerprint: fingerprint.clone() })
        {
            sup.step(Event::Stopped, clock.since_epoch(), supervision);
        }
    });
}

/// A starter performing a server's effects.
struct Starting<'s, 'a> {
    starter: &'s Starter<'a>,
    name: &'s ServerName,
    place: &'s Place,
    socket: &'s Path,
    wanted: Wanted<'s>,
    /// The deadline of all it does under the record's lock: the start wait from when it took the lock.
    until: Instant,
    notes: Vec<Note>,
}

impl Starting<'_, '_> {
    /// `wait`, or less when the deadline is nearer.
    fn within(&self, wait: Duration) -> Duration {
        wait.min(self.until.saturating_duration_since(Instant::now()))
    }

    /// Steps the record's supervisor for what the socket answers now, performing its effects: `Err` when a start
    /// was refused.
    fn drive(&mut self, sup: &mut Supervisor) -> Result<(), Refusal> {
        let starter = self.starter;
        let now = || starter.clock.since_epoch();
        if let Some(session) = self.wanted.session {
            sup.step(Event::Session(session.to_owned()), now(), starter.supervision);
        }
        let event = match control::ping(self.socket, self.within(starter.waits.ping)) {
            Ok(health) => {
                sup.step(Event::Answering(health.fingerprint), now(), starter.supervision);
                Event::Wanted(self.wanted.fingerprint.clone())
            }
            Err(e) => match sup.state {
                State::Ready { .. } => Event::Exited(e.to_string()),
                _ => Event::StartRequested,
            },
        };
        sup.drive(event, starter.clock, starter.supervision, self)
    }
}

impl Runtime for Starting<'_, '_> {
    /// Starts the server, its record's lock held (06.115), and waits until the start's deadline for its ready check:
    /// the event that ends `starting`.
    fn spawn(&mut self) -> Option<Event> {
        let starter = self.starter;
        let inv = Invocation::new(starter.forge).args(self.name.serve_args()).cwd(&self.place.root);
        if let Err(e) = starter.proc.spawn_detached(&inv) {
            return Some(Event::StartFailed(e.to_string()));
        }
        loop {
            let left = self.until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            if let Ok(h) = control::ping(self.socket, starter.waits.ping.min(left))
                && h.fingerprint == *self.wanted.fingerprint
            {
                return Some(Event::ReadyCheckPassed(h.fingerprint));
            }
            std::thread::sleep(starter.waits.poll);
        }
        Some(Event::StartFailed(crate::error::not_ready(starter.supervision.start_wait.as_secs(), &self.place.log)))
    }

    fn stop(&mut self) {
        let w = self.starter.waits;
        let _ = control::stop(self.socket, self.within(w.question), self.within(w.socket_gone), w.poll);
    }

    fn note(&mut self, note: Note) {
        forge_core::output::record(&mut self.notes, note);
    }
}

impl<'a> Starter<'a> {
    /// The World's starter, with Forge's supervision and waits; `forge` is this Forge's executable. Made by
    /// forge-project's runtime alone.
    pub fn of(world: &'a forge_core::world::World, forge: &'a Path) -> Starter<'a> {
        Starter {
            home: &world.home,
            proc: &world.proc,
            clock: &world.clock,
            servers: world.env.servers(),
            forge,
            supervision: &crate::policy::SUPERVISION,
            waits: &crate::policy::WAITS,
        }
    }

    /// Makes sure `name` answers on its socket with the wanted fingerprint, starting it (or replacing a stale one) when needed:
    /// a server that answers with it is used without the record's lock; only a start takes it (06.115).
    pub fn ensure(&self, name: &ServerName, place: &Place, wanted: Wanted<'_>) -> Result<Running, ServiceError> {
        let label = wanted.label;
        // this process's own word: the server's record, which other processes read, says nothing of it
        if self.servers == Switch::Off {
            return Err(ServiceError::Disabled);
        }
        let socket = place.socket.clone().ok_or_else(|| ServiceError::Unknown(name.to_string()))?;
        if control::ping(&socket, self.waits.ping).is_ok_and(|h| h.fingerprint == *wanted.fingerprint) {
            return Ok(Running { socket, notes: Vec::new() });
        }
        let (sup, result, notes) = record(self.home, place, self.supervision)
            .update(|rec| {
                let until = Instant::now() + self.supervision.start_wait;
                let mut sup = rec.take().unwrap_or_else(|| Supervisor::new(label));
                let mut run =
                    Starting { starter: self, name, place, socket: &socket, wanted, until, notes: Vec::new() };
                let result = run.drive(&mut sup);
                *rec = Some(sup.clone());
                (sup, result, run.notes)
            })
            .map_err(|e| match e {
                StateError::Lock(LockError::Locked { .. }) => ServiceError::Locked(label.to_owned()),
                e => ServiceError::state(&place.record, e),
            })?;
        result.map_err(|r| ServiceError::refused(r, label))?;
        match &sup.state {
            State::Ready { .. } => Ok(Running { socket, notes }),
            State::Failed { why, .. } => Err(ServiceError::Failed { label: label.to_owned(), why: why.clone() }),
            State::GaveUp { why } => Err(ServiceError::GaveUp { label: label.to_owned(), why: why.clone() }),
            State::Absent | State::Starting => Err(ServiceError::NotReady {
                label: label.to_owned(),
                secs: self.supervision.start_wait.as_secs(),
                log: place.log.clone(),
            }),
        }
    }

    /// The waits its clients ask with.
    pub fn waits(&self) -> &'a Waits {
        self.waits
    }

    /// The state `forge status` reports for a server (06.119: none while servers are off).
    pub fn status(&self, place: &Place) -> ServerStatus {
        if self.servers == Switch::Off {
            return ServerStatus { state: None, notes: Vec::new() };
        }
        let running = place.socket.as_deref().and_then(|s| control::ping(s, self.waits.ping).ok());
        let record = record(self.home, place, self.supervision).read();
        let mut notes = record.as_ref().map(|r| r.notes().to_vec()).unwrap_or_default();
        let state = match running {
            Some(h) => {
                h.notes.into_iter().for_each(|n| forge_core::output::record(&mut notes, n));
                State::Ready { fingerprint: h.fingerprint }
            }
            None => match record.map(|r| r.state) {
                None | Some(State::Ready { .. } | State::Starting) => State::Absent,
                Some(other) => other,
            },
        };
        ServerStatus { state: Some(state), notes }
    }
}
