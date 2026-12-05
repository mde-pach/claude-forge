//! `forge serve types`: the unit's type service (06.124–06.132).
//!
//! The socket is accepted on one thread and each connection served on its own; `ping`, `register` and
//! `unregister` are answered there at once. Questions go to this thread, which owns the language servers (one
//! slot per language, each under its own [`Supervisor`]) and answers them in order; with nothing to do it loads
//! the projects of the languages that preload, and checks that it is not idle or orphaned.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use forge_core::world::clock::Clock;
use forge_sdk::Ports;
use forge_sdk::types::{ServerError, ServerLaunch, TypeServer, verdicts};

use crate::client::{ClientWorld, Clients};

use super::config::{Preload, TypesConfig};
use super::{Failure, Request, Response, Status, Weigh, added};
use crate::error::ServiceError;
use crate::lifecycle::{Effect, Event, Refusal, State, Supervisor};
use crate::policy::{Supervision, Waits};
use crate::server::Place;
use crate::socket::{self, Bound};
use crate::start::save_record;

/// What the service needs from the World.
#[derive(Debug, Clone, Copy)]
pub struct ServiceWorld<'a> {
    /// The ports the languages' code may use.
    pub ports: Ports<'a>,
    /// The clock.
    pub clock: &'a Clock,
    /// The supervision table.
    pub supervision: &'a Supervision,
    /// The waits (a language server's requests).
    pub waits: &'a Waits,
}

struct Shared {
    status: Mutex<Status>,
    sessions: Mutex<BTreeSet<String>>,
    last: Mutex<Instant>,
    clients: AtomicUsize,
    stopping: AtomicBool,
}

impl Shared {
    fn touch(&self) {
        if let Ok(mut l) = self.last.lock() {
            *l = Instant::now();
        }
    }

    fn status(&self) -> Option<Status> {
        let mut s = self.status.lock().ok()?.clone();
        s.sessions = self.sessions.lock().map(|s| s.len()).unwrap_or(0);
        Some(s)
    }
}

enum Job {
    Ask(Request, Sender<Response>),
    /// The last session left.
    LastSessionLeft,
}

struct Log(Option<std::fs::File>, Instant);

impl Log {
    fn open(path: &Path) -> Log {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        Log(std::fs::OpenOptions::new().create(true).append(true).open(path).ok(), Instant::now())
    }

    fn line(&mut self, msg: &str) {
        let t = self.1.elapsed().as_secs_f64();
        if let Some(f) = self.0.as_mut() {
            let _ = writeln!(f, "{t:>9.3} {msg}");
        }
    }
}

/// Serves `config` on its socket until it is stopped, the last session leaves, it is idle, or its repository or
/// socket is gone. Fails when another service answers on the socket (06.116).
pub fn serve(config: TypesConfig, place: &Place, world: ServiceWorld<'_>) -> Result<(), ServiceError> {
    let addr = place.socket.clone().ok_or_else(|| ServiceError::Unknown("the type service's socket".to_owned()))?;
    let (listener, bound) = Bound::bind(&addr)?;
    let mut log = Log::open(&place.log);
    log.line(&format!("serving {} ({}) on {}", config.root.display(), config.unit, addr.display()));
    let shared = Arc::new(Shared {
        status: Mutex::new(Status {
            pid: std::process::id(),
            root: config.root.clone(),
            unit: config.unit.clone(),
            fingerprint: config.fingerprint.clone(),
            servers: BTreeMap::new(),
            failed: BTreeMap::new(),
            loading: Vec::new(),
            sessions: 0,
            notes: Vec::new(),
        }),
        sessions: Mutex::default(),
        last: Mutex::new(Instant::now()),
        clients: AtomicUsize::new(0),
        stopping: AtomicBool::new(false),
    });
    let (jobs, rx) = mpsc::channel::<Job>();
    {
        let shared = shared.clone();
        std::thread::spawn(move || {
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
        });
    }
    let mut service = Service {
        config,
        shared: shared.clone(),
        world,
        slots: BTreeMap::new(),
        preload: VecDeque::new(),
        log,
        log_path: place.log.clone(),
    };
    let end = service.run(&rx, &bound);
    shared.stopping.store(true, Ordering::SeqCst);
    service.stop_all();
    bound.release();
    let mut sup = Supervisor::new(super::client::label(&service.config.unit));
    sup.state = State::Ready { fingerprint: service.config.fingerprint.clone() };
    sup.step(end, world.clock.since_epoch(), world.supervision);
    let _ = save_record(place, &sup);
    service.log.line("stopped");
    Ok(())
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

/// One language's server and its lifecycle.
struct Slot {
    supervisor: Supervisor,
    server: Option<Box<dyn TypeServer>>,
}

struct Service<'w> {
    config: TypesConfig,
    shared: Arc<Shared>,
    world: ServiceWorld<'w>,
    slots: BTreeMap<String, Slot>,
    preload: VecDeque<(String, PathBuf)>,
    log: Log,
    log_path: PathBuf,
}

impl Service<'_> {
    fn now(&self) -> Duration {
        self.world.clock.since_epoch()
    }

    /// Runs until the service ends; returns the lifecycle event that ended it.
    fn run(&mut self, rx: &Receiver<Job>, bound: &Bound) -> Event {
        // The configured languages start at once, so the first question finds them ready (06.125).
        let langs: Vec<String> = self.config.languages.keys().cloned().collect();
        for lang in &langs {
            let _ = self.server(lang);
        }
        let mut checked = Instant::now();
        loop {
            let wait = if self.preload.is_empty() { self.world.supervision.orphan_check } else { Duration::ZERO };
            match rx.recv_timeout(wait) {
                Ok(Job::Ask(Request::Stop, tx)) => {
                    self.log.line("asked to stop");
                    self.shared.stopping.store(true, Ordering::SeqCst);
                    self.stop_all();
                    let _ = tx.send(Response { stopping: true, ..Response::default() });
                    return Event::Stopped;
                }
                Ok(Job::LastSessionLeft) => {
                    self.log.line("the last session left");
                    return Event::Stopped;
                }
                Ok(Job::Ask(req, tx)) => {
                    let r = self.handle(req);
                    let _ = tx.send(r);
                }
                Err(RecvTimeoutError::Timeout) => self.preload_one(),
                Err(RecvTimeoutError::Disconnected) => return Event::Stopped,
            }
            let idle = self.shared.clients.load(Ordering::SeqCst) == 0
                && self.shared.last.lock().is_ok_and(|l| l.elapsed() >= self.world.supervision.idle_stop);
            if idle {
                self.log.line("idle: stopping");
                return Event::Idle;
            }
            if checked.elapsed() >= self.world.supervision.orphan_check {
                checked = Instant::now();
                if !self.config.root.is_dir() || !bound.still_ours() {
                    self.log.line("the repository or the socket is gone: stopping");
                    return Event::Idle;
                }
            }
        }
    }

    fn publish(&self) {
        let Ok(mut s) = self.shared.status.lock() else {
            return;
        };
        s.servers.clear();
        s.failed.clear();
        for (lang, slot) in &self.slots {
            match (&slot.server, &slot.supervisor.state) {
                (Some(server), _) => {
                    s.servers.insert(lang.clone(), server.describe());
                }
                (None, State::Failed { why, .. } | State::GaveUp { why }) => {
                    s.failed.insert(lang.clone(), why.clone());
                }
                (None, _) => {}
            }
        }
        let mut loading: Vec<String> = self.preload.iter().map(|p| p.0.clone()).collect();
        loading.dedup();
        s.loading = loading;
    }

    fn note(&mut self, text: String) {
        self.log.line(&text);
        if let Ok(mut s) = self.shared.status.lock() {
            s.notes.push(text);
        }
    }

    /// The running server of `lang`, started (again) when it is not, as its supervisor decides.
    fn server(&mut self, lang: &str) -> Result<&mut Box<dyn TypeServer>, String> {
        let Some(language) = self.config.languages.get(lang) else {
            return Err(format!("the type service has no {lang} language"));
        };
        let label = language.label.clone();
        let now = self.now();
        let policy = *self.world.supervision;
        let slot = self
            .slots
            .entry(lang.to_owned())
            .or_insert_with(|| Slot { supervisor: Supervisor::new(label.clone()), server: None });
        let mut effects = match &slot.server {
            Some(s) if s.alive() => Vec::new(),
            Some(_) => {
                slot.server = None;
                slot.supervisor.step(Event::Exited("its server exited".to_owned()), now, &policy)
            }
            None => slot.supervisor.step(Event::StartRequested, now, &policy),
        };
        let mut refused = None;
        while !effects.is_empty() {
            let mut next = Vec::new();
            for e in effects {
                match e {
                    Effect::Note(n) => self.note(n.text),
                    Effect::Refuse(Refusal::Disabled) => refused = Some("servers are switched off".to_owned()),
                    Effect::Refuse(Refusal::GaveUp(why) | Refusal::Failed(why)) => refused = Some(why),
                    Effect::Stop => self.stop(lang),
                    Effect::Spawn => {
                        let event = self.start(lang);
                        let now = self.now();
                        if let Some(slot) = self.slots.get_mut(lang) {
                            next.extend(slot.supervisor.step(event, now, &policy));
                        }
                    }
                }
            }
            effects = next;
        }
        self.publish();
        if let Some(why) = refused {
            return Err(format!("{label} did not start: {why}"));
        }
        match self.slots.get_mut(lang) {
            Some(Slot { server: Some(s), .. }) => Ok(s),
            Some(Slot { supervisor, .. }) => Err(match &supervisor.state {
                State::Failed { why, .. } | State::GaveUp { why } => {
                    format!("{label} did not start: {why}")
                }
                other => format!("{label} is {}", other.name()),
            }),
            None => Err(format!("{label} has no slot")),
        }
    }

    /// Starts `lang`'s server through its code: the event that ends `starting`.
    fn start(&mut self, lang: &str) -> Event {
        let Some(language) = self.config.languages.get(lang) else {
            return Event::StartFailed("no such language".to_owned());
        };
        let launched = match &language.launch {
            Ok(l) => l.clone(),
            Err(why) => return Event::StartFailed(why.clone()),
        };
        let launch = ServerLaunch {
            root: self.config.root.clone(),
            unit: self.config.unit.clone(),
            command: launched.command,
            section: launched.section,
            settings: launched.settings,
            log: self.log_path.clone(),
        };
        let (code, preload) = (language.code, language.preload);
        let t = Instant::now();
        let clients = Clients(ClientWorld {
            proc: self.world.ports.proc,
            supervision: self.world.supervision,
            waits: self.world.waits,
        });
        match (code.start)(&launch, &clients, &self.world.ports) {
            Ok(server) => {
                self.log.line(&format!("started {} in {} ms", server.describe(), t.elapsed().as_millis()));
                if preload == Preload::Yes {
                    self.preload.retain(|p| p.0 != lang);
                    for f in server.preload() {
                        self.preload.push_back((lang.to_owned(), f));
                    }
                }
                if let Some(slot) = self.slots.get_mut(lang) {
                    slot.server = Some(server);
                }
                for failure in launched.failures {
                    self.note(failure);
                }
                Event::ReadyCheckPassed(self.config.fingerprint.clone())
            }
            Err(e) => {
                self.log.line(&format!("{lang} did not start: {e}"));
                Event::StartFailed(e.to_string())
            }
        }
    }

    fn stop(&mut self, lang: &str) {
        if let Some(slot) = self.slots.get_mut(lang)
            && let Some(mut s) = slot.server.take()
        {
            s.stop();
        }
        self.preload.retain(|p| p.0 != lang);
    }

    fn stop_all(&mut self) {
        let langs: Vec<String> = self.slots.keys().cloned().collect();
        let now = self.now();
        for lang in langs {
            self.stop(&lang);
            if let Some(slot) = self.slots.get_mut(&lang) {
                slot.supervisor.step(Event::Stopped, now, self.world.supervision);
            }
        }
        self.publish();
    }

    fn preload_one(&mut self) {
        let Some((lang, file)) = self.preload.pop_front() else {
            return;
        };
        let t = Instant::now();
        if let Some(Slot { server: Some(s), .. }) = self.slots.get_mut(&lang) {
            s.warm(&file);
        }
        self.log.line(&format!("loaded the project of {} in {} ms", file.display(), t.elapsed().as_millis()));
        if self.preload.is_empty() {
            self.publish();
        }
    }

    fn handle(&mut self, req: Request) -> Response {
        let t = Instant::now();
        let r = match req {
            Request::Changed { paths } => {
                self.changed(&paths);
                Response::default()
            }
            Request::Restart => {
                self.stop_all();
                Response::default()
            }
            Request::Types { lang, matches } => match self.server(&lang) {
                Err(e) => self.unavailable(&lang, e),
                Ok(s) => {
                    let sep = s.module_separator();
                    match s.find(&matches) {
                        Ok(found) => {
                            Response { verdicts: Some(verdicts(&matches, &found, sep)), ..Response::default() }
                        }
                        Err(e) => server_failure(e),
                    }
                }
            },
            Request::Diagnostics { lang, files, warnings } => match self.server(&lang) {
                Err(e) => self.unavailable(&lang, e),
                Ok(s) => match s.diagnose(&files) {
                    Ok(per_file) => {
                        let weigh = Weigh::of_request(warnings);
                        let d = per_file.iter().flat_map(|f| added(f, weigh)).collect();
                        Response { diagnostics: Some(d), ..Response::default() }
                    }
                    Err(e) => server_failure(e),
                },
            },
            Request::Check { lang, files } => match self.server(&lang) {
                Err(e) => self.unavailable(&lang, e),
                Ok(s) => match s.check(&files) {
                    Ok(d) => Response { diagnostics: Some(d), ..Response::default() },
                    Err(ServerError::Declined(why)) => Response { declined: Some(why), ..Response::default() },
                    Err(e) => server_failure(e),
                },
            },
            Request::Ping | Request::Register { .. } | Request::Unregister { .. } | Request::Stop => {
                Response::default()
            }
        };
        self.log.line(&format!("answered in {:.1} ms", t.elapsed().as_secs_f64() * 1000.0));
        self.shared.touch();
        r
    }

    fn unavailable(&self, lang: &str, why: String) -> Response {
        if self.config.languages.contains_key(lang) {
            Response::failed(Failure::Failed, why)
        } else {
            Response::failed(Failure::UnknownLanguage, why)
        }
    }

    /// Files changed (06.128): one of the `type_environment` roles restarts the servers; a source file is re-sent
    /// to the servers whose `watch` takes its extension.
    fn changed(&mut self, paths: &[String]) {
        if paths.iter().any(|p| self.config.environment.is_match(p)) {
            self.log.line("the type environment changed: restarting the servers");
            self.stop_all();
            let langs: Vec<String> = self.config.languages.keys().cloned().collect();
            for lang in &langs {
                let _ = self.server(lang);
            }
            return;
        }
        let root = self.config.root.clone();
        for (lang, slot) in &mut self.slots {
            let Some(server) = slot.server.as_mut() else {
                continue;
            };
            let watch = self.config.languages.get(lang).map_or(&[][..], |l| l.watch.as_slice());
            for p in paths {
                let ext = Path::new(p).extension().and_then(|e| e.to_str());
                if watch.is_empty() || ext.is_some_and(|e| watch.iter().any(|w| w == e)) {
                    server.changed(&root.join(p));
                }
            }
        }
    }
}

fn server_failure(e: ServerError) -> Response {
    match e {
        ServerError::Loading => Response::failed(Failure::Loading, e.to_string()),
        ServerError::Declined(_) | ServerError::Failed(_) => Response::failed(Failure::Failed, e.to_string()),
    }
}
