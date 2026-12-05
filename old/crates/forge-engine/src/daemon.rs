//! The daemon: the socket, the sessions, and one worker thread that owns the servers (one slot
//! per engine, by name) and answers questions in order (and loads the projects of the servers
//! whose section says `preload` when it has nothing else to do).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::types::{Code, TypesServer};
use crate::{Client, EngineConfig, Lang, Request, Response, Status, added, socket_addr};

struct Shared {
    status: Mutex<Status>,
    sessions: Mutex<BTreeSet<String>>,
    last: Mutex<Instant>,
    stopping: AtomicBool,
    log: Mutex<Option<std::fs::File>>,
    started: Instant,
}

impl Shared {
    fn log(&self, msg: &str) {
        if let Some(f) = self.log.lock().expect("log").as_mut() {
            let _ = writeln!(f, "{:>9.3} {msg}", self.started.elapsed().as_secs_f64());
        }
    }

    fn touch(&self) {
        *self.last.lock().expect("last") = Instant::now();
    }
}

enum Job {
    Request(Request, Sender<Response>),
    /// The last session left.
    Stop,
}

/// Runs the daemon of `config` until it is stopped, the last session leaves, it is idle for
/// `config.idle_secs`, or its socket or repository disappears (checked every 10 seconds).
/// `code` gives the packs' code by the name a section's `code` says. Fails when another daemon
/// answers on the socket or the socket cannot be bound.
pub fn serve(config: EngineConfig, code: fn(&str) -> Option<Code>) -> Result<(), String> {
    let addr = socket_addr(&config.socket);
    if Client::new(&config.socket)
        .with_timeout(Duration::from_secs(2))
        .ping()
        .is_ok()
    {
        return Err(format!(
            "a types engine already answers on {}",
            addr.display()
        ));
    }
    if let Some(dir) = addr.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::remove_file(&addr);
    let listener =
        UnixListener::bind(&addr).map_err(|e| format!("cannot bind {}: {e}", addr.display()))?;
    let inode = std::fs::metadata(&addr).map(|m| m.ino()).unwrap_or(0);
    let log = config.log.as_ref().and_then(|p| {
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(p)
            .ok()
    });
    let shared = Arc::new(Shared {
        status: Mutex::new(Status {
            pid: std::process::id(),
            root: config.root.clone(),
            want: config.want.clone(),
            ..Status::default()
        }),
        sessions: Mutex::default(),
        last: Mutex::new(Instant::now()),
        stopping: AtomicBool::new(false),
        log: Mutex::new(log),
        started: Instant::now(),
    });
    shared.log(&format!(
        "serving {} on {}",
        config.root.display(),
        addr.display()
    ));
    let (jobs, rx) = mpsc::channel::<Job>();
    let (done_tx, done) = mpsc::channel::<()>();
    let worker = {
        let shared = shared.clone();
        let config = config.clone();
        std::thread::spawn(move || {
            Worker::new(config, shared, code).run(rx);
            let _ = done_tx.send(());
        })
    };
    {
        let shared = shared.clone();
        let jobs = jobs.clone();
        std::thread::spawn(move || {
            for conn in listener.incoming() {
                if shared.stopping.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(conn) = conn else { continue };
                let shared = shared.clone();
                let jobs = jobs.clone();
                std::thread::spawn(move || connection(conn, &shared, &jobs));
            }
        });
    }
    let idle = Duration::from_secs(config.idle_secs);
    let mut checked = Instant::now();
    loop {
        match done.recv_timeout(Duration::from_millis(500)) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
        let last = *shared.last.lock().expect("last");
        if last.elapsed() >= idle {
            shared.log("idle, exiting");
            let _ = jobs.send(Job::Stop);
            continue;
        }
        if checked.elapsed() >= Duration::from_secs(10) {
            checked = Instant::now();
            let ours = std::fs::metadata(&addr).is_ok_and(|m| m.ino() == inode);
            if !ours || !config.root.is_dir() {
                shared.log("orphaned, exiting");
                let _ = jobs.send(Job::Stop);
            }
        }
    }
    let _ = worker.join();
    shared.stopping.store(true, Ordering::SeqCst);
    if std::fs::metadata(&addr).is_ok_and(|m| m.ino() == inode) {
        // wakes the accept loop so it sees the stop
        let _ = UnixStream::connect(&addr);
        let _ = std::fs::remove_file(&addr);
    }
    shared.log("stopped");
    Ok(())
}

fn connection(conn: UnixStream, shared: &Shared, jobs: &Sender<Job>) {
    let Ok(w) = conn.try_clone() else { return };
    let mut w = w;
    let mut r = BufReader::new(conn);
    let mut line = String::new();
    loop {
        line.clear();
        match r.read_line(&mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        if line.trim().is_empty() {
            continue;
        }
        shared.touch();
        let resp = match serde_json::from_str::<Request>(&line) {
            Err(e) => Response {
                error: Some(format!("unreadable request: {e}")),
                ..Response::default()
            },
            Ok(req) => answer(req, shared, jobs),
        };
        let mut out = serde_json::to_vec(&resp).expect("response serializes");
        out.push(b'\n');
        if w.write_all(&out).is_err() {
            return;
        }
    }
}

fn status(shared: &Shared) -> Status {
    let mut s = shared.status.lock().expect("status").clone();
    s.sessions = shared.sessions.lock().expect("sessions").len();
    s
}

fn answer(req: Request, shared: &Shared, jobs: &Sender<Job>) -> Response {
    let stopping = shared.stopping.load(Ordering::SeqCst);
    match req {
        Request::Ping => Response {
            status: Some(status(shared)),
            stopping,
            ..Response::default()
        },
        Request::Register { session } => {
            shared.sessions.lock().expect("sessions").insert(session);
            Response {
                status: Some(status(shared)),
                stopping,
                ..Response::default()
            }
        }
        Request::Unregister { session } => {
            let last = {
                let mut s = shared.sessions.lock().expect("sessions");
                s.remove(&session) && s.is_empty()
            };
            if last {
                shared.log("the last session ended");
                shared.stopping.store(true, Ordering::SeqCst);
                let _ = jobs.send(Job::Stop);
            }
            Response {
                stopping: last || stopping,
                ..Response::default()
            }
        }
        req => {
            let (tx, rx) = mpsc::channel();
            if jobs.send(Job::Request(req, tx)).is_err() {
                return Response {
                    error: Some("the types engine is stopping".into()),
                    stopping: true,
                    ..Response::default()
                };
            }
            rx.recv().unwrap_or_else(|_| Response {
                error: Some("the types engine is stopping".into()),
                stopping: true,
                ..Response::default()
            })
        }
    }
}

/// An engine, or why it could not start (and when: it is tried again after a while).
enum Slot {
    Up(Box<dyn TypesServer>),
    Failed(String, Instant),
}

struct Worker {
    config: EngineConfig,
    /// The files whose change means the servers must start again on the new environment.
    restart: forge_packs::glob::Globs,
    shared: Arc<Shared>,
    code: fn(&str) -> Option<Code>,
    slots: BTreeMap<Lang, Slot>,
    preload: VecDeque<(Lang, PathBuf)>,
}

const RETRY: Duration = Duration::from_secs(30);

/// How an engine is named to the person ("the Python types engine"), and its server's name
/// until it answers: its section's, else the built-in one's.
fn names(config: &EngineConfig, lang: &Lang) -> (String, String) {
    let section = config
        .servers
        .get(lang)
        .map(|s| s.section.clone())
        .or_else(|| forge_packs::types_engine::builtin(lang.as_str()).map(|(_, s)| s));
    match section {
        Some(s) => (s.label, s.server),
        None => (lang.to_string(), lang.to_string()),
    }
}

impl Worker {
    fn new(config: EngineConfig, shared: Arc<Shared>, code: fn(&str) -> Option<Code>) -> Worker {
        Worker {
            restart: forge_packs::glob::Globs::new(&config.restart),
            config,
            shared,
            code,
            slots: BTreeMap::new(),
            preload: VecDeque::new(),
        }
    }

    fn publish(&self) {
        let mut s = self.shared.status.lock().expect("status");
        s.servers.clear();
        s.failed.clear();
        for (lang, slot) in &self.slots {
            match slot {
                Slot::Up(p) => {
                    s.servers.insert(lang.clone(), p.name());
                }
                Slot::Failed(why, _) => {
                    s.failed.insert(lang.clone(), why.clone());
                }
            }
        }
        let mut loading: Vec<Lang> = self.preload.iter().map(|p| p.0.clone()).collect();
        loading.dedup();
        s.loading = loading;
    }

    /// The running server of `lang`, started (again) when it is not.
    fn server(&mut self, lang: &Lang) -> Result<&mut Box<dyn TypesServer>, String> {
        let restart = match self.slots.get(lang) {
            None => true,
            Some(Slot::Up(p)) => !p.alive(),
            Some(Slot::Failed(_, at)) => at.elapsed() > RETRY,
        };
        if restart {
            let Some(cfg) = self.config.servers.get(lang) else {
                return Err(format!(
                    "no {} types engine is configured",
                    names(&self.config, lang).0
                ));
            };
            let t = Instant::now();
            let started = match (self.code)(&cfg.section.code) {
                Some(code) => (code.start)(&self.config.root, cfg, &self.config.log),
                None => Err(format!("Forge has no code {} for it", cfg.section.code)),
            };
            let slot = match started {
                Ok(p) => {
                    self.shared.log(&format!(
                        "started {} in {} ms",
                        p.name(),
                        t.elapsed().as_millis()
                    ));
                    if cfg.section.preload {
                        self.preload.retain(|p| &p.0 != lang);
                        for f in p.preload_files() {
                            self.preload.push_back((lang.clone(), f));
                        }
                    }
                    Slot::Up(p)
                }
                Err(e) => {
                    self.shared.log(&format!("{lang} failed: {e}"));
                    Slot::Failed(e, Instant::now())
                }
            };
            self.slots.insert(lang.clone(), slot);
            self.publish();
        }
        match self.slots.get_mut(lang) {
            Some(Slot::Up(p)) => Ok(p),
            Some(Slot::Failed(e, _)) => Err(format!("did not start: {e}")),
            None => unreachable!(),
        }
    }

    fn stop_engines(&mut self) {
        for slot in self.slots.values_mut() {
            if let Slot::Up(p) = slot {
                p.stop();
            }
        }
        self.slots.clear();
        self.preload.clear();
        self.publish();
    }

    fn run(mut self, rx: Receiver<Job>) {
        // the configured engines start at once, so the first question finds them ready
        let langs: Vec<Lang> = self.config.servers.keys().cloned().collect();
        for lang in &langs {
            let _ = self.server(lang);
        }
        loop {
            let wait = if self.preload.is_empty() {
                Duration::from_secs(3600)
            } else {
                Duration::ZERO
            };
            match rx.recv_timeout(wait) {
                Ok(Job::Request(Request::Stop, tx)) => {
                    self.shared.log("asked to stop");
                    self.shared.stopping.store(true, Ordering::SeqCst);
                    self.stop_engines();
                    let _ = tx.send(Response {
                        stopping: true,
                        ..Response::default()
                    });
                    return;
                }
                Ok(Job::Stop) => {
                    self.shared.stopping.store(true, Ordering::SeqCst);
                    self.stop_engines();
                    return;
                }
                Ok(Job::Request(req, tx)) => {
                    let resp = self.handle(req);
                    let _ = tx.send(resp);
                }
                Err(RecvTimeoutError::Timeout) => self.preload_one(),
                Err(RecvTimeoutError::Disconnected) => {
                    self.stop_engines();
                    return;
                }
            }
        }
    }

    fn preload_one(&mut self) {
        let Some((lang, file)) = self.preload.pop_front() else {
            return;
        };
        let t = Instant::now();
        if let Some(Slot::Up(s)) = self.slots.get_mut(&lang) {
            s.warm(&file);
        }
        self.shared.log(&format!(
            "loaded the project of {} in {} ms",
            file.display(),
            t.elapsed().as_millis()
        ));
        if self.preload.is_empty() {
            self.publish();
        }
    }

    fn handle(&mut self, req: Request) -> Response {
        let t = Instant::now();
        let r = match req {
            Request::Changed { paths } => {
                if paths.iter().any(|p| self.restart.matches(p)) {
                    self.shared
                        .log("dependencies changed: restarting the servers");
                    self.stop_engines();
                } else {
                    let root = self.config.root.clone();
                    for p in &paths {
                        let path = root.join(p);
                        for (lang, slot) in self.slots.iter_mut() {
                            let Slot::Up(s) = slot else { continue };
                            let watch = self
                                .config
                                .servers
                                .get(lang)
                                .map_or(&[][..], |c| c.section.watch.as_slice());
                            let ext = Path::new(p).extension().and_then(|e| e.to_str());
                            if watch.is_empty() || ext.is_some_and(|e| watch.iter().any(|w| w == e))
                            {
                                s.changed(&path);
                            }
                        }
                    }
                }
                Response::default()
            }
            Request::Restart => {
                self.stop_engines();
                Response::default()
            }
            Request::Types { lang, matches } => {
                let n = matches.len();
                let result = self.server(&lang).and_then(|p| p.answer(&matches));
                self.shared.log(&format!(
                    "{lang}: answered {n} matches in {:.1} ms",
                    t.elapsed().as_secs_f64() * 1000.0
                ));
                match result {
                    Ok(v) => Response {
                        verdicts: Some(v),
                        ..Response::default()
                    },
                    Err(e) => self.failed(&lang, e),
                }
            }
            Request::Diagnostics {
                lang,
                files,
                warnings,
            } => {
                let result = self.server(&lang).and_then(|p| p.diagnose(&files));
                self.shared.log(&format!(
                    "{lang}: diagnosed {} file(s) in {:.1} ms",
                    files.len(),
                    t.elapsed().as_secs_f64() * 1000.0
                ));
                match result {
                    Ok(per_file) => Response {
                        diagnostics: Some(
                            per_file
                                .iter()
                                .flat_map(|(now, base)| added(now, base, warnings))
                                .collect(),
                        ),
                        ..Response::default()
                    },
                    Err(e) => self.failed(&lang, e),
                }
            }
            Request::Check { lang, files } => {
                let result = self.server(&lang).and_then(|t| t.check_change(&files));
                self.shared.log(&format!(
                    "{lang}: checked {} file(s) and their importers in {:.1} ms",
                    files.len(),
                    t.elapsed().as_secs_f64() * 1000.0
                ));
                match result {
                    Ok(d) => Response {
                        diagnostics: Some(d),
                        ..Response::default()
                    },
                    Err(e) => self.failed(&lang, e),
                }
            }
            Request::Ping
            | Request::Register { .. }
            | Request::Unregister { .. }
            | Request::Stop => Response::default(),
        };
        self.shared.touch();
        r
    }

    fn failed(&mut self, lang: &Lang, e: String) -> Response {
        self.shared.log(&format!("{lang}: {e}"));
        // a server that died is started again by the next question
        let name = match self.slots.get(lang) {
            Some(Slot::Up(p)) => p.name(),
            _ => names(&self.config, lang).1,
        };
        Response {
            error: Some(format!("{name} {e}")),
            ..Response::default()
        }
    }
}
