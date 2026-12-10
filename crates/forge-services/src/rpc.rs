//! Messages to and from a language server: `Content-Length` framing, and a [`Connection`] that numbers requests,
//! waits for their answers (pipelined) and answers the server's own requests, in the [`Wire`] its code gives.
//! [`Clients`] is the SDK's `LanguageClients` port over it (resolution 116), which the type service hands each
//! language's `start`.

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use forge_core::world::proc::{Invocation, Proc};
use forge_sdk::types::{
    self as sdk, Incoming, LanguageClients, LanguageConnection, Listener, ServerError, ServerLaunch, Wire,
};
use serde_json::Value;

use crate::child::{Child, Framing, Spawn, Stderr};
use crate::policy::{Supervision, Waits};

/// Reads one `Content-Length` framed body; `None` at the end of the stream.
pub fn read_body(r: &mut impl BufRead) -> std::io::Result<Option<Vec<u8>>> {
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
    Ok(Some(body))
}

/// Reads one `Content-Length` framed message; `None` at the end of the stream. A body that is not JSON reads as
/// `null`.
pub fn read_frame(r: &mut impl BufRead) -> std::io::Result<Option<Value>> {
    Ok(read_body(r)?.map(|b| serde_json::from_slice(&b).unwrap_or(Value::Null)))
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

type Waiting = Arc<Mutex<HashMap<i64, Sender<Result<Value, String>>>>>;

/// The server's notifications not yet taken, the oldest dropped past [`NOTICES_KEPT`].
type Notices = Arc<(Mutex<VecDeque<(String, Value)>>, Condvar)>;

/// Who else hears the server's notifications (relayed clients, 06.133).
type Listeners = Arc<Mutex<Vec<Listener>>>;

/// How many notifications a connection keeps for its client.
const NOTICES_KEPT: usize = 10_000;

/// What starting a connection needs beyond the launch.
#[derive(Clone, Copy)]
pub struct ClientWorld<'a> {
    /// The process runner children start through.
    pub proc: &'a Proc,
    /// The supervision table (the stop grace).
    pub supervision: &'a Supervision,
    /// The waits.
    pub waits: &'a Waits,
}

/// A language server process and its messages.
pub struct Connection {
    child: Child,
    wire: Arc<dyn Wire>,
    waiting: Waiting,
    notices: Notices,
    listeners: Listeners,
    next: AtomicI64,
    alive: Arc<AtomicBool>,
    waits: Waits,
    grace: Duration,
}

impl Connection {
    /// Starts the server `launch` resolved, speaking `wire`.
    pub fn start(
        launch: &ServerLaunch,
        wire: Box<dyn Wire>,
        world: ClientWorld<'_>,
    ) -> Result<Connection, ServerError> {
        let (program, args) =
            launch.command.split_first().ok_or_else(|| ServerError::Failed("the server has no command".to_owned()))?;
        let invocation = Invocation::new(program).args(args).cwd(&launch.root);
        let wire: Arc<dyn Wire> = Arc::from(wire);
        let waiting: Waiting = Arc::default();
        let notices: Notices = Arc::default();
        let listeners: Listeners = Arc::default();
        let alive = Arc::new(AtomicBool::new(true));
        let spawn = Spawn {
            proc: world.proc,
            invocation: &invocation,
            stderr: Stderr::Log(launch.log.clone()),
            writes: if wire.lines() { Framing::Line } else { Framing::Frame },
            reads: Framing::Frame,
        };
        let on_message = {
            let (wire, waiting, notices, listeners) =
                (wire.clone(), waiting.clone(), notices.clone(), listeners.clone());
            move |input: &crate::child::Input, body: String| {
                match wire.incoming(&serde_json::from_str(&body).unwrap_or(Value::Null)) {
                    Incoming::Request(reply) => {
                        input.send(&reply.to_string());
                    }
                    Incoming::Answer(id, answer) => {
                        if let Some(tx) = waiting.lock().ok().and_then(|mut w| w.remove(&id)) {
                            let _ = tx.send(answer);
                        }
                    }
                    Incoming::Notice(method, params) => {
                        if let Ok(mut l) = listeners.lock() {
                            l.retain(|hear| hear(&method, &params));
                        }
                        let (kept, arrived) = &*notices;
                        if let Ok(mut q) = kept.lock() {
                            if q.len() == NOTICES_KEPT {
                                q.pop_front();
                            }
                            q.push_back((method, params));
                            arrived.notify_all();
                        }
                    }
                    Incoming::Other => {}
                }
                true
            }
        };
        let on_end = {
            let (alive, waiting) = (alive.clone(), waiting.clone());
            move || {
                alive.store(false, Ordering::SeqCst);
                if let Ok(mut w) = waiting.lock() {
                    w.clear();
                }
            }
        };
        let child = Child::start(spawn, on_message, on_end).map_err(|e| ServerError::Failed(e.to_string()))?;
        Ok(Connection {
            child,
            wire,
            waiting,
            notices,
            listeners,
            next: AtomicI64::new(0),
            alive,
            waits: *world.waits,
            grace: world.supervision.stop_grace,
        })
    }

    /// Sends `method`: the receiver of its answer when one is `awaited`.
    fn send(&self, method: &str, params: Value, awaited: bool) -> mpsc::Receiver<Result<Value, String>> {
        let id = self.next.fetch_add(1, Ordering::SeqCst) + 1;
        let (tx, rx) = mpsc::channel();
        if awaited && let Ok(mut w) = self.waiting.lock() {
            w.insert(id, tx);
        }
        let sent = self.child.input.send(&self.wire.message(id, method, params, awaited).to_string());
        if !sent && let Ok(mut w) = self.waiting.lock() {
            w.remove(&id);
        }
        rx
    }
}

impl LanguageConnection for Connection {
    fn alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    fn stop(&mut self) {
        self.child.end(self.grace, self.waits.poll);
    }

    fn request(&self, method: &str, params: Value) -> sdk::Pending {
        let rx = self.send(method, params, true);
        let (wait, method) = (self.waits.language_request, method.to_owned());
        sdk::Pending::new(move || match rx.recv_timeout(wait) {
            Ok(Ok(v)) => Ok(v),
            Ok(Err(why)) => Err(ServerError::Failed(format!("{method}: {why}"))),
            Err(RecvTimeoutError::Timeout) => Err(ServerError::Failed(format!("{method} got no answer in time"))),
            Err(RecvTimeoutError::Disconnected) => Err(ServerError::Failed("the language server exited".to_owned())),
        })
    }

    fn notify(&self, method: &str, params: Value) {
        self.send(method, params, false);
    }

    fn notices(&self, wait: Duration) -> Vec<(String, Value)> {
        let (kept, arrived) = &*self.notices;
        let Ok(mut q) = kept.lock() else {
            return Vec::new();
        };
        if q.is_empty() && !wait.is_zero() {
            match arrived.wait_timeout(q, wait) {
                Ok((guard, _)) => q = guard,
                Err(_) => return Vec::new(),
            }
        }
        q.drain(..).collect()
    }

    fn listen(&self, listener: Listener) {
        if let Ok(mut l) = self.listeners.lock() {
            l.push(listener);
        }
    }
}

/// The [`LanguageClients`] port over [`Connection`]: what the type service hands its languages' code.
#[derive(Clone, Copy)]
pub struct Clients<'a>(pub ClientWorld<'a>);

impl LanguageClients for Clients<'_> {
    fn start(&self, launch: &ServerLaunch, wire: Box<dyn Wire>) -> Result<Box<dyn LanguageConnection>, ServerError> {
        Ok(Box::new(Connection::start(launch, wire, self.0)?))
    }
}
