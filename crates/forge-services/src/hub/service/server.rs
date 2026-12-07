//! The hub's language server: started with the first client's handshake, supervised, its messages answered or
//! passed on, restarted when it exits (06.134, 06.135, 06.137).

use std::time::Instant;

use forge_core::output::Note;
use forge_core::world::proc::Invocation;
use forge_sdk::types::JsonRpc;
use serde_json::{Value, json};

use super::{Event, Hub, Waiting};
use crate::child::{Child, Framing, Spawn, Stderr};
use crate::lifecycle::{Event as Life, Runtime, State, Supervisor};

impl Hub<'_> {
    pub(super) fn send_server(&self, msg: &Value) {
        if let Some(s) = &self.server {
            s.input.send(&msg.to_string());
        }
    }

    pub(super) fn send_server_opt(&self, msg: Option<Value>) {
        if let Some(m) = msg {
            self.send_server(&m);
        }
    }

    /// Steps the server's supervisor and performs its effects; `false` when it may not run (refused, gave up).
    pub(super) fn supervise(&mut self, event: Life) -> bool {
        // the supervisor is out of the hub while the hub performs its effects
        let mut supervisor = std::mem::replace(&mut self.supervisor, Supervisor::new(""));
        let (clock, policy) = (self.world.clock, self.world.supervision);
        let ok = supervisor.drive(event, clock, policy, self).is_ok();
        self.supervisor = supervisor;
        self.publish();
        if let State::GaveUp { why } | State::Failed { why, .. } = &self.supervisor.state {
            let why = why.clone();
            for (client, id) in std::mem::take(&mut self.init_waiting) {
                self.send_client(client, &JsonRpc::error(&id, &why));
            }
            return false;
        }
        ok
    }

    /// Starts the server and sends it the handshake. `None`: it is starting, and its ready check passes when it
    /// answers `initialize` within the start wait; else the event that ends `starting`.
    fn start_server(&mut self) -> Option<Life> {
        let command = match &self.config.command {
            Ok(c) => c.clone(),
            Err(why) => return Some(Life::StartFailed(why.clone())),
        };
        let Some((program, args)) = command.split_first() else {
            return Some(Life::StartFailed("the server has no command".to_owned()));
        };
        let invocation = Invocation::new(program).args(args).cwd(&self.config.root);
        let spawn = Spawn {
            proc: self.world.proc,
            invocation: &invocation,
            stderr: Stderr::Log(self.log_path.clone()),
            writes: Framing::Frame,
            reads: Framing::Frame,
        };
        let generation = self.generation + 1;
        let (tx, gone) = (self.tx.clone(), self.tx.clone());
        let on_message = move |_: &crate::child::Input, body: String| {
            let msg = serde_json::from_str(&body).unwrap_or(Value::Null);
            tx.send(Event::FromServer(generation, msg)).is_ok()
        };
        let on_end = move || {
            let _ = gone.send(Event::ServerGone(generation));
        };
        let child = match Child::start(spawn, on_message, on_end) {
            Ok(c) => c,
            Err(e) => return Some(Life::StartFailed(e.to_string())),
        };
        self.generation = generation;
        self.server = Some(child);
        self.server_ready = false;
        self.log.line(&format!("server started ({generation})"));
        self.starting_since = Some(Instant::now());
        self.handshake();
        None
    }

    pub(super) fn stop_server(&mut self) {
        if let Some(s) = self.server.take() {
            s.input.send(&json!({"jsonrpc": "2.0", "id": -1, "method": "shutdown"}).to_string());
            s.input.send(&json!({"jsonrpc": "2.0", "method": "exit"}).to_string());
            s.end(self.world.supervision.stop_grace, self.world.waits.poll);
        }
        self.server_ready = false;
    }

    /// Sends the first client's `initialize` to a newly started server, with the hub's process id (06.134).
    fn handshake(&mut self) {
        let Some(mut params) = self.init_params.clone() else {
            return;
        };
        if let Some(p) = params.as_object_mut() {
            p.insert("processId".to_owned(), json!(std::process::id()));
            if let Some(extra) = &self.config.init_options {
                merge(p.entry("initializationOptions").or_insert_with(|| json!({})), extra);
            }
        }
        self.next_id += 1;
        let id = self.next_id;
        self.waiting.insert(id, Waiting::Initialize);
        self.send_server(&json!({"jsonrpc": "2.0", "id": id, "method": "initialize", "params": params}));
    }

    pub(super) fn on_server(&mut self, msg: Value) {
        let method = msg.get("method").and_then(Value::as_str).map(str::to_owned);
        match (method, msg.get("id").cloned()) {
            (None, Some(id)) => match id.as_i64().and_then(|h| self.waiting.remove(&h)) {
                Some(Waiting::Initialize) => self.initialized(msg),
                Some(Waiting::Client(client, their)) => {
                    let mut m = msg;
                    m["id"] = their;
                    self.send_client(client, &m);
                }
                None => {}
            },
            (Some(method), Some(id)) => {
                let result = self.rpc.answer(&method, &msg["params"]);
                self.send_server(&json!({"jsonrpc": "2.0", "id": id, "result": result}));
            }
            (Some(_), None) => {
                let ready: Vec<u64> = self.clients.iter().filter(|(_, c)| c.1).map(|(id, _)| *id).collect();
                for c in ready {
                    self.send_client(c, &msg);
                }
            }
            (None, None) => {}
        }
    }

    /// The server answered `initialize`: its ready check passed. The open documents are replayed, the waiting
    /// clients answered, the backlog sent.
    fn initialized(&mut self, msg: Value) {
        let result = msg.get("result").cloned().unwrap_or(Value::Null);
        self.utf8 = result["capabilities"]["positionEncoding"] == "utf-8";
        self.send_server(&json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}));
        for open in self.docs.opens() {
            self.send_server(&open);
        }
        let first = self.init_result.is_none();
        self.init_result = Some(result.clone());
        self.server_ready = true;
        self.starting_since = None;
        self.supervise(Life::ReadyCheckPassed(self.config.fingerprint.clone()));
        for (client, id) in std::mem::take(&mut self.init_waiting) {
            let answer = if first || msg.get("error").is_some() {
                let mut m = msg.clone();
                m["id"] = id;
                m
            } else {
                json!({"jsonrpc": "2.0", "id": id, "result": result})
            };
            self.send_client(client, &answer);
            self.mark_ready(client);
        }
        for (client, m) in std::mem::take(&mut self.backlog) {
            self.on_client(client, m);
        }
    }

    /// The server exited: requests in flight are answered with an error, and the supervisor decides whether it
    /// starts again (06.137). `true` when the hub ends (its server gave up).
    pub(super) fn server_gone(&mut self) -> bool {
        if let Some(s) = self.server.take() {
            s.exited();
        }
        self.server_ready = false;
        self.log.line("server exited");
        let lost: Vec<(u64, Value)> = self
            .waiting
            .drain()
            .filter_map(|(_, w)| match w {
                Waiting::Client(c, id) => Some((c, id)),
                Waiting::Initialize => None,
            })
            .collect();
        for (client, id) in lost {
            self.send_client(client, &JsonRpc::error(&id, "The language server restarted; make the request again."));
        }
        if self.clients.is_empty() || self.init_params.is_none() {
            self.supervise(Life::Stopped);
            return false;
        }
        let event = match self.supervisor.state {
            State::Starting => Life::StartFailed("it exited while starting".to_owned()),
            _ => Life::Exited("it exited".to_owned()),
        };
        !self.supervise(event)
    }
}

impl Runtime for Hub<'_> {
    fn spawn(&mut self) -> Option<Life> {
        self.start_server()
    }

    fn stop(&mut self) {
        self.stop_server();
    }

    fn note(&mut self, note: Note) {
        Hub::note(self, note.text);
    }
}

/// `extra` merged into `into`: objects key by key, anything else replaced.
fn merge(into: &mut Value, extra: &Value) {
    match (into, extra) {
        (Value::Object(a), Value::Object(b)) => {
            for (k, v) in b {
                merge(a.entry(k.clone()).or_insert(Value::Null), v);
            }
        }
        (slot, v) => *slot = v.clone(),
    }
}
