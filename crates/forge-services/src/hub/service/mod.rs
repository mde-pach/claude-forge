//! The hub (06.133–06.137): one event loop owns the language server and every client.
//!
//! - The first client's `initialize` starts the server with the hub's own process id; later clients get the same
//!   answer, and their `initialized`, `shutdown` and `exit` are not passed on (06.134).
//! - Request ids are mapped between each client and the server, `$/cancelRequest` included; the server's own
//!   requests are answered by the hub; its notifications go to every client (06.135).
//! - One copy of each open document: open while any client has it open, each change applied and sent whole
//!   (06.136).
//! - When the server exits while clients remain, its [`Supervisor`] starts it again: the handshake and the open
//!   documents are replayed and the requests in flight answered with an error (06.137).
//!
//! A connection whose first byte is `{` is a control connection (`ping`, `stop`, [`crate::control`]).

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use forge_core::world::clock::Clock;
use forge_core::world::proc::Proc;
use forge_sdk::types::JsonRpc;
use serde::Serialize;
use serde_json::{Value, json};

use super::HubConfig;
use super::docs::Docs;

mod connections;
mod server;

use crate::child::Child;
use crate::control::Health;
use crate::error::ServiceError;
use crate::lifecycle::{Event as Life, State, Supervisor};
use crate::policy::{Supervision, Waits};
use crate::rpc::write_frame;
use crate::server::{Log, Place};
use crate::socket::Bound;
use crate::start::save_ended;
use connections::accept;

/// What the hub needs from the World.
#[derive(Clone, Copy)]
pub struct HubWorld<'a> {
    /// The process runner children start through.
    pub proc: &'a Proc,
    /// The clock.
    pub clock: &'a Clock,
    /// The supervision table.
    pub supervision: &'a Supervision,
    /// The waits.
    pub waits: &'a Waits,
}

/// The hub's `ping` status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct HubStatus {
    #[serde(flatten)]
    health: Health,
    clients: usize,
    server: &'static str,
}

enum Event {
    Client(u64, Arc<Mutex<UnixStream>>),
    FromClient(u64, Value),
    ClientGone(u64),
    FromServer(u64, Value),
    ServerGone(u64),
    Stop,
}

/// A request in flight towards the server.
enum Waiting {
    Initialize,
    Client(u64, Value),
}

struct Hub<'w> {
    config: HubConfig,
    world: HubWorld<'w>,
    tx: Sender<Event>,
    status: Arc<Mutex<HubStatus>>,
    supervisor: Supervisor,
    clients: BTreeMap<u64, (Arc<Mutex<UnixStream>>, bool)>,
    server: Option<Child>,
    /// How the server's own requests are answered (06.135).
    rpc: JsonRpc,
    generation: u64,
    init_params: Option<Value>,
    init_result: Option<Value>,
    init_waiting: Vec<(u64, Value)>,
    backlog: VecDeque<(u64, Value)>,
    waiting: HashMap<i64, Waiting>,
    next_id: i64,
    docs: Docs,
    server_ready: bool,
    utf8: bool,
    idle_since: Option<Instant>,
    log: Log,
    log_path: PathBuf,
    /// When the running server was started, until it answers `initialize`.
    starting_since: Option<Instant>,
}

/// Serves the hub of `config` until it has been idle, is stopped, its server gave up, or its repository or socket
/// is gone. Fails when another hub answers on the socket (06.116).
pub fn serve(config: HubConfig, place: &Place, world: HubWorld<'_>) -> Result<(), ServiceError> {
    let addr = place.socket.clone().ok_or_else(|| ServiceError::Unknown(config.language.to_string()))?;
    let (listener, bound) = Bound::bind(&addr)?;
    let status = Arc::new(Mutex::new(HubStatus {
        health: Health { pid: std::process::id(), fingerprint: config.fingerprint.clone(), notes: Vec::new() },
        clients: 0,
        server: State::Absent.into(),
    }));
    let (tx, rx) = channel();
    {
        let (tx, status) = (tx.clone(), status.clone());
        std::thread::spawn(move || accept(listener, &tx, &status));
    }
    let mut hub = Hub {
        supervisor: Supervisor::new(config.label.clone()),
        rpc: JsonRpc { configuration: serde_json::Map::new(), root: config.root.clone() },
        config,
        world,
        tx,
        status,
        clients: BTreeMap::new(),
        server: None,
        generation: 0,
        init_params: None,
        init_result: None,
        init_waiting: Vec::new(),
        backlog: VecDeque::new(),
        waiting: HashMap::new(),
        next_id: 0,
        docs: Docs::default(),
        server_ready: false,
        utf8: false,
        idle_since: Some(Instant::now()),
        log: Log::open(&place.log),
        log_path: place.log.clone(),
        starting_since: None,
    };
    hub.run(&rx, &bound, &place.log);
    hub.stop_server();
    bound.release();
    save_ended(place, &hub.config.label);
    Ok(())
}

impl Hub<'_> {
    fn publish(&self) {
        if let Ok(mut s) = self.status.lock() {
            s.clients = self.clients.len();
            s.server = (&self.supervisor.state).into();
        }
    }

    fn note(&mut self, text: String) {
        self.log.line(&text);
        if let Ok(mut s) = self.status.lock() {
            s.health.notes.push(text);
        }
    }

    fn run(&mut self, rx: &Receiver<Event>, bound: &Bound, log: &Path) {
        let mut checked = Instant::now();
        self.log.line(&format!("hub for {} ({})", self.config.language, log.display()));
        loop {
            let go_on = match rx.recv_timeout(self.world.waits.ping) {
                Ok(event) => self.on_event(event),
                Err(RecvTimeoutError::Timeout) => true,
                Err(RecvTimeoutError::Disconnected) => false,
            };
            if !go_on || !self.check(&mut checked, bound) {
                return;
            }
        }
    }

    /// Handles one event; `false` when the hub ends.
    fn on_event(&mut self, event: Event) -> bool {
        match event {
            Event::Client(id, out) => {
                self.log.line(&format!("client {id} connected"));
                self.clients.insert(id, (out, false));
                self.idle_since = None;
            }
            Event::FromClient(id, msg) => self.on_client(id, msg),
            Event::ClientGone(id) => self.client_gone(id),
            Event::FromServer(g, msg) if g == self.generation => self.on_server(msg),
            Event::ServerGone(g) if g == self.generation => return !self.server_gone(),
            Event::Stop => {
                self.log.line("asked to stop");
                return false;
            }
            Event::FromServer(..) | Event::ServerGone(_) => {}
        }
        true
    }

    /// What is checked after each event and each tick: the server's start wait, the idle time, the repository and
    /// the socket (every `orphan_check`, from `checked`); `false` when the hub ends.
    fn check(&mut self, checked: &mut Instant, bound: &Bound) -> bool {
        let supervision = self.world.supervision;
        if self.starting_since.is_some_and(|t| t.elapsed() >= supervision.start_wait) {
            self.starting_since = None;
            self.stop_server();
            let why = format!("no `initialize` answer within {} s", supervision.start_wait.as_secs());
            if !self.supervise(Life::StartFailed(why)) {
                return false;
            }
        }
        self.publish();
        if self.idle_since.is_some_and(|s| s.elapsed() >= supervision.idle_stop) {
            self.log.line("idle: stopping");
            return false;
        }
        if checked.elapsed() < supervision.orphan_check {
            return true;
        }
        *checked = Instant::now();
        let ours = self.config.root.is_dir() && bound.still_ours();
        if !ours {
            self.log.line("the repository or the socket is gone: stopping");
        }
        ours
    }

    fn send_client(&self, id: u64, msg: &Value) {
        if let Some((out, _)) = self.clients.get(&id)
            && let Ok(mut out) = out.lock()
        {
            let _ = write_frame(&mut *out, msg);
        }
    }

    fn on_client(&mut self, client: u64, msg: Value) {
        let method = msg.get("method").and_then(Value::as_str).map(str::to_owned);
        let id = msg.get("id").cloned();
        match method.as_deref() {
            Some("initialize") => self.initialize(client, id.unwrap_or(Value::Null), &msg),
            Some("initialized" | "exit") => {}
            Some("shutdown") => self.send_client(client, &json!({"jsonrpc": "2.0", "id": id, "result": null})),
            _ if !self.server_ready => self.backlog.push_back((client, msg)),
            Some("textDocument/didOpen") => {
                let open = self.docs.open(client, &msg);
                self.send_server_opt(open);
            }
            Some("textDocument/didChange") => {
                let change = self.docs.change(&msg, self.utf8);
                self.send_server_opt(change);
            }
            Some("textDocument/didClose") => {
                let close =
                    msg["params"]["textDocument"]["uri"].as_str().and_then(|uri| self.docs.release(client, uri));
                self.send_server_opt(close);
            }
            Some("$/cancelRequest") => self.cancel(client, &msg),
            Some(_) => self.forward(client, id, msg),
            // A client's answer to a request of the server's: the hub answers those itself.
            None => {}
        }
    }

    /// A client's `initialize`: the first starts the server; each gets the server's answer, now or when it comes
    /// (06.134).
    fn initialize(&mut self, client: u64, id: Value, msg: &Value) {
        if self.init_params.is_none() {
            self.init_params = msg.get("params").cloned();
        }
        if self.server.is_none() && !self.supervise(Life::StartRequested) {
            let why = self.config.command.clone().err().unwrap_or_else(|| "the server did not start".to_owned());
            self.send_client(client, &JsonRpc::error(&id, &why));
            return;
        }
        let Some(result) = self.init_result.clone() else {
            self.init_waiting.push((client, id));
            return;
        };
        self.send_client(client, &json!({"jsonrpc": "2.0", "id": id, "result": result}));
        self.mark_ready(client);
    }

    /// A client initialized: it gets the server's notifications.
    fn mark_ready(&mut self, client: u64) {
        if let Some(c) = self.clients.get_mut(&client) {
            c.1 = true;
        }
    }

    /// A client's `$/cancelRequest`, sent with the server's id of its request.
    fn cancel(&mut self, client: u64, msg: &Value) {
        let want = &msg["params"]["id"];
        let ours = self.waiting.iter().find_map(|(h, w)| match w {
            Waiting::Client(c, i) if *c == client && i == want => Some(*h),
            Waiting::Client(..) | Waiting::Initialize => None,
        });
        if let Some(h) = ours {
            self.send_server(&json!({"jsonrpc": "2.0", "method": "$/cancelRequest", "params": {"id": h}}));
        }
    }

    /// A client's request (its id mapped to one of the hub's) or notification, passed on.
    fn forward(&mut self, client: u64, id: Option<Value>, mut msg: Value) {
        if let Some(their) = id {
            self.next_id += 1;
            self.waiting.insert(self.next_id, Waiting::Client(client, their));
            msg["id"] = json!(self.next_id);
        }
        self.send_server(&msg);
    }

    fn client_gone(&mut self, client: u64) {
        self.log.line(&format!("client {client} left"));
        for uri in self.docs.of(client) {
            let close = self.docs.release(client, &uri);
            self.send_server_opt(close);
        }
        self.waiting.retain(|_, w| !matches!(w, Waiting::Client(c, _) if *c == client));
        self.backlog.retain(|(c, _)| *c != client);
        self.init_waiting.retain(|(c, _)| *c != client);
        self.clients.remove(&client);
        if self.clients.is_empty() {
            self.idle_since = Some(Instant::now());
        }
    }
}
