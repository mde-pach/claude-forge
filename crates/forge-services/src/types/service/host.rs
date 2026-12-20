//! The repository's type service (06.124): it prepares the units a request names, runs one instance of each server
//! per folder on a thread of its own, shared by the units that run it alike, and hands each question to its unit's
//! instance. It stops when asked, when the last session leaves, when idle, or when its repository or socket is gone.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::Scope;
use std::time::Instant;

use forge_core::world::World;
use forge_sdk::Ports;
use forge_sdk::tools::Tools;
use serde_json::json;

use super::connections::{HostJob, InstanceState, Shared, UnitView, accept};
use super::relay::Relays;
use super::{Job, Service, ServiceWorld};
use crate::error::ServiceError;
use crate::policy::{Supervision, Waits};
use crate::server::{Fingerprint, Log, Place};
use crate::socket::Bound;
use crate::start::save_ended;
use crate::types::config::TypesConfig;
use crate::types::{Failure, Request, Response};

/// The units the host asked for, prepared: each unit's configuration, or why it could not be.
pub type Prepared = BTreeMap<String, Result<TypesConfig, String>>;

/// What the host needs from the World.
#[derive(Clone, Copy)]
pub struct HostWorld<'a> {
    /// The World.
    pub world: &'a World,
    /// The declared tools' operations pack code runs through.
    pub tools: &'a (dyn Tools + Sync),
    /// The supervision table.
    pub supervision: &'a Supervision,
    /// The waits.
    pub waits: &'a Waits,
}

/// The type service's own fingerprint (06.121): Forge's version and the repository.
pub fn fingerprint(root: &Path) -> Fingerprint {
    Fingerprint::of(&json!({"types": root}))
}

/// Serves the repository at `root` on `place`'s socket until it stops. `prepare` prepares the units it is given and
/// every unit whose rules need the service, from the project as it is then. Fails when another service answers on
/// the socket (06.116).
pub fn serve(
    root: &Path,
    place: &Place,
    world: HostWorld<'_>,
    prepare: &mut dyn FnMut(&[String]) -> Result<Prepared, String>,
) -> Result<(), ServiceError> {
    let addr = place.socket.clone().ok_or_else(|| ServiceError::Unknown("the type service's socket".to_owned()))?;
    let (listener, bound) = Bound::bind(&addr)?;
    let mut log = Log::open(&place.log);
    log.line(&format!("serving {} on {}", root.display(), addr.display()));
    let shared = Arc::new(Shared {
        pid: std::process::id(),
        root: root.to_path_buf(),
        fingerprint: fingerprint(root),
        units: Mutex::default(),
        instances: Mutex::default(),
        sessions: Mutex::default(),
        last: Mutex::new(Instant::now()),
        clients: AtomicUsize::new(0),
        stopping: AtomicBool::new(false),
    });
    let (jobs, rx) = mpsc::channel::<HostJob>();
    {
        let shared = shared.clone();
        std::thread::spawn(move || accept(&listener, &shared, &jobs));
    }
    std::thread::scope(|scope| {
        let mut host = Host {
            scope,
            shared: shared.clone(),
            world,
            prepare,
            units: BTreeMap::new(),
            instances: BTreeMap::new(),
            relayed: BTreeMap::new(),
            log,
            log_path: place.log.clone(),
        };
        host.run(&rx, &bound);
        shared.stopping.store(true, Ordering::SeqCst);
        host.stop_all();
        host.log.line("stopped");
    });
    bound.release();
    save_ended(&world.world.home, place, &shared.fingerprint, &world.world.clock, world.supervision);
    Ok(())
}

/// A running instance: where its jobs go, and what it says.
struct Instance {
    jobs: Sender<Job>,
    state: Arc<InstanceState>,
}

struct Host<'scope, 'env, 'p> {
    scope: &'scope Scope<'scope, 'env>,
    shared: Arc<Shared>,
    world: HostWorld<'env>,
    prepare: &'p mut dyn FnMut(&[String]) -> Result<Prepared, String>,
    units: Prepared,
    instances: BTreeMap<Fingerprint, Instance>,
    /// Each relayed client's instance (06.133).
    relayed: BTreeMap<u64, Fingerprint>,
    log: Log,
    log_path: PathBuf,
}

impl<'scope, 'env> Host<'scope, 'env, '_> {
    /// Runs until the service ends.
    fn run(&mut self, rx: &Receiver<HostJob>, bound: &Bound) {
        let mut checked = Instant::now();
        loop {
            let go_on = match rx.recv_timeout(self.world.supervision.orphan_check) {
                Ok(job) => self.on_job(job),
                Err(RecvTimeoutError::Timeout) => true,
                Err(RecvTimeoutError::Disconnected) => false,
            };
            if !go_on || !self.check(&mut checked, bound) {
                return;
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
        let kept = bound.kept(&self.shared.root, checked, supervision.orphan_check);
        if !kept {
            self.log.line("the repository or the socket is gone: stopping");
        }
        kept
    }

    /// Handles one job; `false` when the service ends.
    fn on_job(&mut self, job: HostJob) -> bool {
        match job {
            HostJob::LastSessionLeft => {
                self.log.line("the last session left");
                false
            }
            HostJob::Ask(_, Request::Stop, tx, _) => {
                self.log.line("asked to stop");
                self.shared.stopping.store(true, Ordering::SeqCst);
                self.stop_all();
                let _ = tx.send(Response { stopping: true, ..Response::default() });
                false
            }
            HostJob::Ask(unit, req, tx, gone) => {
                let unit = unit.unwrap_or_default();
                if let Some(r) = self.route(&unit, req, &tx, gone) {
                    let _ = tx.send(r);
                }
                true
            }
            HostJob::RelayOpen(client, unit, language, out, tx) => {
                let unit = unit.unwrap_or_default();
                self.load(&unit, None);
                let slot = self.config(&unit).ok().and_then(|c| c.languages.get(c.relays.get(&language)?));
                match slot.and_then(|l| Some((l.key.clone(), self.instances.get(&l.key)?))) {
                    Some((key, instance)) => {
                        if instance.jobs.send(Job::RelayOpen(client, language, out, tx)).is_ok() {
                            self.relayed.insert(client, key);
                        }
                    }
                    None => {
                        let why = format!("no server serves {language} here");
                        let _ = tx.send(Response::failed(Failure::UnknownLanguage, why));
                    }
                }
                true
            }
            HostJob::Relay(client, msg) => {
                if let Some(instance) = self.relayed.get(&client).and_then(|k| self.instances.get(k)) {
                    let _ = instance.jobs.send(Job::Relay(client, msg));
                }
                true
            }
            HostJob::RelayGone(client) => {
                if let Some(instance) = self.relayed.remove(&client).and_then(|k| self.instances.get(&k)) {
                    let _ = instance.jobs.send(Job::RelayGone(client));
                }
                true
            }
        }
    }

    /// Hands `req` for `unit` to the instance it is for, which answers on `tx`; or the answer, when the host gives
    /// it itself.
    fn route(&mut self, unit: &str, req: Request, tx: &Sender<Response>, gone: Arc<AtomicBool>) -> Option<Response> {
        let slot = match &req {
            Request::Load { fingerprint } => {
                self.load(unit, fingerprint.as_ref());
                return Some(Response { status: self.shared.status(Some(unit)), ..Response::default() });
            }
            Request::Changed { paths } => {
                self.changed(paths);
                return Some(Response::default());
            }
            Request::Restart => {
                self.load(unit, None);
                for key in self.keys(unit) {
                    self.send(&key, Job::Ask(Request::Restart, mpsc::channel().0, gone.clone()));
                }
                return Some(Response::default());
            }
            Request::Types { lang, .. } | Request::Diagnostics { lang, .. } => lang.clone(),
            Request::Served { slot, .. } => slot.clone(),
            Request::Ping
            | Request::Register { .. }
            | Request::Unregister { .. }
            | Request::Stop
            | Request::Relay { .. } => {
                return Some(Response::default());
            }
        };
        self.load(unit, None);
        let key = match self.config(unit) {
            Err(why) => return Some(Response::failed(Failure::Failed, why)),
            Ok(config) => match config.languages.get(&slot) {
                Some(language) => language.key.clone(),
                None if matches!(req, Request::Served { .. }) => {
                    return Some(Response::failed(Failure::Failed, format!("the type service has no {slot} server")));
                }
                None => {
                    let why = format!("the type service has no {slot} language");
                    return Some(Response::failed(Failure::UnknownLanguage, why));
                }
            },
        };
        if self.send(&key, Job::Ask(req, tx.clone(), gone)) {
            None
        } else {
            Some(Response::failed(Failure::Failed, format!("the {slot} server of {} stopped", self.label(unit))))
        }
    }

    fn label(&self, unit: &str) -> String {
        if unit.is_empty() { "the repository".to_owned() } else { unit.to_owned() }
    }

    /// The configuration of `unit`, or why it has none.
    fn config(&self, unit: &str) -> Result<&TypesConfig, String> {
        match self.units.get(unit) {
            Some(Ok(c)) => Ok(c),
            Some(Err(why)) => Err(why.clone()),
            None => Err(format!("{} is not prepared", self.label(unit))),
        }
    }

    /// The instances `unit` uses.
    fn keys(&self, unit: &str) -> BTreeSet<Fingerprint> {
        self.config(unit).map(|c| c.languages.values().map(|l| l.key.clone()).collect()).unwrap_or_default()
    }

    /// Hands `job` to the instance `key`; `false` when it is gone.
    fn send(&self, key: &Fingerprint, job: Job) -> bool {
        self.instances.get(key).is_some_and(|i| i.jobs.send(job).is_ok())
    }

    /// Prepares the units again when `unit` is not prepared, or was with another fingerprint than `wanted` (06.124):
    /// the instances no unit uses any more stop, and those a unit uses now start.
    fn load(&mut self, unit: &str, wanted: Option<&Fingerprint>) {
        let stale = match self.units.get(unit) {
            None => true,
            Some(Ok(c)) => wanted.is_some_and(|w| *w != c.fingerprint),
            Some(Err(_)) => wanted.is_some(),
        };
        if !stale {
            return;
        }
        let mut asked: Vec<String> = self.units.keys().cloned().collect();
        if !asked.iter().any(|u| u == unit) {
            asked.push(unit.to_owned());
        }
        let t = Instant::now();
        match (self.prepare)(&asked) {
            Ok(mut units) => {
                units
                    .entry(unit.to_owned())
                    .or_insert_with(|| Err(format!("{} has no type service", self.label(unit))));
                self.units = units;
            }
            Err(why) => {
                self.log.line(&format!("could not prepare {}: {why}", self.label(unit)));
                self.units.insert(unit.to_owned(), Err(why));
            }
        }
        self.log.line(&format!("prepared {} units in {} ms", self.units.len(), t.elapsed().as_millis()));
        self.sync();
    }

    /// Starts the instances the units use and none runs, stops those no unit uses, and publishes the units.
    fn sync(&mut self) {
        let mut wanted: BTreeMap<Fingerprint, (TypesConfig, bool)> = BTreeMap::new();
        for config in self.units.values().filter_map(|c| c.as_ref().ok()) {
            for (slot, language) in &config.languages {
                let entry = wanted.entry(language.key.clone());
                match entry {
                    std::collections::btree_map::Entry::Occupied(mut e) => e.get_mut().1 &= language.lazy,
                    std::collections::btree_map::Entry::Vacant(e) => {
                        if let Some(instance) = config.instance(slot) {
                            e.insert((instance, language.lazy));
                        }
                    }
                }
            }
        }
        let gone: Vec<Fingerprint> = self.instances.keys().filter(|k| !wanted.contains_key(*k)).cloned().collect();
        for key in gone {
            self.instances.remove(&key);
            self.relayed.retain(|_, k| *k != key);
        }
        for (key, (mut config, lazy)) in wanted {
            if self.instances.contains_key(&key) {
                continue;
            }
            if let Some(language) = config.languages.values_mut().next() {
                language.lazy = lazy;
            }
            let instance = self.spawn(config);
            self.instances.insert(key, instance);
        }
        let units: BTreeMap<String, UnitView> = self
            .units
            .iter()
            .filter_map(|(unit, c)| {
                let c = c.as_ref().ok()?;
                let keys = c.languages.values().map(|l| &l.key);
                let instances = keys.filter_map(|k| Some(self.instances.get(k)?.state.clone())).collect();
                Some((unit.clone(), UnitView { fingerprint: c.fingerprint.clone(), instances }))
            })
            .collect();
        if let Ok(mut u) = self.shared.units.lock() {
            *u = units;
        }
        if let Ok(mut i) = self.shared.instances.lock() {
            *i = self.instances.values().map(|i| i.state.clone()).collect();
        }
    }

    /// Starts an instance on a thread of its own.
    fn spawn(&mut self, config: TypesConfig) -> Instance {
        let (jobs, rx) = mpsc::channel::<Job>();
        let state = Arc::new(InstanceState { folder: config.folder.clone(), ..InstanceState::default() });
        let label = config.languages.keys().next().cloned().unwrap_or_default();
        self.log.line(&format!("instance {label} on {}/", config.folder));
        let (world, shared, st, log_path) = (self.world, self.shared.clone(), state.clone(), self.log_path.clone());
        self.scope.spawn(move || {
            let ports = Ports::of(world.world, world.tools);
            let world =
                ServiceWorld { ports, clock: &world.world.clock, supervision: world.supervision, waits: world.waits };
            let mut service = Service {
                config,
                shared,
                state: st,
                world,
                slots: BTreeMap::new(),
                preload: VecDeque::new(),
                relays: Relays::default(),
                log: Log::open(&log_path),
                log_path,
            };
            service.run(&rx);
            service.stop_all();
        });
        Instance { jobs, state }
    }

    /// Files changed (06.128): a unit's `type_environment` file restarts that unit's servers; a source file is
    /// re-sent to every instance.
    fn changed(&mut self, paths: &[String]) {
        let mut reset: BTreeSet<Fingerprint> = BTreeSet::new();
        for config in self.units.values().filter_map(|c| c.as_ref().ok()) {
            if paths.iter().any(|p| config.environment.is_match(p)) {
                reset.extend(config.languages.values().map(|l| l.key.clone()));
            }
        }
        for (key, instance) in &self.instances {
            let job = if reset.contains(key) {
                Job::Reset
            } else {
                Job::Ask(Request::Changed { paths: paths.to_vec() }, mpsc::channel().0, Arc::default())
            };
            let _ = instance.jobs.send(job);
        }
    }

    /// Stops every instance and waits for their servers to exit.
    fn stop_all(&mut self) {
        let answers: Vec<_> = self
            .instances
            .values()
            .filter_map(|i| {
                let (tx, rx) = mpsc::channel();
                i.jobs.send(Job::Ask(Request::Stop, tx, Arc::default())).ok().map(|()| rx)
            })
            .collect();
        for rx in answers {
            let _ = rx.recv();
        }
        self.instances.clear();
        self.relayed.clear();
        if let Ok(mut i) = self.shared.instances.lock() {
            i.clear();
        }
    }
}
