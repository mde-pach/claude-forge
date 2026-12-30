//! What the service's connections, host and instances share: its sessions, its units and instances as they are, and
//! whether it stops.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::server::Fingerprint;
use crate::types::Status;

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
    /// The requests read and not answered yet.
    pub(super) answering: AtomicUsize,
    pub(super) stopping: AtomicBool,
}

impl Shared {
    pub(super) fn touch(&self) {
        if let Ok(mut l) = self.last.lock() {
            *l = Instant::now();
        }
    }

    /// Waits until every request read is answered, `within` at most: the process ends with the service, and its
    /// connections' threads with it.
    pub(super) fn answered(&self, within: Duration) {
        let until = Instant::now() + within;
        while self.answering.load(Ordering::SeqCst) > 0 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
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
