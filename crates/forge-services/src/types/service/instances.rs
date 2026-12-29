//! The instances the host runs, each on a thread of its own, and the LSP clients relayed to them (06.124, 06.133).

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::thread::Scope;

use serde_json::Value;

use super::connections::{InstanceState, Shared};
use super::host::HostWorld;
use super::relay::{Out, Relays};
use super::{Job, Service};
use crate::lifecycle::Supervisor;
use crate::server::{Fingerprint, Log};
use crate::types::config::Instanced;
use crate::types::{Request, Response};

/// A running instance: where its jobs go, what it says, and whether its server waits for a relayed client.
struct Instance {
    jobs: Sender<Job>,
    state: Arc<InstanceState>,
    lazy: bool,
}

pub(super) struct Instances<'scope, 'env> {
    scope: &'scope Scope<'scope, 'env>,
    shared: Arc<Shared>,
    world: HostWorld<'env>,
    log: Log,
    log_path: PathBuf,
    running: BTreeMap<Fingerprint, Instance>,
    /// Each relayed client's instance.
    relayed: BTreeMap<u64, Fingerprint>,
}

impl<'scope, 'env> Instances<'scope, 'env> {
    /// None yet; their threads run in `scope`.
    pub(super) fn new(
        scope: &'scope Scope<'scope, 'env>,
        shared: Arc<Shared>,
        world: HostWorld<'env>,
        log: &Path,
    ) -> Instances<'scope, 'env> {
        let (running, relayed) = (BTreeMap::new(), BTreeMap::new());
        Instances { scope, shared, world, log: Log::open(log), log_path: log.to_path_buf(), running, relayed }
    }

    pub(super) fn runs(&self, key: &Fingerprint) -> bool {
        self.running.contains_key(key)
    }

    /// What the instance `key` says.
    pub(super) fn state(&self, key: &Fingerprint) -> Option<Arc<InstanceState>> {
        Some(self.running.get(key)?.state.clone())
    }

    /// Hands `job` to the instance `key`; `false` when it is gone.
    pub(super) fn send(&self, key: &Fingerprint, job: Job) -> bool {
        self.running.get(key).is_some_and(|i| i.jobs.send(job).is_ok())
    }

    /// Hands each instance the job `job` gives for it.
    pub(super) fn tell(&self, job: impl Fn(&Fingerprint) -> Option<Job>) {
        for (key, instance) in &self.running {
            if let Some(job) = job(key) {
                let _ = instance.jobs.send(job);
            }
        }
    }

    /// Stops those that are not `wanted`.
    pub(super) fn keep(&mut self, wanted: impl Fn(&Fingerprint) -> bool) {
        self.running.retain(|key, _| wanted(key));
        self.relayed.retain(|_, key| self.running.contains_key(key));
    }

    /// Starts those of `wanted` that do not run, and the server of one that waits for a relayed client and is now wanted
    /// at once (06.125).
    pub(super) fn start(&mut self, wanted: BTreeMap<Fingerprint, Instanced>) {
        for (key, config) in wanted {
            if let Some(instance) = self.running.get_mut(&key) {
                if instance.lazy && !config.server.lazy && instance.jobs.send(Job::Start).is_ok() {
                    instance.lazy = false;
                }
                continue;
            }
            let instance = self.spawn(config);
            self.running.insert(key, instance);
        }
    }

    /// Starts an instance on a thread of its own.
    fn spawn(&mut self, config: Instanced) -> Instance {
        let (jobs, rx) = mpsc::channel::<Job>();
        let (tool, folder, lazy) = (config.server.tool.clone(), config.server.folder.clone(), config.server.lazy);
        self.log.line(&format!("instance {tool} on {folder}/"));
        let state = Arc::new(InstanceState { tool: tool.to_string(), folder, ..InstanceState::default() });
        let (world, shared, st, log_path) = (self.world, self.shared.clone(), state.clone(), self.log_path.clone());
        self.scope.spawn(move || {
            let mut service = Service {
                supervisor: Supervisor::new(config.server.label.clone()),
                server: None,
                config,
                shared,
                state: st,
                world,
                preload: VecDeque::new(),
                relays: Relays::default(),
                log: Log::open(&log_path),
                log_path,
            };
            service.run(&rx);
            service.end();
        });
        Instance { jobs, state, lazy }
    }

    /// Has the connections read the state of those that run.
    pub(super) fn publish(&self) {
        if let Ok(mut i) = self.shared.instances.lock() {
            *i = self.running.values().map(|i| i.state.clone()).collect();
        }
    }

    /// Relays `client` to the instance `key`, which answers on `tx`.
    pub(super) fn relay_open(&mut self, client: u64, key: Fingerprint, out: Out, tx: Sender<Response>) {
        if self.send(&key, Job::RelayOpen(client, out, tx)) {
            self.relayed.insert(client, key);
        }
    }

    /// Hands a message of `client` to its instance.
    pub(super) fn relay(&self, client: u64, msg: Value) {
        if let Some(key) = self.relayed.get(&client) {
            self.send(key, Job::Relay(client, msg));
        }
    }

    /// `client` left.
    pub(super) fn relay_gone(&mut self, client: u64) {
        if let Some(key) = self.relayed.remove(&client) {
            self.send(&key, Job::RelayGone(client));
        }
    }

    /// Stops every instance and waits for their servers to exit.
    pub(super) fn stop(&mut self) {
        let stopped = |i: &Instance| {
            let (tx, rx) = mpsc::channel();
            i.jobs.send(Job::Ask(Request::Stop, tx, Arc::default())).ok().map(|()| rx)
        };
        let answers: Vec<_> = self.running.values().filter_map(stopped).collect();
        for rx in answers {
            let _ = rx.recv();
        }
        self.running.clear();
        self.relayed.clear();
        self.publish();
    }
}
