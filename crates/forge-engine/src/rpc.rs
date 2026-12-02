//! A language server process and its JSON messages: LSP (JSON-RPC with `Content-Length` frames both
//! ways, [`Lsp`]) or another [`Protocol`] a pack's code speaks (tsserver's).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

/// How a server's messages are shaped. Both ways a message is a JSON value; what the server
/// sends is framed by `Content-Length` headers (LSP's framing: [`Lsp`]); how the client frames
/// its own, numbers its requests and reads an answer is the protocol's.
pub trait Protocol: Send + Sync + 'static {
    /// A request numbered `id`.
    fn request(&self, id: i64, method: &str, params: Value) -> Value;
    /// A notification; `id` a fresh number, for a protocol that numbers every message.
    fn notification(&self, id: i64, method: &str, params: Value) -> Value;
    /// Whether a notification takes a number of the requests' sequence.
    fn numbered_notifications(&self) -> bool {
        false
    }
    /// Writes one message to the server.
    fn write(&self, w: &mut dyn Write, msg: &Value) -> std::io::Result<()>;
    /// What a message from the server is.
    fn incoming(&self, msg: &Value) -> Incoming;
    /// The reply to the server's request `id`.
    fn reply(&self, id: &Value, result: Value) -> Value;
    /// Whether it is asked to end (LSP's `shutdown`, then `exit`) before it is killed.
    fn shuts_down(&self) -> bool {
        false
    }
}

/// A message from the server.
pub enum Incoming {
    /// The answer to request `id` (`null` for an error).
    Answer(i64, Value),
    /// The server's own request: its id, method and parameters.
    Request(Value, String, Value),
    /// Anything else (events, notifications).
    Other,
}

/// LSP: JSON-RPC 2.0 with `Content-Length` frames both ways.
pub struct Lsp;

impl Protocol for Lsp {
    fn request(&self, id: i64, method: &str, params: Value) -> Value {
        json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
    }

    fn notification(&self, _id: i64, method: &str, params: Value) -> Value {
        json!({"jsonrpc": "2.0", "method": method, "params": params})
    }

    fn write(&self, w: &mut dyn Write, msg: &Value) -> std::io::Result<()> {
        let body = serde_json::to_vec(msg)?;
        write!(w, "Content-Length: {}\r\n\r\n", body.len())?;
        w.write_all(&body)?;
        w.flush()
    }

    fn incoming(&self, msg: &Value) -> Incoming {
        let request = msg.get("id").is_some_and(|i| !i.is_null());
        if let (Some(method), true) = (msg.get("method").and_then(Value::as_str), request) {
            let params = msg.get("params").cloned().unwrap_or(Value::Null);
            return Incoming::Request(msg["id"].clone(), method.to_owned(), params);
        }
        match msg.get("id").and_then(Value::as_i64) {
            Some(id) => Incoming::Answer(id, msg.get("result").cloned().unwrap_or(Value::Null)),
            None => Incoming::Other,
        }
    }

    fn reply(&self, id: &Value, result: Value) -> Value {
        json!({"jsonrpc": "2.0", "id": id, "result": result})
    }

    fn shuts_down(&self) -> bool {
        true
    }
}

/// Answers a request the server sends (LSP `workspace/configuration`, registrations).
pub type Handler = Box<dyn Fn(&str, &Value) -> Value + Send + Sync>;

type Waiting = Arc<Mutex<HashMap<i64, Sender<Value>>>>;

pub struct Rpc {
    stdin: Arc<Mutex<ChildStdin>>,
    child: Mutex<Child>,
    waiting: Waiting,
    next: AtomicI64,
    alive: Arc<AtomicBool>,
    protocol: Arc<dyn Protocol>,
    /// How long a request may take.
    pub timeout: Duration,
}

/// A request sent, whose answer is waited for with [`Pending::wait`]: requests can be pipelined.
pub struct Pending {
    rx: Receiver<Value>,
    timeout: Duration,
    what: String,
}

impl Pending {
    /// The result (`null` for an error response).
    pub fn wait(self) -> Result<Value, String> {
        self.rx.recv_timeout(self.timeout).map_err(|e| match e {
            mpsc::RecvTimeoutError::Timeout => format!("{} got no answer in time", self.what),
            mpsc::RecvTimeoutError::Disconnected => "the language server exited".to_owned(),
        })
    }
}

impl Rpc {
    /// Starts `cmd` with piped stdio; `stderr` gets the server's stderr (a log file, or null).
    pub fn spawn(
        mut cmd: Command,
        protocol: Arc<dyn Protocol>,
        stderr: Stdio,
        handler: Option<Handler>,
    ) -> Result<Rpc, String> {
        let program = cmd.get_program().to_string_lossy().into_owned();
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(stderr)
            .spawn()
            .map_err(|e| format!("cannot run {program}: {e}"))?;
        let stdin = Arc::new(Mutex::new(child.stdin.take().expect("piped stdin")));
        let stdout = child.stdout.take().expect("piped stdout");
        let waiting: Waiting = Arc::default();
        let alive = Arc::new(AtomicBool::new(true));
        {
            let waiting = waiting.clone();
            let alive = alive.clone();
            let stdin = stdin.clone();
            let protocol = protocol.clone();
            std::thread::spawn(move || {
                read_loop(stdout, &*protocol, &waiting, &stdin, handler.as_ref());
                alive.store(false, Ordering::SeqCst);
                waiting.lock().expect("waiting").clear();
            });
        }
        Ok(Rpc {
            stdin,
            child: Mutex::new(child),
            waiting,
            next: AtomicI64::new(0),
            alive,
            protocol,
            timeout: Duration::from_secs(60),
        })
    }

    pub fn alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    fn write(&self, msg: &Value) -> Result<(), String> {
        let mut w = self.stdin.lock().expect("stdin");
        self.protocol
            .write(&mut *w, msg)
            .map_err(|_| "the language server exited".to_owned())
    }

    /// A request (`method` and `params` as the protocol shapes them: a tsserver command and its
    /// arguments).
    pub fn request(&self, method: &str, params: Value) -> Pending {
        let id = self.next.fetch_add(1, Ordering::SeqCst) + 1;
        let (tx, rx) = mpsc::channel();
        self.waiting.lock().expect("waiting").insert(id, tx);
        let msg = self.protocol.request(id, method, params);
        if self.write(&msg).is_err() {
            self.waiting.lock().expect("waiting").remove(&id);
        }
        Pending {
            rx,
            timeout: self.timeout,
            what: method.to_owned(),
        }
    }

    /// A notification (a tsserver command whose answer is not waited for).
    pub fn notify(&self, method: &str, params: Value) {
        let id = if self.protocol.numbered_notifications() {
            self.next.fetch_add(1, Ordering::SeqCst) + 1
        } else {
            0
        };
        let msg = self.protocol.notification(id, method, params);
        let _ = self.write(&msg);
    }

    /// Ends the server: LSP `shutdown` + `exit` (answered within a second), then a kill.
    pub fn stop(&self) {
        if self.alive() && self.protocol.shuts_down() {
            let p = self.request("shutdown", Value::Null);
            let _ = p.rx.recv_timeout(Duration::from_secs(1));
            self.notify("exit", Value::Null);
        }
        let mut child = self.child.lock().expect("child");
        for _ in 0..20 {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

impl Drop for Rpc {
    fn drop(&mut self) {
        let mut child = self.child.lock().expect("child");
        if !matches!(child.try_wait(), Ok(Some(_))) {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn read_loop(
    stdout: impl Read,
    protocol: &dyn Protocol,
    waiting: &Waiting,
    stdin: &Mutex<ChildStdin>,
    handler: Option<&Handler>,
) {
    let mut r = BufReader::new(stdout);
    let mut line = String::new();
    loop {
        let mut length: Option<usize> = None;
        loop {
            line.clear();
            match r.read_line(&mut line) {
                Ok(0) | Err(_) => return,
                Ok(_) => {}
            }
            let t = line.trim();
            if t.is_empty() {
                if length.is_some() {
                    break;
                }
                continue;
            }
            if let Some((k, v)) = t.split_once(':') {
                if k.eq_ignore_ascii_case("content-length") {
                    length = v.trim().parse().ok();
                }
            }
        }
        let mut body = vec![0; length.unwrap_or(0)];
        if r.read_exact(&mut body).is_err() {
            return;
        }
        let Ok(msg) = serde_json::from_slice::<Value>(&body) else {
            continue;
        };
        match protocol.incoming(&msg) {
            Incoming::Request(id, method, params) => {
                let result = handler.map(|h| h(&method, &params)).unwrap_or(Value::Null);
                let reply = protocol.reply(&id, result);
                let mut w = stdin.lock().expect("stdin");
                let _ = protocol.write(&mut *w, &reply);
            }
            Incoming::Answer(id, result) => {
                let tx = waiting.lock().expect("waiting").remove(&id);
                if let Some(tx) = tx {
                    let _ = tx.send(result);
                }
            }
            Incoming::Other => {}
        }
    }
}
