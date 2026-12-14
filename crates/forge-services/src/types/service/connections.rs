//! The service's socket: each connection served on a thread of its own, where `ping`, `register` and `unregister`
//! are answered at once and the rest is handed to the service; a `relay` request makes the connection an LSP
//! client's, whose messages the service relays (06.133).

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;

use super::Job;
use crate::rpc::{read_frame, write_line};
use crate::types::{Failure, Request, Response, Status};

/// What the connections share with the service.
pub(super) struct Shared {
    pub(super) status: Mutex<Status>,
    pub(super) sessions: Mutex<BTreeSet<String>>,
    pub(super) last: Mutex<Instant>,
    pub(super) clients: AtomicUsize,
    pub(super) stopping: AtomicBool,
    /// Files whose code questions were answered (06.162).
    pub(super) answered: AtomicU64,
}

impl Shared {
    pub(super) fn touch(&self) {
        if let Ok(mut l) = self.last.lock() {
            *l = Instant::now();
        }
    }

    pub(super) fn status(&self) -> Option<Status> {
        let mut s = self.status.lock().ok()?.clone();
        s.sessions = self.sessions.lock().map(|s| s.len()).unwrap_or(0);
        s.answered = self.answered.load(Ordering::SeqCst);
        Some(s)
    }
}

/// Serves each connection on a thread of its own, until the service stops.
pub(super) fn accept(listener: &UnixListener, shared: &Arc<Shared>, jobs: &Sender<Job>) {
    for conn in listener.incoming() {
        if shared.stopping.load(Ordering::SeqCst) {
            return;
        }
        let Ok(conn) = conn else { continue };
        let (shared, jobs) = (shared.clone(), jobs.clone());
        std::thread::spawn(move || {
            shared.clients.fetch_add(1, Ordering::SeqCst);
            serve(conn, &shared, &jobs);
            shared.clients.fetch_sub(1, Ordering::SeqCst);
            shared.touch();
        });
    }
}

/// Answers one JSON request per line, until the connection closes or a `relay` request makes it an LSP client's.
fn serve(conn: UnixStream, shared: &Shared, jobs: &Sender<Job>) {
    let Ok(mut out) = conn.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(conn);
    let mut line = String::new();
    // the session this connection holds (06.126): it leaves when the connection closes
    let mut held: Option<String> = None;
    loop {
        line.clear();
        if reader.read_line(&mut line).map_or(true, |n| n == 0) {
            if let Some(session) = held {
                answer(Request::Unregister { session }, shared, jobs, None);
            }
            return;
        }
        if line.trim().is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<Request>(&line) {
            Ok(Request::Relay { language }) => return relay(reader, out, language, shared, jobs),
            Ok(q) => {
                if let Request::Register { session, held: true } = &q {
                    held = Some(session.clone());
                }
                answer(q, shared, jobs, Some(&out))
            }
            Err(e) => Response::failed(Failure::Unreadable, format!("unreadable request: {e}")),
        };
        if write_line(&mut out, &json!(response)).is_err() {
            return;
        }
    }
}

/// An LSP client relayed to its language's server (06.133): once the service takes it, its messages go to the
/// service until it closes.
fn relay(mut reader: BufReader<UnixStream>, out: UnixStream, language: String, shared: &Shared, jobs: &Sender<Job>) {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let client = NEXT.fetch_add(1, Ordering::SeqCst) + 1;
    let out = Arc::new(Mutex::new(out));
    let (tx, rx) = mpsc::channel();
    if jobs.send(Job::RelayOpen(client, language, out.clone(), tx)).is_err() {
        return;
    }
    let Ok(response) = rx.recv() else {
        return;
    };
    let taken = response.error.is_none();
    let written = out.lock().is_ok_and(|mut o| write_line(&mut *o, &json!(response)).is_ok());
    if !taken || !written {
        let _ = jobs.send(Job::RelayGone(client));
        return;
    }
    while let Ok(Some(msg)) = read_frame(&mut reader) {
        shared.touch();
        if jobs.send(Job::Relay(client, msg)).is_err() {
            return;
        }
    }
    let _ = jobs.send(Job::RelayGone(client));
}

/// Whether the client of `conn` closed it: its asker stopped waiting.
fn closed(conn: &UnixStream) -> bool {
    use rustix::net::{RecvFlags, recv};
    let flags = RecvFlags::PEEK | RecvFlags::DONTWAIT;
    matches!(recv(conn, &mut [0u8; 1], flags), Ok((0, _)))
}

/// Answers on the connection's thread what needs no server; hands the rest to the service, telling it when the
/// asker on `conn` stops waiting (06.162).
fn answer(req: Request, shared: &Shared, jobs: &Sender<Job>, conn: Option<&UnixStream>) -> Response {
    shared.touch();
    let stopping = shared.stopping.load(Ordering::SeqCst);
    match req {
        Request::Ping => Response { status: shared.status(), stopping, ..Response::default() },
        Request::Register { session, .. } => {
            if let Ok(mut s) = shared.sessions.lock() {
                s.insert(session);
            }
            Response { status: shared.status(), stopping, ..Response::default() }
        }
        Request::Unregister { session } => {
            let last = shared.sessions.lock().is_ok_and(|mut s| s.remove(&session) && s.is_empty());
            if last {
                shared.stopping.store(true, Ordering::SeqCst);
                let _ = jobs.send(Job::LastSessionLeft);
            }
            Response { status: shared.status(), stopping: last || stopping, ..Response::default() }
        }
        req => {
            let stopped =
                || Response { stopping: true, ..Response::failed(Failure::Stopping, "the type service is stopping") };
            let (tx, rx) = mpsc::channel();
            let gone = Arc::new(AtomicBool::new(false));
            if jobs.send(Job::Ask(req, tx, gone.clone())).is_err() {
                return stopped();
            }
            loop {
                match rx.recv_timeout(Duration::from_millis(200)) {
                    Ok(r) => return r,
                    Err(RecvTimeoutError::Disconnected) => return stopped(),
                    Err(RecvTimeoutError::Timeout) if conn.is_some_and(closed) => {
                        gone.store(true, Ordering::SeqCst);
                        return Response::failed(Failure::Failed, "its asker stopped waiting");
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                }
            }
        }
    }
}
