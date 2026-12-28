//! The repository's running type service as the served port every tool run and every code question reaches
//! (06.155, 04.27): each unit's place in it looked up once (its socket answers `ping` with the unit loaded, or it
//! does not), then asked. Never started here: whoever needs it started it first (06.126).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use forge_core::ids::ToolId;
use forge_sdk::types::{Asked, Match, ServedFile, Verdict};
use forge_tools::served::{NoAnswer, Servers};

use super::client::{TypesClient, TypesError};
use crate::error::CallError;
use crate::policy::WAITS;
use crate::server::{Fingerprint, Place};

/// The running type service of one repository.
#[derive(Debug)]
pub struct Running {
    root: PathBuf,
    socket: PathBuf,
    /// Each unit, once looked up: whether the service has it loaded. Kept for the run, so that every rule of a run
    /// gets one answer for a unit.
    units: Mutex<BTreeMap<String, Result<(), TypesError>>>,
}

impl Running {
    /// The type service at `place`, no unit looked up yet.
    pub fn new(place: Place) -> Running {
        Running { root: place.root, socket: place.socket, units: Mutex::new(BTreeMap::new()) }
    }

    /// Whether the service runs with the unit at `unit` loaded; looked up once.
    fn loaded(&self, unit: &str) -> Result<(), TypesError> {
        let mut units = self.units.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        units.entry(unit.to_owned()).or_insert_with(|| self.look_up(unit)).clone()
    }

    fn look_up(&self, unit: &str) -> Result<(), TypesError> {
        let status = TypesClient::new(&self.socket, unit, WAITS).ping()?;
        if status.fingerprint == Fingerprint::default() {
            return Err(CallError::NotRunning(format!("{unit} is not loaded")).into());
        }
        Ok(())
    }

    /// The unit's client, its every wait at most `within`.
    fn client(&self, unit: &str, within: Duration) -> Result<TypesClient, TypesError> {
        self.loaded(unit)?;
        let mut waits = WAITS;
        waits.question = waits.question.min(within);
        waits.ping = waits.ping.min(within);
        Ok(TypesClient::new(&self.socket, unit, waits))
    }
}

impl Servers for Running {
    fn root(&self) -> &Path {
        &self.root
    }

    fn served(&self, unit: &str, tool: &ToolId, asked: Asked, within: Duration) -> Option<Vec<ServedFile>> {
        self.client(unit, within).and_then(|c| c.served(tool, asked)).ok()
    }

    fn verdicts(
        &self,
        unit: &str,
        tool: &ToolId,
        matches: &[Match],
        within: Duration,
    ) -> Result<Vec<Verdict>, NoAnswer> {
        let answer = self.client(unit, within).and_then(|c| c.types(tool, matches, within));
        answer.map_err(|e| NoAnswer(e.to_string()))
    }
}
