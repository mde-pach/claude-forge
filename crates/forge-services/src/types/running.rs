//! The repository's running type service, as every tool run reaches it (06.155): each unit's place in it looked up
//! once (its socket answers `ping` with the unit prepared, or it does not), then asked. Never started here.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use forge_core::world::World;
use forge_sdk::types::{Asked, ServedFile, Servers};

use super::client::{TypesClient, TypesError};
use crate::policy::WAITS;
use crate::server::{Fingerprint, Place, ServerName};

/// The running type service of one repository.
#[derive(Debug)]
pub struct Running {
    root: PathBuf,
    /// Its socket, or why there is none.
    socket: Result<PathBuf, TypesError>,
    /// Each unit, once looked up: whether the service has it prepared.
    units: Mutex<BTreeMap<String, Result<PathBuf, TypesError>>>,
}

impl Running {
    /// The type service of the repository at `root`, no unit looked up yet.
    pub fn new(world: &World, root: &Path) -> Running {
        let socket = Place::of(&world.home, root, &ServerName::Types, &world.env.tmpdir())
            .map_err(|e| TypesError::NotRunning(e.to_string()))
            .and_then(|p| p.socket.ok_or_else(|| TypesError::NotRunning("no socket".to_owned())));
        Running { root: root.to_path_buf(), socket, units: Mutex::new(BTreeMap::new()) }
    }

    /// The socket of the running service with the unit at `unit` prepared; looked up once.
    pub fn socket(&self, unit: &str) -> Result<PathBuf, TypesError> {
        let mut units = self.units.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        units.entry(unit.to_owned()).or_insert_with(|| self.look_up(unit)).clone()
    }

    fn look_up(&self, unit: &str) -> Result<PathBuf, TypesError> {
        let socket = self.socket.clone()?;
        let status = TypesClient::new(&socket, unit, WAITS).ping()?;
        if status.fingerprint == Fingerprint::default() {
            return Err(TypesError::NotRunning(format!("{unit} is not prepared")));
        }
        Ok(socket)
    }
}

impl Servers for Running {
    fn root(&self) -> &Path {
        &self.root
    }

    fn serving(&self, unit: &str) -> bool {
        self.socket(unit).is_ok()
    }

    fn served(&self, unit: &str, (slot, by): (&str, &str), asked: Asked, within: Duration) -> Option<Vec<ServedFile>> {
        let socket = self.socket(unit).ok()?;
        let mut waits = WAITS;
        waits.question = waits.question.min(within);
        waits.ping = waits.ping.min(within);
        TypesClient::new(&socket, unit, waits).served(slot, by, asked).ok()
    }
}
