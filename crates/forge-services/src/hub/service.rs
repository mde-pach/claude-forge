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

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use forge_core::world::clock::Clock;
use forge_core::world::proc::{Invocation, PipedChild, Proc};
use std::process::ChildStdin;
use serde::Serialize;
use serde_json::{Value, json};

use super::HubConfig;
use crate::child::{Piped, Stderr};
use crate::control::{Control, Health};
use crate::error::ServiceError;
use crate::lifecycle::{Effect, Event as Life, Refusal, State, Supervisor};
use crate::policy::{Supervision, Waits};
use crate::rpc::{read_frame, write_frame};
use crate::server::Place;
use crate::socket::Bound;
use crate::start::save_record;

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
    notes: Vec<String>,
}

enum Event {
    Client(u64, Arc<Mutex<UnixStream>>),
    FromClient(u64, Value),
    ClientGone(u64),
    FromServer(u64, Value),
    ServerGone(u64),
    Stop,
}

struct Server {
    stdin: ChildStdin,
    process: PipedChild,
}

struct Doc {
    text: String,
    version: i64,
    language: String,
    clients: BTreeSet<u64>,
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
    server: Option<Server>,
    generation: u64,
    init_params: Option<Value>,
    init_result: Option<Value>,
    init_waiting: Vec<(u64, Value)>,
    backlog: VecDeque<(u64, Value)>,
    waiting: HashMap<i64, Waiting>,
    next_id: i64,
    docs: BTreeMap<String, Doc>,
    server_ready: bool,
    utf8: bool,
    idle_since: Option<Instant>,
    log: Option<std::fs::File>,
    log_path: PathBuf,
    started: Instant,
    /// When the running server was started, until it answers `initialize`.
    starting_since: Option<Instant>,
}

/// Serves the hub of `config` until it has been idle, is stopped, its server gave up, or its repository or socket
/// is gone. Fails when another hub answers on the socket (06.116).
pub fn serve(config: HubConfig, place: &Place, world: HubWorld<'_>) -> Result<(), ServiceError> {
    let addr = place.socket.clone().ok_or_else(|| ServiceError::Unknown(config.language.to_string()))?;
    let (listener, bound) = Bound::bind(&addr)?;
    let status = Arc::new(Mutex::new(HubStatus {
        health: Health { pid: std::process::id(), fingerprint: config.fingerprint.clone() },
        clients: 0,
        server: State::Absent.name(),
        notes: Vec::new(),
    }));
    let (tx, rx) = channel();
    {
        let (tx, status) = (tx.clone(), status.clone());
        std::thread::spawn(move || accept(listener, &tx, &status));
    }
    if let Some(dir) = place.log.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let log = std::fs::OpenOptions::new().create(true).append(true).open(&place.log).ok();
    let mut hub = Hub {
        supervisor: Supervisor::new(config.label.clone()),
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
        docs: BTreeMap::new(),
        server_ready: false,
        utf8: false,
        idle_since: Some(Instant::now()),
        log,
        log_path: place.log.clone(),
        started: Instant::now(),
        starting_since: None,
    };
    let end = hub.run(&rx, &bound, &place.log);
    hub.stop_server();
    bound.release();
    let mut record = Supervisor::new(hub.config.label.clone());
    record.state = State::Ready { fingerprint: hub.config.fingerprint.clone() };
    record.step(end, world.clock.since_epoch(), world.supervision);
    let _ = save_record(place, &record);
    Ok(())
}

fn accept(listener: std::os::unix::net::UnixListener, tx: &Sender<Event>, status: &Arc<Mutex<HubStatus>>) {
    let mut next = 0u64;
    for conn in listener.incoming() {
        let Ok(conn) = conn else { continue };
        let Ok(reader) = conn.try_clone() else {
            continue;
        };
        let mut reader = BufReader::new(reader);
        let control = reader.fill_buf().is_ok_and(|b| b.first() == Some(&b'{'));
        if control {
            let (tx, status) = (tx.clone(), status.clone());
            std::thread::spawn(move || control_connection(reader, conn, &tx, &status));
            continue;
        }
        next += 1;
        let id = next;
        if tx.send(Event::Client(id, Arc::new(Mutex::new(conn)))).is_err() {
            return;
        }
        let tx = tx.clone();
        std::thread::spawn(move || {
            while let Ok(Some(msg)) = read_frame(&mut reader) {
                if tx.send(Event::FromClient(id, msg)).is_err() {
                    return;
                }
            }
            let _ = tx.send(Event::ClientGone(id));
        });
    }
}

fn control_connection(
    mut reader: BufReader<UnixStream>,
    mut out: UnixStream,
    tx: &Sender<Event>,
    status: &Mutex<HubStatus>,
) {
    let mut line = String::new();
    while reader.read_line(&mut line).is_ok_and(|n| n > 0) {
        let answer = match serde_json::from_str::<Control>(&line) {
            Ok(Control::Ping) => json!({"status": status.lock().ok().map(|s| s.clone())}),
            Ok(Control::Stop) => {
                let _ = tx.send(Event::Stop);
                json!({"stopping": true})
            }
            Err(e) => json!({"error": format!("unreadable request: {e}")}),
        };
        line.clear();
        if crate::rpc::write_line(&mut out, &answer).is_err() {
            return;
        }
    }
}

/// A `file://` URI's last segment, for the workspace folder's name.
fn folder_name(root: &Path) -> String {
    root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

impl Hub<'_> {
    fn log(&mut self, msg: &str) {
        let t = self.started.elapsed().as_secs_f64();
        if let Some(f) = self.log.as_mut() {
            let _ = writeln!(f, "{t:>9.3} {msg}");
        }
    }

    fn publish(&self) {
        if let Ok(mut s) = self.status.lock() {
            s.clients = self.clients.len();
            s.server = self.supervisor.state.name();
        }
    }

    fn note(&mut self, text: String) {
        self.log(&text);
        if let Ok(mut s) = self.status.lock() {
            s.notes.push(text);
        }
    }

    fn run(&mut self, rx: &Receiver<Event>, bound: &Bound, log: &Path) -> Life {
        let mut checked = Instant::now();
        let tick = self.world.waits.ping;
        self.log(&format!("hub for {} ({})", self.config.language, log.display()));
        loop {
            match rx.recv_timeout(tick) {
                Ok(Event::Client(id, out)) => {
                    self.log(&format!("client {id} connected"));
                    self.clients.insert(id, (out, false));
                    self.idle_since = None;
                }
                Ok(Event::FromClient(id, msg)) => self.on_client(id, msg),
                Ok(Event::ClientGone(id)) => self.client_gone(id),
                Ok(Event::FromServer(g, msg)) if g == self.generation => self.on_server(msg),
                Ok(Event::ServerGone(g)) if g == self.generation => {
                    if self.server_gone() {
                        return Life::Stopped;
                    }
                }
                Ok(Event::Stop) => {
                    self.log("asked to stop");
                    return Life::Stopped;
                }
                Ok(_) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Life::Stopped,
            }
            if self.starting_since.is_some_and(|t| t.elapsed() >= self.world.supervision.start_wait) {
                self.starting_since = None;
                self.stop_server();
                let why = format!("no `initialize` answer within {} s", self.world.supervision.start_wait.as_secs());
                if !self.supervise(Life::StartFailed(why)) {
                    return Life::Stopped;
                }
            }
            self.publish();
            if self.idle_since.is_some_and(|s| s.elapsed() >= self.world.supervision.idle_stop) {
                self.log("idle: stopping");
                return Life::Idle;
            }
            if checked.elapsed() >= self.world.supervision.orphan_check {
                checked = Instant::now();
                if !self.config.root.is_dir() || !bound.still_ours() {
                    self.log("the repository or the socket is gone: stopping");
                    return Life::Idle;
                }
            }
        }
    }

    fn send_client(&self, id: u64, msg: &Value) {
        if let Some((out, _)) = self.clients.get(&id)
            && let Ok(mut out) = out.lock()
        {
            let _ = write_frame(&mut *out, msg);
        }
    }

    fn send_server(&mut self, msg: &Value) {
        if let Some(s) = self.server.as_mut() {
            let _ = write_frame(&mut s.stdin, msg);
        }
    }

    /// Steps the server's supervisor and performs its effects; `false` when it may not run (refused, gave up).
    fn supervise(&mut self, event: Life) -> bool {
        let mut effects = self.supervisor.step(event, self.world.clock.since_epoch(), self.world.supervision);
        let mut ok = true;
        while !effects.is_empty() {
            let mut next = Vec::new();
            for e in effects {
                match e {
                    Effect::Note(n) => self.note(n.text),
                    Effect::Refuse(Refusal::Disabled | Refusal::GaveUp(_) | Refusal::Failed(_)) => ok = false,
                    Effect::Stop => self.stop_server(),
                    Effect::Spawn => {
                        if let Some(event) = self.start_server() {
                            let now = self.world.clock.since_epoch();
                            next.extend(self.supervisor.step(event, now, self.world.supervision));
                        }
                    }
                }
            }
            effects = next;
        }
        self.publish();
        if let State::GaveUp { why } | State::Failed { why, .. } = &self.supervisor.state {
            let why = why.clone();
            for (client, id) in std::mem::take(&mut self.init_waiting) {
                let error = json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32603, "message": why}});
                self.send_client(client, &error);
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
        let inv = Invocation::new(program).args(args).cwd(&self.config.root);
        let log = Stderr::Log(self.log_path.clone());
        let Piped { stdin, stdout, process } = match crate::child::spawn(self.world.proc, &inv, &log) {
            Ok(p) => p,
            Err(e) => return Some(Life::StartFailed(e.to_string())),
        };
        self.generation += 1;
        let generation = self.generation;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let mut r = BufReader::new(stdout);
            while let Ok(Some(msg)) = read_frame(&mut r) {
                if tx.send(Event::FromServer(generation, msg)).is_err() {
                    return;
                }
            }
            let _ = tx.send(Event::ServerGone(generation));
        });
        self.server = Some(Server { stdin, process });
        self.server_ready = false;
        self.log(&format!("server started ({generation})"));
        self.starting_since = Some(Instant::now());
        self.handshake();
        None
    }

    fn stop_server(&mut self) {
        if let Some(mut s) = self.server.take() {
            let _ = write_frame(&mut s.stdin, &json!({"jsonrpc": "2.0", "id": -1, "method": "shutdown"}));
            let _ = write_frame(&mut s.stdin, &json!({"jsonrpc": "2.0", "method": "exit"}));
            drop(s.stdin);
            crate::child::end(&mut s.process, self.world.supervision.stop_grace, self.world.waits.poll);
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

    fn on_client(&mut self, client: u64, msg: Value) {
        let method = msg.get("method").and_then(Value::as_str).map(str::to_owned);
        let id = msg.get("id").cloned();
        match method.as_deref() {
            Some("initialize") => {
                let id = id.unwrap_or(Value::Null);
                if self.init_params.is_none() {
                    self.init_params = msg.get("params").cloned();
                }
                if self.server.is_none() && !self.supervise(Life::StartRequested) {
                    let why =
                        self.config.command.clone().err().unwrap_or_else(|| "the server did not start".to_owned());
                    self.send_client(
                        client,
                        &json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32603, "message": why}}),
                    );
                    return;
                }
                if let Some(result) = self.init_result.clone() {
                    self.send_client(client, &json!({"jsonrpc": "2.0", "id": id, "result": result}));
                    if let Some(c) = self.clients.get_mut(&client) {
                        c.1 = true;
                    }
                    return;
                }
                self.init_waiting.push((client, id));
                return;
            }
            Some("initialized" | "exit") => return,
            Some("shutdown") => {
                self.send_client(client, &json!({"jsonrpc": "2.0", "id": id, "result": null}));
                return;
            }
            _ => {}
        }
        if !self.server_ready {
            self.backlog.push_back((client, msg));
            return;
        }
        match method.as_deref() {
            Some("textDocument/didOpen") => self.did_open(client, &msg),
            Some("textDocument/didChange") => self.did_change(&msg),
            Some("textDocument/didClose") => {
                if let Some(uri) = msg["params"]["textDocument"]["uri"].as_str() {
                    self.release(client, uri);
                }
            }
            Some("$/cancelRequest") => {
                let want = msg["params"]["id"].clone();
                let ours = self.waiting.iter().find_map(|(h, w)| match w {
                    Waiting::Client(c, i) if *c == client && *i == want => Some(*h),
                    Waiting::Client(..) | Waiting::Initialize => None,
                });
                if let Some(h) = ours {
                    self.send_server(&json!({"jsonrpc": "2.0", "method": "$/cancelRequest", "params": {"id": h}}));
                }
            }
            Some(_) => match id {
                Some(their) => {
                    self.next_id += 1;
                    let ours = self.next_id;
                    self.waiting.insert(ours, Waiting::Client(client, their));
                    let mut m = msg;
                    m["id"] = json!(ours);
                    self.send_server(&m);
                }
                None => self.send_server(&msg),
            },
            // A client's answer to a request of the server's: the hub answers those itself.
            None => {}
        }
    }

    fn did_open(&mut self, client: u64, msg: &Value) {
        let td = &msg["params"]["textDocument"];
        let Some(uri) = td["uri"].as_str().map(str::to_owned) else {
            return;
        };
        let text = td["text"].as_str().unwrap_or_default().to_owned();
        let language = td["languageId"].as_str().unwrap_or_default().to_owned();
        let change = match self.docs.get_mut(&uri) {
            Some(doc) => {
                doc.clients.insert(client);
                (doc.text != text).then(|| {
                    doc.text = text;
                    doc.version += 1;
                    json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
                        "textDocument": {"uri": uri, "version": doc.version}, "contentChanges": [{"text": doc.text}]}})
                })
            }
            None => {
                let open = json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
                    "textDocument": {"uri": uri, "languageId": language, "version": 1, "text": text}}});
                self.docs.insert(uri, Doc { text, version: 1, language, clients: BTreeSet::from([client]) });
                Some(open)
            }
        };
        if let Some(m) = change {
            self.send_server(&m);
        }
    }

    fn did_change(&mut self, msg: &Value) {
        let Some(uri) = msg["params"]["textDocument"]["uri"].as_str() else {
            return;
        };
        let utf8 = self.utf8;
        let Some(doc) = self.docs.get_mut(uri) else {
            return;
        };
        for change in msg["params"]["contentChanges"].as_array().into_iter().flatten() {
            let Some(text) = change["text"].as_str() else {
                continue;
            };
            match change.get("range") {
                Some(range) => {
                    let start = offset(&doc.text, &range["start"], utf8);
                    let end = offset(&doc.text, &range["end"], utf8);
                    if start <= end {
                        doc.text.replace_range(start..end, text);
                    }
                }
                None => text.clone_into(&mut doc.text),
            }
        }
        doc.version += 1;
        let m = json!({"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
            "textDocument": {"uri": uri, "version": doc.version}, "contentChanges": [{"text": doc.text}]}});
        self.send_server(&m);
    }

    /// `client` no longer has `uri` open: the server's copy closes with its last client.
    fn release(&mut self, client: u64, uri: &str) {
        let Some(doc) = self.docs.get_mut(uri) else {
            return;
        };
        doc.clients.remove(&client);
        if doc.clients.is_empty() {
            self.docs.remove(uri);
            self.send_server(
                &json!({"jsonrpc": "2.0", "method": "textDocument/didClose", "params": {"textDocument": {"uri": uri}}}),
            );
        }
    }

    fn client_gone(&mut self, client: u64) {
        self.log(&format!("client {client} left"));
        let uris: Vec<String> =
            self.docs.iter().filter(|(_, d)| d.clients.contains(&client)).map(|(u, _)| u.clone()).collect();
        for u in uris {
            self.release(client, &u);
        }
        self.waiting.retain(|_, w| !matches!(w, Waiting::Client(c, _) if *c == client));
        self.backlog.retain(|(c, _)| *c != client);
        self.init_waiting.retain(|(c, _)| *c != client);
        self.clients.remove(&client);
        if self.clients.is_empty() {
            self.idle_since = Some(Instant::now());
        }
    }

    fn on_server(&mut self, msg: Value) {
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
                let result = match method.as_str() {
                    "workspace/configuration" => {
                        Value::Array(vec![Value::Null; msg["params"]["items"].as_array().map_or(0, Vec::len)])
                    }
                    "workspace/workspaceFolders" => json!([{
                        "uri": crate::client::uri(&self.config.root),
                        "name": folder_name(&self.config.root),
                    }]),
                    _ => Value::Null,
                };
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
        let opens: Vec<Value> = self
            .docs
            .iter()
            .map(|(uri, d)| {
                json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {
                "textDocument": {"uri": uri, "languageId": d.language, "version": d.version, "text": d.text}}})
            })
            .collect();
        for o in opens {
            self.send_server(&o);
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
            if let Some(c) = self.clients.get_mut(&client) {
                c.1 = true;
            }
        }
        for (client, m) in std::mem::take(&mut self.backlog) {
            self.on_client(client, m);
        }
    }

    /// The server exited: requests in flight are answered with an error, and the supervisor decides whether it
    /// starts again (06.137). `true` when the hub ends (its server gave up).
    fn server_gone(&mut self) -> bool {
        if let Some(mut s) = self.server.take() {
            let _ = crate::child::exited(&mut s.process);
        }
        self.server_ready = false;
        self.log("server exited");
        let lost: Vec<(u64, Value)> = self
            .waiting
            .drain()
            .filter_map(|(_, w)| match w {
                Waiting::Client(c, id) => Some((c, id)),
                Waiting::Initialize => None,
            })
            .collect();
        for (client, id) in lost {
            self.send_client(
                client,
                &json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32603,
                "message": "The language server restarted; make the request again."}}),
            );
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

/// The byte offset of an LSP position (`line`, `character` in UTF-16 code units, or bytes when the server chose
/// UTF-8), clamped to the text.
fn offset(text: &str, pos: &Value, utf8: bool) -> usize {
    let line = pos["line"].as_u64().and_then(|l| usize::try_from(l).ok()).unwrap_or(0);
    let character = pos["character"].as_u64().and_then(|c| usize::try_from(c).ok()).unwrap_or(0);
    let mut start = 0;
    for _ in 0..line {
        match text[start..].find('\n') {
            Some(i) => start += i + 1,
            None => return text.len(),
        }
    }
    let end = text[start..].find('\n').map_or(text.len(), |i| start + i);
    let line_text = &text[start..end];
    if utf8 {
        let mut c = character.min(line_text.len());
        while !line_text.is_char_boundary(c) {
            c -= 1;
        }
        return start + c;
    }
    let mut units = 0;
    for (i, ch) in line_text.char_indices() {
        if units >= character {
            return start + i;
        }
        units += ch.len_utf16();
    }
    end
}
