//! The pass-through between Claude Code and the MCP server: lines both ways, the server started again by its
//! [`Supervisor`] when it exits during the session, the handshake replayed (06.140).

use std::io::{BufRead, Write};
use std::sync::mpsc::{Sender, channel};

use forge_core::output::Note;
use forge_core::world::clock::Clock;
use forge_core::world::env::Switch;
use forge_core::world::proc::{Invocation, Proc};
use forge_sdk::types::JsonRpc;
use serde_json::{Value, json};

use super::{McpConfig, write_settings};
use crate::child::{Child, Framing, Spawn, Stderr};
use crate::error::ServiceError;
use crate::lifecycle::{Event as Life, Refusal, Runtime, State, Supervisor};
use crate::policy::{Supervision, Waits};

/// The id of a replayed `initialize`, whose answer Claude Code must not see.
const REPLAY_ID: &str = "forge-replay";

/// What the MCP proxy needs from the World.
#[derive(Clone, Copy)]
pub struct McpWorld<'a> {
    /// The process runner children start through.
    pub proc: &'a Proc,
    /// The clock.
    pub clock: &'a Clock,
    /// `FORGE_SERVERS` (06.119), read once at the root.
    pub servers: Switch,
    /// The supervision table.
    pub supervision: &'a Supervision,
    /// The waits.
    pub waits: &'a Waits,
    /// Where notes for the person go (the composition root records them).
    pub notes: &'a dyn Fn(Note),
}

enum Event {
    Client(String),
    ClientClosed,
    Server(u64, String),
    ServerClosed(u64),
}

/// The proxy performing its server's effects: the running server and its generation.
struct Proxy<'a, 'w> {
    config: &'a McpConfig,
    world: &'a McpWorld<'w>,
    tx: Sender<Event>,
    server: Option<Child>,
    generation: u64,
}

impl Runtime for Proxy<'_, '_> {
    /// Starts the server; it is ready when it first answers.
    fn spawn(&mut self) -> Option<Life> {
        let Some((program, args)) = self.config.command.split_first() else {
            return Some(Life::StartFailed(format!("{} has no command", self.config.label)));
        };
        // its settings file before it starts (06.139)
        if let Some((path, settings)) = &self.config.settings
            && let Err(e) = write_settings(path, settings)
        {
            return Some(Life::StartFailed(e.to_string()));
        }
        let mut inv = Invocation::new(program).args(args).cwd(&self.config.root);
        if let Some((variable, dir)) = &self.config.home {
            // a home that cannot be made leaves the server to make its own, or fail as it says
            let _ = forge_core::fs::private_dir(dir);
            inv = inv.env(variable, dir);
        }
        let spawn = Spawn {
            proc: self.world.proc,
            invocation: &inv,
            stderr: Stderr::Inherit,
            writes: Framing::Line,
            reads: Framing::Line,
        };
        let generation = self.generation + 1;
        let (lines, closed) = (self.tx.clone(), self.tx.clone());
        let on_line = move |_: &crate::child::Input, line: String| lines.send(Event::Server(generation, line)).is_ok();
        let on_end = move || {
            let _ = closed.send(Event::ServerClosed(generation));
        };
        match Child::start(spawn, on_line, on_end) {
            Ok(child) => {
                self.server = Some(child);
                self.generation = generation;
                None
            }
            Err(e) => Some(Life::StartFailed(e.to_string())),
        }
    }

    fn stop(&mut self) {
        if let Some(s) = self.server.take() {
            s.end(self.world.supervision.stop_grace, self.world.waits.poll);
        }
    }

    fn note(&mut self, note: Note) {
        (self.world.notes)(note);
    }
}

fn send(w: &mut (impl Write + ?Sized), line: &str) {
    let _ = w.write_all(line.as_bytes()).and_then(|()| w.write_all(b"\n")).and_then(|()| w.flush());
}

/// Why the server is not running after a drive: the refusal the lifecycle decided, else the state its start
/// ended in.
fn ended(config: &McpConfig, driven: Result<(), Refusal>, state: &State) -> ServiceError {
    let label = config.label.clone();
    match (driven, state) {
        (Err(refusal), _) => ServiceError::refused(refusal, &label),
        (Ok(()), State::GaveUp { why }) => ServiceError::GaveUp { label, why: why.clone() },
        (Ok(()), State::Failed { why, .. }) => ServiceError::Failed { label, why: why.clone() },
        (Ok(()), other) => ServiceError::Failed { label, why: other.to_string() },
    }
}

/// Claude Code's lines, each an event, until stdin closes.
fn read_stdin(tx: Sender<Event>) {
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if tx.send(Event::Client(line)).is_err() {
                return;
            }
        }
        let _ = tx.send(Event::ClientClosed);
    });
}

/// The id a server's line answers (a message without a method).
fn answer_id(line: &str) -> Option<Value> {
    let msg = serde_json::from_str::<Value>(line).ok()?;
    msg.get("method").is_none().then(|| msg.get("id").cloned()).flatten()
}

/// What the session keeps: the handshake to replay to a restarted server, and the calls not answered yet.
#[derive(Default)]
struct Session {
    handshake: Option<String>,
    initialized: Option<String>,
    in_flight: Vec<Value>,
}

impl Session {
    /// A line from Claude Code: its handshake kept, a call's id kept until it is answered.
    fn client_line(&mut self, line: &str) {
        let Ok(msg) = serde_json::from_str::<Value>(line) else {
            return;
        };
        match msg.get("method").and_then(Value::as_str) {
            Some("initialize") => self.handshake = Some(line.to_owned()),
            Some("notifications/initialized") => self.initialized = Some(line.to_owned()),
            _ => {}
        }
        if let (Some(_), Some(id)) = (msg.get("method"), msg.get("id")) {
            self.in_flight.push(id.clone());
        }
    }

    /// Whether a server's line goes to Claude Code: not the replayed handshake's answer. An answer ends its call.
    fn passes(&mut self, answered: Option<&Value>) -> bool {
        let Some(id) = answered else {
            return true;
        };
        if id.as_str() == Some(REPLAY_ID) {
            return false;
        }
        self.in_flight.retain(|i| i != id);
        true
    }

    /// The handshake, replayed to a restarted server (its answer kept from Claude Code).
    fn replay(&self, server: &Child) {
        if let Some(mut m) = self.handshake.as_deref().and_then(|h| serde_json::from_str::<Value>(h).ok()) {
            m["id"] = json!(REPLAY_ID);
            server.input.send(&m.to_string());
        }
        if let Some(i) = &self.initialized {
            server.input.send(i);
        }
    }
}

/// The server exited: the calls in flight are answered with an error, its supervisor starts it again, and the
/// handshake is replayed (06.140); an error when it does not start.
fn restart(
    sup: &mut Supervisor,
    proxy: &mut Proxy<'_, '_>,
    session: &mut Session,
    out: &mut impl Write,
) -> Result<(), ServiceError> {
    if let Some(s) = proxy.server.take() {
        s.exited();
    }
    for id in session.in_flight.drain(..) {
        let why = format!("{} restarted; make the call again.", proxy.config.label);
        send(out, &JsonRpc::error(&id, &why).to_string());
    }
    let event = match sup.state {
        State::Starting => Life::StartFailed("it exited while starting".to_owned()),
        _ => Life::Exited("it exited during the session".to_owned()),
    };
    let driven = sup.drive(event, proxy.world.clock, proxy.world.supervision, proxy);
    let Some(server) = &proxy.server else {
        return Err(ended(proxy.config, driven, &sup.state));
    };
    session.replay(server);
    Ok(())
}

/// Runs the MCP server of `config` for this session: each start writes its settings first (06.139), then lines pass
/// through until Claude Code closes stdin or the server gives up.
pub fn run(config: &McpConfig, world: McpWorld<'_>) -> Result<(), ServiceError> {
    for n in &config.notes {
        (world.notes)(n.clone());
    }
    let (tx, rx) = channel::<Event>();
    read_stdin(tx.clone());
    let mut out = std::io::stdout();
    let mut sup = Supervisor::new(config.label.clone());
    let mut proxy = Proxy { config, world: &world, tx, server: None, generation: 0 };
    let (clock, policy) = (world.clock, world.supervision);
    // An MCP server has no socket: its configuration is fingerprinted only to mark it ready.
    let fingerprint = crate::server::Fingerprint::of(&json!({"command": config.command}));
    if world.servers == Switch::Off {
        sup.step(Life::SwitchedOff, clock.since_epoch(), policy);
    }
    let driven = sup.drive(Life::StartRequested, clock, policy, &mut proxy);
    if proxy.server.is_none() {
        return Err(ended(config, driven, &sup.state));
    }
    let mut session = Session::default();
    while let Ok(ev) = rx.recv() {
        match ev {
            Event::Client(line) => {
                session.client_line(&line);
                if let Some(s) = &proxy.server {
                    s.input.send(&line);
                }
            }
            Event::ClientClosed => break,
            Event::Server(g, line) if g == proxy.generation => {
                let answered = answer_id(&line);
                if answered.is_some() && matches!(sup.state, State::Starting) {
                    let _ = sup.drive(Life::ReadyCheckPassed(fingerprint.clone()), clock, policy, &mut proxy);
                }
                if session.passes(answered.as_ref()) {
                    send(&mut out, &line);
                }
            }
            Event::ServerClosed(g) if g == proxy.generation => restart(&mut sup, &mut proxy, &mut session, &mut out)?,
            Event::Server(..) | Event::ServerClosed(_) => {}
        }
    }
    proxy.stop();
    Ok(())
}
