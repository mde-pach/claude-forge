//! `forge serve types`: the repository's type service (06.124–06.132).
//!
//! The socket is accepted on one thread and each connection served on its own; `ping`, `register` and
//! `unregister` are answered there at once. The rest goes to the host's thread ([`host`]), which runs the units
//! their starters load and hands each question to the instance of the server it is for: one thread per instance, which owns its
//! language server (under its own [`Supervisor`]) and answers its questions in order; with nothing to do it loads
//! the files its server's code names (`preload`).

use std::collections::{BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use forge_core::output::Note;
use forge_core::world::clock::Clock;
use forge_core::world::proc::Proc;
use forge_packs::model::tool_serve::language_id;
use forge_sdk::types::{LanguageClients, ServerError, ServerLaunch, TypeServer, verdicts};

use super::config::Instanced;
use super::{Failure, Request, Response, added};
use crate::error::ServiceError;
use crate::lifecycle::{Event, Refusal, Runtime, State, Supervisor};
use crate::policy::{Supervision, Waits};
use crate::rpc::{ClientWorld, Clients};
use crate::server::Log;
use connections::{InstanceState, Shared};
use relay::{Out, Relays};

mod connections;
mod docs;
mod host;
mod relay;

pub use host::{HostWorld, fingerprint, serve};

/// The pack host as the type service sees it (ARCHITECTURE.md invariant 5; forge-project implements it).
pub trait LanguageCode: std::fmt::Debug + Sync {
    /// Starts a server through the `type-service` code `name`, which its starter resolved (06.124), its connections
    /// opened by `clients`.
    fn start(
        &self,
        name: &str,
        launch: &ServerLaunch,
        clients: &dyn LanguageClients,
    ) -> Result<Box<dyn TypeServer>, ServerError>;
}

/// What an instance needs from the World.
#[derive(Debug, Clone, Copy)]
pub struct ServiceWorld<'a> {
    /// The process runner, which starts the language servers.
    pub proc: &'a Proc,
    /// The languages' `type-service` code.
    pub code: &'a dyn LanguageCode,
    /// The clock.
    pub clock: &'a Clock,
    /// The supervision table.
    pub supervision: &'a Supervision,
    /// The waits (a language server's requests).
    pub waits: &'a Waits,
}

/// What the host hands an instance.
enum Job {
    /// A request, its answer's channel, and whether its asker stopped waiting (06.162).
    Ask(Request, Sender<Response>, Arc<AtomicBool>),
    /// An LSP client is relayed to the server (06.133).
    RelayOpen(u64, Out, Sender<Response>),
    /// One of its messages.
    Relay(u64, serde_json::Value),
    /// It left.
    RelayGone(u64),
    /// A session registered: a server that gave up in others is started again when it is next asked (06.118).
    Session(String),
    /// The type environment of a unit it serves changed: its server starts again (06.128).
    Reset,
    /// A unit now wants its server at once, not only for a relayed client (06.125): it starts.
    Start,
}

/// One instance: a server and the units' questions to it (06.124).
struct Service<'w> {
    config: Instanced,
    supervisor: Supervisor,
    server: Option<Box<dyn TypeServer>>,
    shared: Arc<Shared>,
    state: Arc<InstanceState>,
    world: ServiceWorld<'w>,
    preload: VecDeque<PathBuf>,
    relays: Relays,
    log: Log,
    log_path: PathBuf,
}

impl Service<'_> {
    fn now(&self) -> Duration {
        self.world.clock.since_epoch()
    }

    /// Runs until the host stops it (its channel closes, or a `stop`).
    fn run(&mut self, rx: &Receiver<Job>) {
        // It starts at once, so the first question finds it ready (06.125).
        self.start_wanted();
        loop {
            let wait = if self.preload.is_empty() { self.world.supervision.orphan_check } else { Duration::ZERO };
            match rx.recv_timeout(wait) {
                Ok(job) => {
                    if !self.on_job(job) {
                        return;
                    }
                }
                Err(RecvTimeoutError::Timeout) => self.preload_one(),
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// Handles one job; `false` when the instance ends.
    fn on_job(&mut self, job: Job) -> bool {
        match job {
            Job::Ask(Request::Stop, tx, _) => {
                self.end();
                let _ = tx.send(Response { stopping: true, ..Response::default() });
                false
            }
            Job::Ask(req, tx, gone) => {
                let r = self.handle(req, &gone);
                let _ = tx.send(r);
                true
            }
            Job::RelayOpen(client, out, tx) => {
                self.relay_open(client, out);
                let _ = tx.send(Response::default());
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
            Job::Session(session) => {
                let (now, policy) = (self.now(), self.world.supervision);
                self.supervisor.step(Event::Session(session), now, policy);
                self.publish();
                true
            }
            Job::Reset => {
                self.log.line("the type environment changed: restarting the server");
                self.end();
                self.start_wanted();
                true
            }
            Job::Start => {
                self.config.language.lazy = false;
                self.start_wanted();
                true
            }
        }
    }

    /// Starts the server, unless only relayed clients use it and none is relayed to it.
    fn start_wanted(&mut self) {
        if !self.config.language.lazy || self.relayed() {
            let _ = self.server();
        }
    }

    fn publish(&self) {
        let Ok(mut s) = self.state.view.lock() else {
            return;
        };
        s.server = self.server.as_ref().map(|s| s.describe());
        s.failed = match (&self.server, &self.supervisor.state) {
            (None, State::Failed { why, .. } | State::GaveUp { why }) => Some(why.clone()),
            _ => None,
        };
        s.loading = !self.preload.is_empty();
    }

    /// The running server, started (again) when it is not, as its supervisor decides.
    fn server(&mut self) -> Result<&mut Box<dyn TypeServer>, String> {
        let driven = self.supervise();
        self.publish();
        match (&mut self.server, driven) {
            (Some(server), Ok(())) => Ok(server),
            (_, driven) => {
                Err(ServiceError::ended(driven, &self.supervisor.state, &self.config.language.label).to_string())
            }
        }
    }

    /// Steps the supervisor when the server is not running (it exited, or never started), performing its effects;
    /// `Err` when it refused.
    fn supervise(&mut self) -> Result<(), Refusal> {
        let event = match &self.server {
            Some(s) if s.alive() => return Ok(()),
            Some(_) => {
                self.server = None;
                Event::Exited("its server exited".to_owned())
            }
            None => Event::StartRequested,
        };
        // the supervisor is out of the service while the service performs its effects
        let label = self.config.language.label.clone();
        let mut supervisor = std::mem::replace(&mut self.supervisor, Supervisor::new(label));
        let result = supervisor.drive(event, self.world.clock, self.world.supervision, self);
        self.supervisor = supervisor;
        result
    }

    /// Starts the server through its code: the event that ends `starting`.
    fn start(&mut self) -> Event {
        let launched = match &self.config.language.launch {
            Ok(l) => l.clone(),
            Err(why) => return Event::StartFailed(why.clone()),
        };
        let launch = ServerLaunch {
            root: self.config.root.clone(),
            folder: self.config.root.join(&self.config.language.folder),
            unit: self.config.unit.clone(),
            command: launched.command,
            env: launched.env,
            server: launched.server,
            settings: launched.settings,
            initialization: launched.initialization,
            uninstalled: launched.uninstalled,
            log: self.log_path.clone(),
            files: self.config.files.clone(),
        };
        let t = Instant::now();
        let clients = Clients(ClientWorld {
            proc: self.world.proc,
            supervision: self.world.supervision,
            waits: self.world.waits,
        });
        let started = match &launched.code {
            Some(name) => self.world.code.start(name, &launch, &clients),
            None => forge_sdk::lsp::Lsp::start(&launch, &clients).map(|s| Box::new(s) as Box<dyn TypeServer>),
        };
        let server = match started {
            Ok(server) => server,
            Err(e) => {
                self.log.line(&e.to_string());
                return Event::StartFailed(e.to_string());
            }
        };
        self.log.line(&format!("started {} in {} ms", server.describe(), t.elapsed().as_millis()));
        self.preload = server.preload().into();
        self.server = Some(server);
        self.relay_restarted();
        Event::ReadyCheckPassed(self.config.language.key.clone())
    }

    /// Stops the server on request.
    fn end(&mut self) {
        self.stop();
        self.supervisor.step(Event::Stopped, self.now(), self.world.supervision);
        self.publish();
    }

    fn preload_one(&mut self) {
        let Some(file) = self.preload.pop_front() else {
            return;
        };
        let t = Instant::now();
        if let Some(s) = &mut self.server {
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
                self.end();
                Response::default()
            }
            Request::Types { matches, .. } => {
                let state = self.state.clone();
                match self.server() {
                    Err(e) => Response::failed(Failure::Failed, e),
                    Ok(s) => types_by_file(s, &matches, &state.answered, gone),
                }
            }
            Request::Diagnostics { files, .. } => match self.server() {
                Err(e) => Response::failed(Failure::Failed, e),
                Ok(s) => s.diagnose(&files).map_or_else(server_failure, |per_file| {
                    let d = per_file.iter().flat_map(added).collect();
                    Response { diagnostics: Some(d), ..Response::default() }
                }),
            },
            Request::Served { by, .. } if self.not_by(&by).is_some() => {
                Response::failed(Failure::Failed, self.not_by(&by).unwrap_or_default())
            }
            Request::Served { asked, .. } => match self.server() {
                Err(e) => Response::failed(Failure::Failed, e),
                Ok(s) => s
                    .served(&asked)
                    .map_or_else(server_failure, |files| Response { served: Some(files), ..Response::default() }),
            },
            Request::Ping
            | Request::Load { .. }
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

    /// Why the server is not the one named `by`, when it is not: it is another, or it cannot run.
    fn not_by(&self, by: &str) -> Option<String> {
        let language = &self.config.language;
        match &language.launch {
            Ok(l) if l.server.name == by => None,
            Ok(l) => Some(format!("the {} server is {}, not {by}", self.config.slot, l.server.name)),
            Err(why) => Some(format!("{} cannot run: {why}", language.label)),
        }
    }

    /// Source files changed (06.128): each is re-sent to the server when it reads it, by its extension.
    fn changed(&mut self, paths: &[String]) {
        let (Some(server), Ok(launched)) = (self.server.as_mut(), &self.config.language.launch) else { return };
        for p in paths.iter().filter(|p| language_id(&launched.server.language_ids, p.as_ref()).is_some()) {
            server.changed(&self.config.root.join(p));
        }
    }
}

impl Runtime for Service<'_> {
    fn spawn(&mut self) -> Option<Event> {
        Some(self.start())
    }

    fn stop(&mut self) {
        if let Some(mut server) = self.server.take() {
            server.stop();
        }
        self.preload.clear();
    }

    fn note(&mut self, note: Note) {
        self.log.line(&note.text);
        if let Ok(mut s) = self.state.view.lock() {
            forge_core::output::record(&mut s.notes, note);
        }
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
