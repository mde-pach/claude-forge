//! Messages to and from a language server: the two framings, the two protocols a tool file names
//! (`protocol: lsp | tsserver`), and a [`Connection`] that numbers requests, waits for their answers (pipelined),
//! and answers the server's own requests.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use forge_core::world::proc::Invocation;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::child::{Piped, Process, Spawner, Stderr};
use crate::policy::{Supervision, Waits};

/// Reads one `Content-Length` framed message; `None` at the end of the stream. A body that is not JSON reads as
/// `null`.
pub fn read_frame(r: &mut impl BufRead) -> std::io::Result<Option<Value>> {
    let mut len: Option<usize> = None;
    loop {
        let mut line = String::new();
        if r.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let line = line.trim_end();
        if line.is_empty() {
            if len.is_some() {
                break;
            }
            continue;
        }
        if let Some((k, v)) = line.split_once(':')
            && k.eq_ignore_ascii_case("content-length")
        {
            len = v.trim().parse().ok();
        }
    }
    let mut body = vec![0; len.unwrap_or(0)];
    r.read_exact(&mut body)?;
    Ok(Some(serde_json::from_slice(&body).unwrap_or(Value::Null)))
}

/// Writes one `Content-Length` framed message.
pub fn write_frame(w: &mut (impl Write + ?Sized), msg: &Value) -> std::io::Result<()> {
    let body = serde_json::to_vec(msg)?;
    write!(w, "Content-Length: {}\r\n\r\n", body.len())?;
    w.write_all(&body)?;
    w.flush()
}

/// Writes one message as a JSON line.
pub fn write_line(w: &mut (impl Write + ?Sized), msg: &Value) -> std::io::Result<()> {
    let mut body = serde_json::to_vec(msg)?;
    body.push(b'\n');
    w.write_all(&body)?;
    w.flush()
}

/// The protocol a type-service server speaks (a server entry's `protocol`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    /// LSP: JSON-RPC 2.0, `Content-Length` frames both ways; an `initialize` handshake; `shutdown` then `exit`.
    Lsp,
    /// tsserver's: a JSON line per request (`seq`, `command`, `arguments`), framed answers keyed by `request_seq`.
    Tsserver,
}

/// A message from the server.
enum Incoming {
    /// The answer to request `id`: its result, or its error.
    Answer(i64, Result<Value, String>),
    /// The server's own request: its id, method and parameters.
    Request(Value, String, Value),
    /// Anything else (notifications, events).
    Other,
}

impl Protocol {
    fn request(self, id: i64, method: &str, params: Value) -> Value {
        match self {
            Protocol::Lsp => {
                json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
            }
            Protocol::Tsserver => {
                json!({"seq": id, "type": "request", "command": method, "arguments": params})
            }
        }
    }

    fn notification(self, id: i64, method: &str, params: Value) -> Value {
        match self {
            Protocol::Lsp => json!({"jsonrpc": "2.0", "method": method, "params": params}),
            Protocol::Tsserver => self.request(id, method, params),
        }
    }

    fn write(self, w: &mut (impl Write + ?Sized), msg: &Value) -> std::io::Result<()> {
        match self {
            Protocol::Lsp => write_frame(w, msg),
            Protocol::Tsserver => write_line(w, msg),
        }
    }

    fn incoming(self, msg: &Value) -> Incoming {
        match self {
            Protocol::Lsp => {
                let id = msg.get("id").filter(|i| !i.is_null());
                if let (Some(method), Some(id)) = (msg.get("method").and_then(Value::as_str), id) {
                    let params = msg.get("params").cloned().unwrap_or(Value::Null);
                    return Incoming::Request(id.clone(), method.to_owned(), params);
                }
                match id.and_then(Value::as_i64) {
                    Some(id) => {
                        let answer = match msg.get("error") {
                            Some(e) => Err(e.get("message").and_then(Value::as_str).unwrap_or("error").to_owned()),
                            None => Ok(msg.get("result").cloned().unwrap_or(Value::Null)),
                        };
                        Incoming::Answer(id, answer)
                    }
                    None => Incoming::Other,
                }
            }
            Protocol::Tsserver => {
                if msg.get("type").and_then(Value::as_str) != Some("response") {
                    return Incoming::Other;
                }
                let Some(id) = msg.get("request_seq").and_then(Value::as_i64) else {
                    return Incoming::Other;
                };
                let answer = if msg.get("success").and_then(Value::as_bool) == Some(true) {
                    Ok(msg.get("body").cloned().unwrap_or(Value::Null))
                } else {
                    Err(msg.get("message").and_then(Value::as_str).unwrap_or("failed").to_owned())
                };
                Incoming::Answer(id, answer)
            }
        }
    }

    fn reply(self, id: &Value, result: Value) -> Option<Value> {
        match self {
            Protocol::Lsp => Some(json!({"jsonrpc": "2.0", "id": id, "result": result})),
            Protocol::Tsserver => None,
        }
    }
}

/// Answers a request the server sends (LSP `workspace/configuration`, registrations): method and parameters in,
/// result out.
pub type Handler = Box<dyn Fn(&str, &Value) -> Value + Send + Sync>;

type Waiting = Arc<Mutex<HashMap<i64, Sender<Result<Value, String>>>>>;

/// A request sent, whose answer is waited for with [`Pending::wait`]: requests can be pipelined.
#[derive(Debug)]
pub struct Pending {
    rx: Receiver<Result<Value, String>>,
    wait: Duration,
    method: String,
}

/// Why a request got no answer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RequestError {
    /// No answer within the wait.
    #[error("{0} got no answer in time")]
    Timeout(String),
    /// The server exited.
    #[error("the language server exited")]
    Exited,
    /// The server answered with an error.
    #[error("{method}: {why}")]
    Failed {
        /// The request.
        method: String,
        /// What the server said.
        why: String,
    },
}

impl Pending {
    /// The answer.
    pub fn wait(self) -> Result<Value, RequestError> {
        match self.rx.recv_timeout(self.wait) {
            Ok(Ok(v)) => Ok(v),
            Ok(Err(why)) => Err(RequestError::Failed { method: self.method, why }),
            Err(RecvTimeoutError::Timeout) => Err(RequestError::Timeout(self.method)),
            Err(RecvTimeoutError::Disconnected) => Err(RequestError::Exited),
        }
    }
}

/// A language server process and its messages.
pub struct Connection {
    stdin: Arc<Mutex<Box<dyn Write + Send>>>,
    process: Mutex<Box<dyn Process>>,
    waiting: Waiting,
    next: AtomicI64,
    alive: Arc<AtomicBool>,
    protocol: Protocol,
    waits: Waits,
    grace: Duration,
}

impl std::fmt::Debug for Connection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Connection").field("protocol", &self.protocol).finish_non_exhaustive()
    }
}

/// What starting a connection needs.
pub struct Start<'a> {
    /// The port children start through.
    pub spawner: &'a dyn Spawner,
    /// The command line.
    pub invocation: Invocation,
    /// Where its stderr goes.
    pub stderr: Stderr,
    /// Its protocol.
    pub protocol: Protocol,
    /// Answers its own requests.
    pub handler: Option<Handler>,
    /// The supervision table (the stop grace).
    pub supervision: &'a Supervision,
    /// The waits.
    pub waits: &'a Waits,
}

impl Connection {
    /// Starts the server.
    pub fn start(start: Start<'_>) -> Result<Connection, crate::error::ServiceError> {
        let Piped { stdin, stdout, process } = start.spawner.spawn(&start.invocation, &start.stderr)?;
        let stdin = Arc::new(Mutex::new(stdin));
        let waiting: Waiting = Arc::default();
        let alive = Arc::new(AtomicBool::new(true));
        {
            let (waiting, alive, stdin) = (waiting.clone(), alive.clone(), stdin.clone());
            let (protocol, handler) = (start.protocol, start.handler);
            std::thread::spawn(move || {
                read_loop(stdout, protocol, &waiting, &stdin, handler.as_ref());
                alive.store(false, Ordering::SeqCst);
                if let Ok(mut w) = waiting.lock() {
                    w.clear();
                }
            });
        }
        Ok(Connection {
            stdin,
            process: Mutex::new(process),
            waiting,
            next: AtomicI64::new(0),
            alive,
            protocol: start.protocol,
            waits: *start.waits,
            grace: start.supervision.stop_grace,
        })
    }

    /// Whether it still runs.
    pub fn alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    /// Its protocol.
    pub fn protocol(&self) -> Protocol {
        self.protocol
    }

    fn write(&self, msg: &Value) -> bool {
        let Ok(mut w) = self.stdin.lock() else {
            return false;
        };
        self.protocol.write(&mut **w, msg).is_ok()
    }

    /// Sends a request (`method` and `params` as the protocol names them: an LSP method, a tsserver command).
    pub fn request(&self, method: &str, params: Value) -> Pending {
        self.request_within(method, params, self.waits.language_request)
    }

    /// Sends a request whose answer is waited for at most `wait`.
    pub fn request_within(&self, method: &str, params: Value, wait: Duration) -> Pending {
        let id = self.next.fetch_add(1, Ordering::SeqCst) + 1;
        let (tx, rx) = mpsc::channel();
        if let Ok(mut w) = self.waiting.lock() {
            w.insert(id, tx);
        }
        if !self.write(&self.protocol.request(id, method, params))
            && let Ok(mut w) = self.waiting.lock()
        {
            w.remove(&id);
        }
        Pending { rx, wait, method: method.to_owned() }
    }

    /// Sends a notification (a tsserver command whose answer is not waited for).
    pub fn notify(&self, method: &str, params: Value) {
        let id = self.next.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = self.write(&self.protocol.notification(id, method, params));
    }

    /// Ends the server: LSP `shutdown` and `exit`, then a kill after the grace.
    pub fn stop(&self) {
        if self.alive() && self.protocol == Protocol::Lsp {
            let _ = self.request_within("shutdown", Value::Null, self.grace).wait();
            self.notify("exit", Value::Null);
        }
        if let Ok(mut p) = self.process.lock() {
            crate::child::end(&mut **p, self.grace, self.waits.poll);
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        if let Ok(mut p) = self.process.lock()
            && !p.exited()
        {
            p.kill();
        }
    }
}

fn read_loop(
    stdout: impl Read,
    protocol: Protocol,
    waiting: &Waiting,
    stdin: &Mutex<Box<dyn Write + Send>>,
    handler: Option<&Handler>,
) {
    let mut r = BufReader::new(stdout);
    while let Ok(Some(msg)) = read_frame(&mut r) {
        match protocol.incoming(&msg) {
            Incoming::Request(id, method, params) => {
                let result = handler.map_or(Value::Null, |h| h(&method, &params));
                if let (Some(reply), Ok(mut w)) = (protocol.reply(&id, result), stdin.lock()) {
                    let _ = protocol.write(&mut **w, &reply);
                }
            }
            Incoming::Answer(id, answer) => {
                let tx = waiting.lock().ok().and_then(|mut w| w.remove(&id));
                if let Some(tx) = tx {
                    let _ = tx.send(answer);
                }
            }
            Incoming::Other => {}
        }
    }
}
