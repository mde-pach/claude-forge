//! `forge serve types`: the unit's type service (06.124–06.132).
//!
//! The socket is accepted on one thread and each connection served on its own; `ping`, `register` and
//! `unregister` are answered there at once. Questions go to this thread, which owns the language servers (one
//! slot per language, each under its own [`Supervisor`]) and answers them in order; with nothing to do it loads
//! the projects of the languages that preload, and checks that it is not idle or orphaned.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use forge_core::output::Note;
use forge_core::world::clock::Clock;
use forge_sdk::Ports;
use forge_sdk::types::{ServerError, ServerLaunch, TypeServer, verdicts};

use super::config::TypesConfig;
use super::{Failure, Request, Response, Status, added};
use crate::error::ServiceError;
use crate::lifecycle::{Event, Refusal, Runtime, State, Supervisor};
use crate::policy::{Supervision, Waits};
use crate::rpc::{ClientWorld, Clients};
use crate::server::{Log, Place};
use crate::socket::Bound;
use crate::start::save_ended;
use connections::{Shared, accept};
use relay::{Out, Relays};

mod connections;
mod docs;
mod relay;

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

enum Job {
    /// A request, its answer's channel, and whether its asker stopped waiting (06.162).
    Ask(Request, Sender<Response>, Arc<AtomicBool>),
    /// An LSP client asks to be relayed to the server of a language (06.133).
    RelayOpen(u64, String, Out, Sender<Response>),
    /// One of its messages.
    Relay(u64, serde_json::Value),
    /// It left.
    RelayGone(u64),
    /// The last session left.
    LastSessionLeft,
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
            answered: 0,
            notes: Vec::new(),
        }),
        sessions: Mutex::default(),
        last: Mutex::new(Instant::now()),
        clients: AtomicUsize::new(0),
        stopping: AtomicBool::new(false),
        answered: std::sync::atomic::AtomicU64::new(0),
    });
    let (jobs, rx) = mpsc::channel::<Job>();
    {
        let shared = shared.clone();
        std::thread::spawn(move || accept(&listener, &shared, &jobs));
    }
    let mut service = Service {
        config,
        shared: shared.clone(),
        world,
        slots: BTreeMap::new(),
        preload: VecDeque::new(),
        relays: Relays::default(),
        log,
        log_path: place.log.clone(),
    };
    service.run(&rx, &bound);
    shared.stopping.store(true, Ordering::SeqCst);
    service.stop_all();
    bound.release();
    save_ended(place, &super::client::label(&service.config.unit));
    service.log.line("stopped");
    Ok(())
}

/// One language's server and its lifecycle.
struct Slot {
    supervisor: Supervisor,
    server: Option<Box<dyn TypeServer>>,
}

impl Slot {
    /// Why its server is not running, when its supervisor failed or gave up.
    fn failure(&self) -> Option<&str> {
        match (&self.server, &self.supervisor.state) {
            (None, State::Failed { why, .. } | State::GaveUp { why }) => Some(why),
            _ => None,
        }
    }
}

struct Service<'w> {
    config: TypesConfig,
    shared: Arc<Shared>,
    world: ServiceWorld<'w>,
    slots: BTreeMap<String, Slot>,
    preload: VecDeque<(String, PathBuf)>,
    relays: Relays,
    log: Log,
    log_path: PathBuf,
}

impl Service<'_> {
    fn now(&self) -> Duration {
        self.world.clock.since_epoch()
    }

    /// Runs until the service ends.
    fn run(&mut self, rx: &Receiver<Job>, bound: &Bound) {
        // The configured languages start at once, so the first question finds them ready (06.125).
        self.start_all();
        let mut checked = Instant::now();
        loop {
            let wait = if self.preload.is_empty() { self.world.supervision.orphan_check } else { Duration::ZERO };
            let go_on = match rx.recv_timeout(wait) {
                Ok(job) => self.on_job(job),
                Err(RecvTimeoutError::Timeout) => {
                    self.preload_one();
                    true
                }
                Err(RecvTimeoutError::Disconnected) => false,
            };
            if !go_on || !self.check(&mut checked, bound) {
                return;
            }
        }
    }

    /// Handles one job; `false` when the service ends.
    fn on_job(&mut self, job: Job) -> bool {
        match job {
            Job::Ask(Request::Stop, tx, _) => {
                self.log.line("asked to stop");
                self.shared.stopping.store(true, Ordering::SeqCst);
                self.stop_all();
                let _ = tx.send(Response { stopping: true, ..Response::default() });
                false
            }
            Job::LastSessionLeft => {
                self.log.line("the last session left");
                false
            }
            Job::Ask(req, tx, gone) => {
                let r = self.handle(req, &gone);
                let _ = tx.send(r);
                true
            }
            Job::RelayOpen(client, language, out, tx) => {
                let r = match self.config.relays.get(&language) {
                    Some(slot) => {
                        self.relay_open(client, slot.clone(), out);
                        Response::default()
                    }
                    None => Response::failed(Failure::UnknownLanguage, format!("no server serves {language} here")),
                };
                let _ = tx.send(r);
                true
            }
            Job::Relay(client, msg) => {
                self.relay(client, msg);
                self.shared.touch();
                true
            }
            Job::RelayGone(client) => {
                self.relay_gone(client);
                true
            }
        }
    }

    /// What is checked after each job and each wait: the idle time, the repository and the socket (every
    /// `orphan_check`, from `checked`); `false` when the service ends.
    fn check(&mut self, checked: &mut Instant, bound: &Bound) -> bool {
        let supervision = self.world.supervision;
        let idle = self.shared.clients.load(Ordering::SeqCst) == 0
            && self.shared.last.lock().is_ok_and(|l| l.elapsed() >= supervision.idle_stop);
        if idle {
            self.log.line("idle: stopping");
            return false;
        }
        let kept = bound.kept(&self.config.root, checked, supervision.orphan_check);
        if !kept {
            self.log.line("the repository or the socket is gone: stopping");
        }
        kept
    }

    /// Starts every configured language's server but those only relayed clients use, unless one is relayed to.
    fn start_all(&mut self) {
        let langs: Vec<String> = self
            .config
            .languages
            .iter()
            .filter(|(slot, l)| !l.lazy || self.relayed(slot))
            .map(|(slot, _)| slot.clone())
            .collect();
        for lang in &langs {
            let _ = self.server(lang);
        }
    }

    fn publish(&self) {
        let Ok(mut s) = self.shared.status.lock() else {
            return;
        };
        let slots = || self.slots.iter().map(|(lang, slot)| (lang.clone(), slot));
        s.servers = slots().filter_map(|(lang, slot)| Some((lang, slot.server.as_ref()?.describe()))).collect();
        s.failed = slots().filter_map(|(lang, slot)| Some((lang, slot.failure()?.to_owned()))).collect();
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
        let refused = self.supervise(lang, &label);
        self.publish();
        if let Some(why) = refused {
            return Err(format!("{label} did not start: {why}"));
        }
        match self.slots.get_mut(lang) {
            Some(Slot { server: Some(s), .. }) => Ok(s),
            Some(slot) => Err(match slot.failure() {
                Some(why) => format!("{label} did not start: {why}"),
                None => format!("{label} is {}", slot.supervisor.state),
            }),
            None => Err(format!("{label} has no slot")),
        }
    }

    /// Steps `lang`'s supervisor when its server is not running (it exited, or never started), performing its
    /// effects; why it refused, when it did.
    fn supervise(&mut self, lang: &str, label: &str) -> Option<String> {
        let slot = self
            .slots
            .entry(lang.to_owned())
            .or_insert_with(|| Slot { supervisor: Supervisor::new(label.to_owned()), server: None });
        let event = match &slot.server {
            Some(s) if s.alive() => return None,
            Some(_) => {
                slot.server = None;
                Event::Exited("its server exited".to_owned())
            }
            None => Event::StartRequested,
        };
        // the supervisor is out of its slot while the service performs its effects
        let mut supervisor = std::mem::replace(&mut slot.supervisor, Supervisor::new(label.to_owned()));
        let (clock, policy) = (self.world.clock, self.world.supervision);
        let result = supervisor.drive(event, clock, policy, &mut SlotRun { service: self, lang });
        if let Some(slot) = self.slots.get_mut(lang) {
            slot.supervisor = supervisor;
        }
        result.err().map(|r| match r {
            Refusal::Disabled => "servers are switched off".to_owned(),
            Refusal::GaveUp(why) | Refusal::Failed(why) => why,
        })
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
            folder: self.config.root.join(&self.config.folder),
            unit: self.config.unit.clone(),
            command: launched.command,
            server: launched.server,
            settings: launched.settings,
            initialization: launched.initialization,
            unresolved: launched.unresolved,
            log: self.log_path.clone(),
            files: self.config.files.clone(),
        };
        let (code, preload) = (language.code, language.preload);
        let t = Instant::now();
        let clients = Clients(ClientWorld {
            proc: self.world.ports.proc,
            supervision: self.world.supervision,
            waits: self.world.waits,
        });
        let started = match code {
            Some(code) => (code.start)(&launch, &clients, &self.world.ports),
            None => forge_sdk::lsp::Lsp::start(&launch, &clients).map(|s| Box::new(s) as Box<dyn TypeServer>),
        };
        let server = match started {
            Ok(server) => server,
            Err(e) => {
                self.log.line(&format!("{lang} did not start: {e}"));
                return Event::StartFailed(e.to_string());
            }
        };
        self.log.line(&format!("started {} in {} ms", server.describe(), t.elapsed().as_millis()));
        if preload {
            self.preload.retain(|p| p.0 != lang);
            self.preload.extend(server.preload().into_iter().map(|f| (lang.to_owned(), f)));
        }
        if let Some(slot) = self.slots.get_mut(lang) {
            slot.server = Some(server);
        }
        self.relay_restarted(lang);
        Event::ReadyCheckPassed(self.config.fingerprint.clone())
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

    fn handle(&mut self, req: Request, gone: &AtomicBool) -> Response {
        let t = Instant::now();
        let asked = asked(&req);
        if let Some(a) = &asked {
            self.log.line(&format!("asked {a}"));
        }
        let r = match req {
            Request::Changed { paths } => {
                self.changed(&paths);
                Response::default()
            }
            Request::Restart => {
                self.stop_all();
                Response::default()
            }
            Request::Types { lang, matches } => {
                let shared = self.shared.clone();
                match self.server(&lang) {
                    Err(e) => self.unavailable(&lang, e),
                    Ok(s) => types_by_file(s, &matches, &shared.answered, gone),
                }
            }
            Request::Diagnostics { lang, files, warnings } => match self.server(&lang) {
                Err(e) => self.unavailable(&lang, e),
                Ok(s) => s.diagnose(&files).map_or_else(server_failure, |per_file| {
                    let d = per_file.iter().flat_map(|f| added(f, warnings)).collect();
                    Response { diagnostics: Some(d), ..Response::default() }
                }),
            },
            Request::Served { slot, by, .. } if self.not_by(&slot, &by).is_some() => {
                Response::failed(Failure::Failed, self.not_by(&slot, &by).unwrap_or_default())
            }
            Request::Served { slot, asked, .. } => match self.server(&slot) {
                Err(e) => self.unavailable(&slot, e),
                Ok(s) => s
                    .served(&asked)
                    .map_or_else(server_failure, |files| Response { served: Some(files), ..Response::default() }),
            },
            Request::Ping
            | Request::Register { .. }
            | Request::Unregister { .. }
            | Request::Stop
            | Request::Relay { .. } => Response::default(),
        };
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        self.log
            .line(&asked.map_or_else(|| format!("answered in {ms:.1} ms"), |a| format!("answered {a} in {ms:.1} ms")));
        self.shared.touch();
        r
    }

    /// Why `slot`'s server is not the one named `by`, when it is not: it is another, or none can run.
    fn not_by(&self, slot: &str, by: &str) -> Option<String> {
        match self.config.languages.get(slot).map(|l| (&l.label, &l.launch)) {
            None => Some(format!("the type service has no {slot} server")),
            Some((_, Ok(l))) if l.server.name == by => None,
            Some((_, Ok(l))) => Some(format!("the {slot} server is {}, not {by}", l.server.name)),
            Some((label, Err(why))) => Some(format!("{label} cannot run: {why}")),
        }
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
            self.start_all();
            return;
        }
        let root = self.config.root.clone();
        for (lang, slot) in &mut self.slots {
            let Some(server) = slot.server.as_mut() else {
                continue;
            };
            let watch = self.config.languages.get(lang).map_or(&[][..], |l| l.watch.as_slice());
            let watched = |p: &&String| {
                let ext = Path::new(p).extension().and_then(|e| e.to_str());
                watch.is_empty() || ext.is_some_and(|e| watch.iter().any(|w| w == e))
            };
            for p in paths.iter().filter(watched) {
                server.changed(&root.join(p));
            }
        }
    }
}

/// The service performing the effects of one language's supervisor.
struct SlotRun<'s, 'w> {
    service: &'s mut Service<'w>,
    lang: &'s str,
}

impl Runtime for SlotRun<'_, '_> {
    fn spawn(&mut self) -> Option<Event> {
        Some(self.service.start(self.lang))
    }

    fn stop(&mut self) {
        self.service.stop(self.lang);
    }

    fn note(&mut self, note: Note) {
        self.service.note(note.text);
    }
}

/// What a question that makes a server work asks, for the log: a slow answer, or one never given in time, says which
/// question it was and how big.
fn asked(req: &Request) -> Option<String> {
    let count = |paths: &mut dyn Iterator<Item = &String>| paths.collect::<BTreeSet<_>>().len();
    Some(match req {
        Request::Types { lang, matches } => {
            let rules: BTreeSet<&str> = matches.iter().map(|m| m.rule.as_str()).collect();
            let rules: Vec<&str> = rules.into_iter().collect();
            let files = count(&mut matches.iter().map(|m| &m.file));
            format!("{lang} types: {} matches in {files} files ({})", matches.len(), rules.join(", "))
        }
        Request::Diagnostics { lang, files, .. } => format!("{lang} diagnostics: {} files", files.len()),
        Request::Served { slot, by, asked } => format!("{slot} served by {by}: {} files", asked.files.len()),
        _ => return None,
    })
}

/// A `types` request answered file by file (06.162): each file answered counts in `answered`; once its asker
/// stopped waiting (`gone`), the files left are not asked.
fn types_by_file(
    s: &mut Box<dyn TypeServer>,
    matches: &[forge_sdk::types::Match],
    answered: &std::sync::atomic::AtomicU64,
    gone: &AtomicBool,
) -> Response {
    let sep = s.module_separator();
    s.asking();
    let mut files: Vec<&str> = Vec::new();
    for m in matches {
        if !files.contains(&m.file.as_str()) {
            files.push(&m.file);
        }
    }
    let mut out: Vec<Option<forge_sdk::types::Verdict>> = vec![None; matches.len()];
    for file in files {
        if gone.load(Ordering::SeqCst) {
            return Response::failed(Failure::Failed, "its asker stopped waiting");
        }
        let at: Vec<usize> = (0..matches.len()).filter(|&i| matches[i].file == file).collect();
        let part: Vec<_> = at.iter().map(|&i| matches[i].clone()).collect();
        match s.find(&part) {
            Err(e) => return server_failure(e),
            Ok(found) => {
                for (k, v) in verdicts(&part, &found, sep).into_iter().enumerate() {
                    out[at[k]] = Some(v);
                }
            }
        }
        answered.fetch_add(1, Ordering::SeqCst);
    }
    Response { verdicts: Some(out.into_iter().flatten().collect()), ..Response::default() }
}

fn server_failure(e: ServerError) -> Response {
    match e {
        ServerError::Loading => Response::failed(Failure::Loading, e.to_string()),
        ServerError::Failed(_) => Response::failed(Failure::Failed, e.to_string()),
    }
}
