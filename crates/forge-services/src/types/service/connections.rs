//! The service's socket: each connection served on a thread of its own, where `ping`, `register` and `unregister`
//! are answered at once and the rest is handed to the service.

use std::collections::BTreeSet;
use std::os::unix::net::UnixListener;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use super::Job;
use crate::socket;
use crate::types::{Failure, Request, Response, Status};

/// What the connections share with the service.
pub(super) struct Shared {
    pub(super) status: Mutex<Status>,
    pub(super) sessions: Mutex<BTreeSet<String>>,
    pub(super) last: Mutex<Instant>,
    pub(super) clients: AtomicUsize,
    pub(super) stopping: AtomicBool,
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
            socket::serve_lines(
                conn,
                |q: Request| answer(q, &shared, &jobs),
                |why| Response::failed(Failure::Unreadable, format!("unreadable request: {why}")),
            );
            shared.clients.fetch_sub(1, Ordering::SeqCst);
            shared.touch();
        });
    }
}

/// Answers on the connection's thread what needs no server; hands the rest to the service.
fn answer(req: Request, shared: &Shared, jobs: &Sender<Job>) -> Response {
    shared.touch();
    let stopping = shared.stopping.load(Ordering::SeqCst);
    match req {
        Request::Ping => Response { status: shared.status(), stopping, ..Response::default() },
        Request::Register { session } => {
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
            if jobs.send(Job::Ask(req, tx)).is_err() {
                return stopped();
            }
            rx.recv().unwrap_or_else(|_| stopped())
        }
    }
}
