//! The repository's type service (06.124): it runs each unit with the configuration its starter handed it in `load`
//! (it never reads the project), one instance of each server per folder on a thread of its own, shared by the units
//! that run it alike, and hands each question to its unit's instance. It stops when asked, when the last session leaves, when idle, or when its repository or socket is gone.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use forge_core::fs::LockError;
use forge_core::state::StateError;
use forge_core::world::World;
use serde_json::{Value, json};

use super::connections::{HostJob, accept};
use super::disk::Disk;
use super::instances::Instances;
use super::relay::Out;
use super::shared::{Shared, UnitView};
use super::{Job, LanguageCode};
use crate::error::ServiceError;
use crate::policy::{SUPERVISION, WAITS};
use crate::server::{Fingerprint, Log, Place};
use crate::socket::Bound;
use crate::start::record_end;
use crate::types::config::{Instanced, TypesConfig};
use crate::types::{Failure, Request, Response};

/// What the host and its instances need from the World.
#[derive(Clone, Copy)]
pub struct HostWorld<'a> {
    /// The World.
    pub world: &'a World,
    /// The languages' `type-service` code.
    pub code: &'a dyn LanguageCode,
}

/// The type service's own fingerprint (06.121): Forge's version and the repository.
pub fn fingerprint(root: &Path) -> Fingerprint {
    Fingerprint::of(&json!({"types": root}))
}

/// Serves the repository of `place` on its socket until it stops, each unit run with the configuration its
/// starter hands it (06.124). Fails when another service answers on the socket (06.116).
pub fn serve(place: &Place, world: HostWorld<'_>) -> Result<(), ServiceError> {
    let (root, addr) = (&place.root, &place.socket);
    let (listener, bound) = Bound::bind(addr)?;
    let mut log = Log::open(&place.log);
    log.line(&format!("serving {} on {}", root.display(), addr.display()));
    let shared = Arc::new(Shared {
        pid: std::process::id(),
        root: root.clone(),
        fingerprint: fingerprint(root),
        units: Mutex::default(),
        instances: Mutex::default(),
        sessions: Mutex::default(),
        last: Mutex::new(Instant::now()),
        clients: AtomicUsize::new(0),
        answering: AtomicUsize::new(0),
        stopping: AtomicBool::new(false),
    });
    let (jobs, rx) = mpsc::channel::<HostJob>();
    {
        let shared = shared.clone();
        std::thread::spawn(move || accept(&listener, &shared, &jobs));
    }
    std::thread::scope(|scope| {
        let mut host = Host {
            shared: shared.clone(),
            world: world.world,
            disk: Disk::new(world.world.git.repo(root)),
            looked: None,
            units: BTreeMap::new(),
            clients: BTreeMap::new(),
            instances: Instances::new(scope, shared.clone(), world, &place.log),
            log,
            place,
            left: false,
        };
        let ending = host.run(&rx, &bound);
        shared.stopping.store(true, Ordering::SeqCst);
        host.instances.stop();
        host.log.line("stopped");
        if ending == Ending::Asked {
            // recorded last: a starter that asked it to stop waits for the socket to go, the record's lock held
            bound.release();
            let _ = host.record_end(SUPERVISION.lock_wait(), || true);
        }
    });
    // what was asked and not taken is told that the service stops
    drop(rx);
    shared.answered(SUPERVISION.stop_grace);
    Ok(())
}

/// How the service's work ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ending {
    /// It was asked to stop.
    Asked,
    /// On its own: its end is recorded and its socket gone ([`Host::ends`]).
    Itself,
}

struct Host<'scope, 'env> {
    shared: Arc<Shared>,
    world: &'env World,
    /// The files as every instance knows them.
    disk: Disk,
    /// When they were last looked at.
    looked: Option<Instant>,
    /// Each unit's configuration, as its starter handed it.
    units: BTreeMap<String, TypesConfig>,
    /// What each language LSP clients are relayed for runs with, as their starter handed it (06.133): beside the
    /// units, whose `load`s never drop it.
    clients: BTreeMap<String, TypesConfig>,
    instances: Instances<'scope, 'env>,
    log: Log,
    place: &'env Place,
    /// Whether the last session left: the service ends unless one came since.
    left: bool,
}

impl Host<'_, '_> {
    /// Runs until the service ends.
    fn run(&mut self, rx: &Receiver<HostJob>, bound: &Bound) -> Ending {
        let mut checked = Instant::now();
        loop {
            let go_on = match rx.recv_timeout(SUPERVISION.orphan_check) {
                Ok(job) => self.on_job(job),
                Err(RecvTimeoutError::Timeout) => true,
                Err(RecvTimeoutError::Disconnected) => false,
            };
            if !go_on {
                return Ending::Asked;
            }
            // checked after each job and each wait, the repository and the socket every `orphan_check`
            let orphan = !bound.kept(&self.shared.root, &mut checked, SUPERVISION.orphan_check);
            if let Some(why) = self.ends(bound, orphan) {
                self.log.line(&format!("{why}: stopping"));
                return Ending::Itself;
            }
        }
    }

    /// Why the service, with these `sessions`, has nothing left to do; `None` when it has.
    fn over(&self, orphan: bool, sessions: &BTreeSet<String>) -> Option<&'static str> {
        let idle = || {
            self.shared.clients.load(Ordering::SeqCst) == 0
                && self.shared.last.lock().is_ok_and(|l| l.elapsed() >= SUPERVISION.idle_stop)
        };
        match () {
            () if orphan => Some("the repository or the socket is gone"),
            () if self.left && sessions.is_empty() => Some("the last session left"),
            () if idle() => Some("idle"),
            () => None,
        }
    }

    /// Ends the service when it is over, in one step for every starter and every session: it takes no more
    /// connections, its socket is gone and its end is recorded; only then are its servers stopped. Why it ended;
    /// `None` too while a starter holds the record, which may be asking for it: looked at again at the next check.
    fn ends(&self, bound: &Bound, orphan: bool) -> Option<&'static str> {
        let sessions = || self.shared.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        let end = || {
            let sessions = sessions();
            let why = self.over(orphan, &sessions)?;
            self.shared.stopping.store(true, Ordering::SeqCst);
            bound.release();
            Some(why)
        };
        self.over(orphan, &sessions())?;
        let mut why = None;
        let recorded = self.record_end(WAITS.poll, || {
            why = end();
            why.is_some()
        });
        match recorded {
            Ok(_) | Err(StateError::Lock(LockError::Locked { .. })) => why,
            // no record can be kept: the service ends all the same
            Err(_) => why.or_else(end),
        }
    }

    fn record_end(&self, wait: Duration, ends: impl FnOnce() -> bool) -> Result<bool, StateError> {
        let world = self.world;
        record_end(&world.home, self.place, (&self.shared.fingerprint, &world.clock), wait, ends)
    }

    /// Handles one job; `false` when the service ends.
    fn on_job(&mut self, job: HostJob) -> bool {
        match job {
            HostJob::Ask(_, Request::Stop, tx, _) => {
                self.log.line("asked to stop");
                self.shared.stopping.store(true, Ordering::SeqCst);
                self.instances.stop();
                let _ = tx.send(Response { stopping: true, ..Response::default() });
                return false;
            }
            HostJob::Ask(unit, req, tx, gone) => {
                if let Some(r) = self.route(&unit.unwrap_or_default(), req, &tx, gone) {
                    let _ = tx.send(r);
                }
            }
            HostJob::Session(session) => self.instances.tell(|_| Some(Job::Session(session.clone()))),
            HostJob::LastSessionLeft => self.left = true,
            HostJob::RelayOpen(client, language, config, out, tx) => {
                self.relay_open(&language, *config, client, (out, tx));
            }
            HostJob::Relay(client, msg) => self.relay(client, msg),
            HostJob::RelayGone(client) => self.instances.relay_gone(client),
        }
        true
    }

    /// Relays `client` to the server of `language`, which runs with `config` (06.133), and has it answered.
    fn relay_open(&mut self, language: &str, config: TypesConfig, client: u64, (out, tx): (Out, Sender<Response>)) {
        let served = config.servers.values().next().map(|l| l.key.clone());
        if self.clients.get(language).is_none_or(|c| c.fingerprint != config.fingerprint) {
            self.log.line(&format!("relaying {language}"));
            self.clients.insert(language.to_owned(), config);
            self.sync();
        }
        match served.filter(|key| self.instances.runs(key)) {
            Some(key) => self.instances.relay_open(client, key, out, tx),
            None => {
                let why = format!("no server serves {language} here");
                let _ = tx.send(Response::failed(Failure::NoServer, why));
            }
        }
    }

    /// Hands on a message of a relayed client, a request after a look at the files when the last is old.
    fn relay(&mut self, client: u64, msg: Value) {
        let request = msg.get("id").is_some() && msg.get("method").is_some();
        if request && self.looked.is_none_or(|l| l.elapsed() >= SUPERVISION.relayed_look) {
            self.look();
        }
        self.instances.relay(client, msg);
    }

    /// Hands `req` for `unit` to the instance it is for, which answers on `tx`; or the answer, when the host gives
    /// it itself.
    fn route(&mut self, unit: &str, req: Request, tx: &Sender<Response>, gone: Arc<AtomicBool>) -> Option<Response> {
        let tool = match &req {
            Request::Load { config } => {
                self.load(unit, *config.clone());
                return Some(Response { status: self.shared.status(Some(unit)), ..Response::default() });
            }
            Request::Restart => {
                for key in self.keys(unit) {
                    self.instances.send(&key, Job::Ask(Request::Restart, mpsc::channel().0, gone.clone()));
                }
                return Some(Response::default());
            }
            Request::Types { tool, .. } | Request::Diagnostics { tool, .. } | Request::Served { tool, .. } => {
                tool.clone()
            }
            Request::Ping
            | Request::Register { .. }
            | Request::Unregister { .. }
            | Request::Stop
            | Request::Relay { .. } => {
                return Some(Response::default());
            }
        };
        let key = match self.config(unit) {
            Err(why) => return Some(Response::failed(Failure::NotLoaded, why)),
            Ok(config) => match config.servers.get(&tool) {
                Some(server) => server.key.clone(),
                None => {
                    let why = format!("the type service has no {tool} server");
                    return Some(Response::failed(Failure::NoServer, why));
                }
            },
        };
        self.look();
        if self.instances.send(&key, Job::Ask(req, tx.clone(), gone)) {
            None
        } else {
            Some(Response::failed(Failure::Failed, format!("the {tool} server of {} stopped", self.label(unit))))
        }
    }

    fn label(&self, unit: &str) -> String {
        if unit.is_empty() { "the repository".to_owned() } else { unit.to_owned() }
    }

    /// The configuration of `unit`, or why it has none: no starter handed it one (06.124).
    fn config(&self, unit: &str) -> Result<&TypesConfig, String> {
        self.units.get(unit).ok_or_else(|| format!("{} is not loaded", self.label(unit)))
    }

    /// The configurations the service runs: the units', and the relayed clients'.
    fn configs(&self) -> impl Iterator<Item = &TypesConfig> {
        self.units.values().chain(self.clients.values())
    }

    /// The instances `unit` uses, those its relayed clients do included.
    fn keys(&self, unit: &str) -> BTreeSet<Fingerprint> {
        self.configs().filter(|c| c.unit == unit).flat_map(|c| c.servers.values().map(|l| l.key.clone())).collect()
    }

    /// Runs `unit` with `config`, unless it already runs with its fingerprint (06.124): the instances no unit uses
    /// any more stop, and those it uses now start.
    fn load(&mut self, unit: &str, mut config: TypesConfig) {
        if let Some(runs) = self.units.get_mut(unit).filter(|c| c.fingerprint == config.fingerprint) {
            if runs.packages != config.packages {
                runs.packages = config.packages;
                // from now on, a change of the new ones is one
                self.look();
                for key in self.keys(unit) {
                    self.instances.send(&key, Job::Reset);
                }
            }
            return;
        }
        config.unit = unit.to_owned();
        self.log.line(&format!("loaded {} ({} servers)", self.label(unit), config.servers.len()));
        self.units.insert(unit.to_owned(), config);
        self.sync();
    }

    /// Starts the instances the units and the relayed clients use and none runs, starts the server of one spawned
    /// waiting for a relayed client that a unit now wants at once (06.125), stops those none uses, and publishes the
    /// units.
    fn sync(&mut self) {
        let mut wanted: BTreeMap<Fingerprint, Instanced> = BTreeMap::new();
        for config in self.configs() {
            for server in config.servers.values() {
                let instanced = || Instanced {
                    root: config.root.clone(),
                    unit: config.unit.clone(),
                    server: server.clone(),
                    files: config.files.clone(),
                };
                let entry = wanted.entry(server.key.clone());
                entry.and_modify(|i| i.server.lazy &= server.lazy).or_insert_with(instanced);
            }
        }
        self.instances.keep(|key| wanted.contains_key(key));
        // a server started now reads the files as they are
        self.look();
        self.instances.start(wanted);
        let units: BTreeMap<String, UnitView> = self
            .units
            .iter()
            .map(|(unit, c)| {
                let instances = c.servers.values().filter_map(|l| self.instances.state(&l.key)).collect();
                (unit.clone(), UnitView { fingerprint: c.fingerprint.clone(), instances })
            })
            .collect();
        if let Ok(mut u) = self.shared.units.lock() {
            *u = units;
        }
        self.instances.publish();
    }

    /// Before a question: every instance is told what changed on disk since the last look (06.128); a unit's servers
    /// start again when its environment changed, every one when what changed cannot be known.
    fn look(&mut self) {
        self.looked = Some(Instant::now());
        let changes = self.disk.look().unwrap_or_else(|e| {
            self.log.line(&format!("what changed on disk is not known yet: {e}"));
            Some(Vec::new())
        });
        let configs = || self.units.values().chain(self.clients.values());
        let installed = self.disk.installed(configs().flat_map(|c| &c.packages));
        let paths = || changes.iter().flatten().filter_map(|c| c.path.strip_prefix(&self.shared.root).ok());
        let again = |c: &&TypesConfig| {
            changes.is_none()
                || c.packages.iter().any(|folder| installed.contains(folder))
                || paths().any(|p| c.environment.is_match(&p.to_string_lossy()))
        };
        let reset: BTreeSet<&Fingerprint> =
            configs().filter(again).flat_map(|c| c.servers.values().map(|l| &l.key)).collect();
        let changes: Arc<[_]> = changes.iter().flatten().cloned().collect();
        self.instances.tell(|key| match () {
            () if reset.contains(key) => Some(Job::Reset),
            () if changes.is_empty() => None,
            () => Some(Job::Changed(changes.clone())),
        });
    }
}
