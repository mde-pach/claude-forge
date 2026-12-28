//! The service's socket: each connection served on a thread of its own, where `ping`, `register` and `unregister`
//! are answered at once and the rest is handed to the host; a `relay` request makes the connection an LSP client's,
//! whose messages the host relays to its server's instance (06.133).

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;

use super::relay::Out;
use crate::child::Framing;
use crate::rpc::read_frame;
use crate::server::Fingerprint;
use crate::types::config::TypesConfig;
use crate::types::{Addressed, Failure, Request, Response, Status};

/// What the connections hand the host.
pub(super) enum HostJob {
    /// A request for a unit (`None`: the root), its answer's channel, and whether its asker stopped waiting (06.162).
    Ask(Option<String>, Request, Sender<Response>, Arc<AtomicBool>),
    /// An LSP client asks to be relayed to the server of a language, which runs with this configuration (06.133).
    RelayOpen(u64, String, Box<TypesConfig>, Out, Sender<Response>),
    /// One of its messages.
    Relay(u64, serde_json::Value),
    /// It left.
    RelayGone(u64),
    /// A session registered that was not.
    Session(String),
    /// The last session left.
    LastSessionLeft,
}

/// What an instance says of its server (06.118).
#[derive(Debug, Default)]
pub(super) struct View {
    /// Its server running: name and version.
    pub(super) server: Option<String>,
    /// Why its server failed or gave up.
    pub(super) failed: Option<String>,
    /// Whether its project loads.
    pub(super) loading: bool,
    /// What its supervision said.
    pub(super) notes: Vec<forge_core::output::Note>,
}

/// An instance's state, as the connections read it.
#[derive(Debug, Default)]
pub(super) struct InstanceState {
    /// Its server's tool.
    pub(super) tool: String,
    /// The folder its server opens, repository-relative.
    pub(super) folder: String,
    /// What it says of its server.
    pub(super) view: Mutex<View>,
    /// Files whose code questions it answered (06.162).
    pub(super) answered: AtomicU64,
}

/// A unit as the host prepared it: its fingerprint and its instances.
#[derive(Debug, Default, Clone)]
pub(super) struct UnitView {
    pub(super) fingerprint: Fingerprint,
    pub(super) instances: Vec<Arc<InstanceState>>,
}

/// What the connections share with the host.
pub(super) struct Shared {
    pub(super) pid: u32,
    pub(super) root: PathBuf,
    /// The service's own fingerprint (06.121).
    pub(super) fingerprint: Fingerprint,
    /// The units prepared.
    pub(super) units: Mutex<BTreeMap<String, UnitView>>,
    /// Every running instance.
    pub(super) instances: Mutex<Vec<Arc<InstanceState>>>,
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

    /// The status of `unit`'s servers; for no unit, the service's own with all its servers.
    pub(super) fn status(&self, unit: Option<&str>) -> Option<Status> {
        let (fingerprint, instances, all) = match unit {
            None => (self.fingerprint.clone(), self.instances.lock().ok()?.clone(), true),
            Some(u) => {
                let view = self.units.lock().ok()?.get(u).cloned().unwrap_or_default();
                (view.fingerprint, view.instances, false)
            }
        };
        let mut s = Status {
            pid: self.pid,
            root: self.root.clone(),
            unit: unit.unwrap_or_default().to_owned(),
            fingerprint,
            servers: BTreeMap::new(),
            failed: BTreeMap::new(),
            loading: Vec::new(),
            sessions: self.sessions.lock().map(|s| s.len()).unwrap_or(0),
            answered: 0,
            notes: Vec::new(),
        };
        for instance in &instances {
            // the service's own status names each instance by its tool and, beside the root's, its folder
            let name = match all && !instance.folder.is_empty() {
                true => format!("{} ({})", instance.tool, instance.folder),
                false => instance.tool.clone(),
            };
            s.answered += instance.answered.load(Ordering::SeqCst);
            let Ok(view) = instance.view.lock() else { continue };
            s.servers.extend(view.server.iter().map(|v| (name.clone(), v.clone())));
            s.failed.extend(view.failed.iter().map(|v| (name.clone(), v.clone())));
            s.loading.extend(view.loading.then_some(name));
            view.notes.iter().for_each(|n| forge_core::output::record(&mut s.notes, n.clone()));
        }
        Some(s)
    }
}

/// Serves each connection on a thread of its own, until the service stops.
pub(super) fn accept(listener: &UnixListener, shared: &Arc<Shared>, jobs: &Sender<HostJob>) {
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
fn serve(conn: UnixStream, shared: &Shared, jobs: &Sender<HostJob>) {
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
                answer(None, Request::Unregister { session }, shared, jobs, None);
            }
            return;
        }
        if line.trim().is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<Addressed>(&line) {
            Ok(Addressed { request: Request::Relay { language, config }, .. }) => {
                return relay(reader, out, (language, config), shared, jobs);
            }
            Ok(Addressed { unit, request }) => {
                if let Request::Register { session, held: true } = &request {
                    held = Some(session.clone());
                }
                answer(unit, request, shared, jobs, Some(&out))
            }
            Err(e) => Response::failed(Failure::Unreadable, format!("unreadable request: {e}")),
        };
        if Framing::Line.write(&mut out, &json!(response).to_string()).is_err() {
            return;
        }
    }
}

/// An LSP client relayed to its language's server (06.133): once the service takes it, its messages go to the
/// service until it closes.
fn relay(
    mut reader: BufReader<UnixStream>,
    out: UnixStream,
    (language, config): (String, Box<TypesConfig>),
    shared: &Shared,
    jobs: &Sender<HostJob>,
) {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let client = NEXT.fetch_add(1, Ordering::SeqCst) + 1;
    let out = Arc::new(Mutex::new(out));
    let (tx, rx) = mpsc::channel();
    if jobs.send(HostJob::RelayOpen(client, language, config, out.clone(), tx)).is_err() {
        return;
    }
    let Ok(response) = rx.recv() else {
        return;
    };
    let taken = response.error.is_none();
    let written = out.lock().is_ok_and(|mut o| Framing::Line.write(&mut *o, &json!(response).to_string()).is_ok());
    if !taken || !written {
        let _ = jobs.send(HostJob::RelayGone(client));
        return;
    }
    while let Ok(Some(msg)) = read_frame(&mut reader) {
        shared.touch();
        if jobs.send(HostJob::Relay(client, msg)).is_err() {
            return;
        }
    }
    let _ = jobs.send(HostJob::RelayGone(client));
}

/// Whether the client of `conn` closed it: its asker stopped waiting.
fn closed(conn: &UnixStream) -> bool {
    use rustix::net::{RecvFlags, recv};
    let flags = RecvFlags::PEEK | RecvFlags::DONTWAIT;
    matches!(recv(conn, &mut [0u8; 1], flags), Ok((0, _)))
}

/// The answer of a service that is stopping.
fn stopped() -> Response {
    Response { stopping: true, ..Response::failed(Failure::Stopping, "the type service is stopping") }
}

/// Answers on the connection's thread what needs no server; hands the rest to the service, telling it when the
/// asker on `conn` stops waiting (06.162).
fn answer(
    unit: Option<String>,
    req: Request,
    shared: &Shared,
    jobs: &Sender<HostJob>,
    conn: Option<&UnixStream>,
) -> Response {
    shared.touch();
    let stopping = shared.stopping.load(Ordering::SeqCst);
    match req {
        Request::Ping => Response { status: shared.status(unit.as_deref()), stopping, ..Response::default() },
        Request::Register { session, .. } => {
            // the service ends holding the sessions, none left: registered, it stays, or says it stops
            let new = match shared.sessions.lock() {
                Ok(_) if shared.stopping.load(Ordering::SeqCst) => return stopped(),
                Ok(mut sessions) => sessions.insert(session.clone()),
                Err(_) => false,
            };
            if new {
                let _ = jobs.send(HostJob::Session(session));
            }
            Response { status: shared.status(None), stopping, ..Response::default() }
        }
        Request::Unregister { session } => {
            let last = shared.sessions.lock().is_ok_and(|mut s| s.remove(&session) && s.is_empty());
            if last {
                let _ = jobs.send(HostJob::LastSessionLeft);
            }
            Response { status: shared.status(None), stopping: last || stopping, ..Response::default() }
        }
        req => {
            let (tx, rx) = mpsc::channel();
            let gone = Arc::new(AtomicBool::new(false));
            if jobs.send(HostJob::Ask(unit, req, tx, gone.clone())).is_err() {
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
