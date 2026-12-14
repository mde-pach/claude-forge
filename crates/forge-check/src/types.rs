//! Whether a run has types, and their answers (04.27, 04.28, 06.126): the one owner of a run's type-service
//! questions. A run only asks: `forge check` and the Stop hook start the unit's service before the run (06.126);
//! after an edit it is only queried. Each unit's service is looked up once per run (its socket answers `ping` or it
//! does not), and every question waits at most the time the run's budget has left.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use forge_core::world::World;
use forge_sdk::types::{Asked, Match, ServedFile, Verdict};
use forge_services::policy::WAITS;
use forge_services::server::{Place, ServerName};
use forge_services::types::client::{TypesClient, TypesError};

/// A run's type services, by unit.
pub(crate) struct RunTypes<'a> {
    world: &'a World,
    root: &'a Path,
    /// Each unit's service, once looked up: where it answers, or why there is none.
    units: Mutex<BTreeMap<String, Result<std::path::PathBuf, TypesError>>>,
    /// Whether served operations are asked to the services (06.155).
    serves: bool,
}

impl<'a> RunTypes<'a> {
    /// The type services of the repository at `root`, none looked up yet; `serves`: whether served operations are
    /// asked to them.
    pub(crate) fn new(world: &'a World, root: &'a Path, serves: bool) -> RunTypes<'a> {
        RunTypes { world, root, units: Mutex::new(BTreeMap::new()), serves }
    }

    /// The verdict of each of `matches` (in language `lang`) from the type service of the unit at `unit`, asked
    /// within `left`.
    pub(crate) fn verdicts(
        &self,
        unit: &str,
        lang: &str,
        matches: &[Match],
        left: Duration,
    ) -> Result<Vec<Verdict>, TypesError> {
        let socket = self.socket(unit)?;
        let mut waits = WAITS;
        waits.question = waits.question.min(left);
        waits.ping = waits.ping.min(left);
        TypesClient::new(&socket, unit, waits).types(lang, matches, left)
    }

    /// Every file's diagnostics from the server `by` of `lang` in the unit's running service, `overlay`'s files read as
    /// their texts (06.155, 06.156), asked within `left`.
    pub(crate) fn served(
        &self,
        unit: &str,
        (slot, by): (&str, &str),
        asked: Asked,
        left: Duration,
    ) -> Result<Vec<ServedFile>, TypesError> {
        if !self.serves {
            return Err(TypesError::NotRunning("served operations run their command lines".to_owned()));
        }
        let socket = self.socket(unit)?;
        let mut waits = WAITS;
        waits.question = waits.question.min(left);
        waits.ping = waits.ping.min(left);
        TypesClient::new(&socket, unit, waits).served(slot, by, asked)
    }

    /// Whether the running service has the unit prepared, to answer its served operations.
    pub(crate) fn serving(&self, unit: &str) -> bool {
        self.serves && self.socket(unit).is_ok()
    }

    /// The socket of the running service with the unit prepared; looked up once per run.
    fn socket(&self, unit: &str) -> Result<std::path::PathBuf, TypesError> {
        let mut units = self.units.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        units.entry(unit.to_owned()).or_insert_with(|| self.look_up(unit)).clone()
    }

    fn look_up(&self, unit: &str) -> Result<std::path::PathBuf, TypesError> {
        let place = Place::of(&self.world.home, self.root, &ServerName::Types, &self.world.env.tmpdir())
            .map_err(|e| TypesError::NotRunning(e.to_string()))?;
        let socket = place.socket.ok_or_else(|| TypesError::NotRunning("no socket".to_owned()))?;
        let status = TypesClient::new(&socket, unit, WAITS).ping()?;
        if status.fingerprint == forge_services::server::Fingerprint::default() {
            return Err(TypesError::NotRunning(format!("{unit} is not prepared")));
        }
        Ok(socket)
    }
}
