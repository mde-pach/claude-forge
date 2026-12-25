//! The one supervision lifecycle every server follows, whatever its kind (06.114): a state enum and one transition
//! function, [`Supervisor::step`]. It decides; it performs nothing. [`Supervisor::drive`] is the one loop that has
//! a [`Runtime`] (a starter, the type service's language slots, the hub, the MCP proxy) perform the [`Effect`]s
//! (design rules 10 and 12, ARCHITECTURE.md).

use std::collections::{BTreeSet, VecDeque};
use std::time::Duration;

use forge_core::output::{Note, NoteKind, record};
use forge_core::world::clock::Clock;
use serde::{Deserialize, Serialize};

use crate::policy::Supervision;
use crate::server::Fingerprint;

/// Where a server is in its lifecycle (spec 06, "Supervision").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, strum::Display, strum::IntoStaticStr)]
#[serde(tag = "state", rename_all = "kebab-case")]
#[strum(serialize_all = "kebab-case")]
pub enum State {
    /// Not running.
    Absent,
    /// Started; its ready check has not passed yet.
    Starting,
    /// Running with this fingerprint.
    Ready {
        /// What it runs with.
        fingerprint: Fingerprint,
    },
    /// It did not start; tried again after the retry wait.
    Failed {
        /// Why.
        why: String,
        /// When, in milliseconds since the epoch (the Clock port's).
        at_ms: u64,
    },
    /// It stopped too often; it is not started again in the sessions it gave up in (06.118).
    GaveUp {
        /// Why it stopped the last time.
        why: String,
    },
}

/// What happened to a server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// This session asks for the server: what is asked next is asked in it (06.118).
    Session(String),
    /// A start is asked for, the start lock taken.
    StartRequested,
    /// The ready check passed: the server answers with this fingerprint.
    ReadyCheckPassed(Fingerprint),
    /// It exited while starting, or the start wait ran out.
    StartFailed(String),
    /// A client asks for the server with this fingerprint.
    Wanted(Fingerprint),
    /// A server was found answering with this fingerprint (whoever started it).
    Answering(Fingerprint),
    /// It exited while ready.
    Exited(String),
    /// Its idle limit was reached, or its repository or socket is gone.
    Idle,
    /// It was stopped on request (a `stop`, the last session leaving, its client closing).
    Stopped,
}

/// What the runtime does after a step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Start the server.
    Spawn,
    /// Stop the running server.
    Stop,
    /// Tell the person (06.118).
    Note(Note),
    /// The start is refused, for this reason.
    Refuse(Refusal),
}

/// Why a start is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The server gave up.
    GaveUp(String),
    /// The server failed recently; it is tried again later.
    Failed(String),
}

/// One server's lifecycle: its state and its recent restarts. Kept in memory by a parent that supervises a child,
/// and in the server's supervision record by starters (see [`crate::start`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Supervisor {
    /// The state.
    pub state: State,
    /// When it was restarted, in milliseconds since the epoch, within the restart window.
    restarts: Vec<u64>,
    /// The session that asked for it last.
    session: Option<String>,
    /// The sessions it gave up in: it is not started again in them (06.118).
    gave_up_in: BTreeSet<String>,
    /// How notes name it (`the Python type service`, `Serena`).
    label: String,
    /// What its steps said for the person (06.118), the newest last: `forge status` shows them.
    notes: Vec<Note>,
}

/// What performs a supervisor's effects.
pub trait Runtime {
    /// Starts the server: the event that ends `starting`, or `None` while its ready check is still to come.
    fn spawn(&mut self) -> Option<Event>;
    /// Stops the running server.
    fn stop(&mut self);
    /// Tells the person (06.118).
    fn note(&mut self, note: Note);
}

fn millis(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

impl Supervisor {
    /// An absent server named `label` in notes.
    pub fn new(label: impl Into<String>) -> Supervisor {
        Supervisor {
            state: State::Absent,
            restarts: Vec::new(),
            session: None,
            gave_up_in: BTreeSet::new(),
            label: label.into(),
            notes: Vec::new(),
        }
    }

    /// The one transition function (06.114): moves the state for `event` at `now` (since the epoch) under `policy`,
    /// and says what to do.
    pub fn step(&mut self, event: Event, now: Duration, policy: &Supervision) -> Vec<Effect> {
        let now_ms = millis(now);
        let state = std::mem::replace(&mut self.state, State::Absent);
        let (next, effects) = match (state, event) {
            (_, Event::Answering(fingerprint)) => (State::Ready { fingerprint }, Vec::new()),
            (state, Event::Session(session)) => {
                let left = matches!(state, State::GaveUp { .. }) && !self.gave_up_in.contains(&session);
                self.session = Some(session);
                (if left { State::Absent } else { state }, Vec::new())
            }
            (State::GaveUp { why }, Event::StartRequested) => {
                let refusal = Effect::Refuse(Refusal::GaveUp(why.clone()));
                (State::GaveUp { why }, vec![refusal])
            }
            (State::GaveUp { why }, _) => (State::GaveUp { why }, Vec::new()),
            (State::Absent, Event::StartRequested) => (State::Starting, vec![Effect::Spawn]),
            (State::Failed { why, at_ms }, Event::StartRequested) => {
                if now_ms.saturating_sub(at_ms) < millis(policy.retry_after_failed) {
                    let refusal = Effect::Refuse(Refusal::Failed(why.clone()));
                    (State::Failed { why, at_ms }, vec![refusal])
                } else {
                    (State::Starting, vec![Effect::Spawn])
                }
            }
            (State::Starting, Event::ReadyCheckPassed(fingerprint)) => (State::Ready { fingerprint }, Vec::new()),
            (State::Starting, Event::StartFailed(why) | Event::Exited(why)) => {
                (State::Failed { why, at_ms: now_ms }, Vec::new())
            }
            (State::Ready { fingerprint }, Event::Wanted(wanted)) if fingerprint != wanted => {
                // stopped → starting
                (State::Starting, vec![Effect::Stop, Effect::Spawn])
            }
            (State::Ready { .. }, Event::Exited(why)) => self.restart(why, now_ms, policy),
            (State::Ready { .. }, Event::Idle) => (State::Absent, vec![Effect::Stop]),
            (_, Event::Stopped) => (State::Absent, Vec::new()),
            // Everything else leaves the state as it is: a start asked of a running or starting server, a ready check
            // of a server not starting, an idle server that is not running.
            (state, _) => (state, Vec::new()),
        };
        self.state = next;
        for e in &effects {
            if let Effect::Note(n) = e {
                record(&mut self.notes, n.clone());
            }
        }
        let extra = self.notes.len().saturating_sub(policy.notes_kept);
        self.notes.drain(..extra);
        effects
    }

    /// Steps `event` and has `runtime` perform the effects, stepping the events its starts end with, until none is
    /// left. `Err` when a start was refused.
    pub fn drive(
        &mut self,
        event: Event,
        clock: &Clock,
        policy: &Supervision,
        runtime: &mut dyn Runtime,
    ) -> Result<(), Refusal> {
        let mut refused = Ok(());
        let mut effects = VecDeque::from(self.step(event, clock.since_epoch(), policy));
        while let Some(effect) = effects.pop_front() {
            match effect {
                Effect::Note(n) => runtime.note(n),
                Effect::Refuse(r) => refused = Err(r),
                Effect::Stop => runtime.stop(),
                Effect::Spawn => {
                    if let Some(event) = runtime.spawn() {
                        effects.extend(self.step(event, clock.since_epoch(), policy));
                    }
                }
            }
        }
        refused
    }

    /// What its steps said for the person, the newest last.
    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    /// A ready server exited: started again, unless it already restarted the limit within the window (06.114, 06.118).
    fn restart(&mut self, why: String, now_ms: u64, policy: &Supervision) -> (State, Vec<Effect>) {
        let window = millis(policy.restart_window);
        self.restarts.retain(|t| now_ms.saturating_sub(*t) < window);
        if self.restarts.len() >= policy.restart_limit {
            let note = Note::new(
                NoteKind::Machine,
                format!(
                    "{} stopped {} times within {} minutes ({why}); it is not started again in this session",
                    self.label,
                    policy.restart_limit + 1,
                    policy.restart_window.as_secs() / 60
                ),
            );
            self.gave_up_in.extend(self.session.clone());
            return (State::GaveUp { why }, vec![Effect::Note(note)]);
        }
        self.restarts.push(now_ms);
        let note = Note::new(NoteKind::Machine, format!("{} stopped ({why}) and was started again", self.label));
        (State::Starting, vec![Effect::Spawn, Effect::Note(note)])
    }
}
