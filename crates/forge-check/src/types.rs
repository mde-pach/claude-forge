//! Whether a run has types, and their answers (04.27, 04.28, 06.126): the one owner of a run's type-service
//! questions. A run only asks: `forge check` and the Stop hook start the unit's service before the run (06.126);
//! after an edit it is only queried. Each unit's service is looked up once per run (its socket answers `ping` or it
//! does not), and every question waits at most the time the run's budget has left.

use std::path::Path;
use std::time::Duration;

use forge_core::world::World;
use forge_sdk::types::{Match, Verdict};
use forge_services::policy::WAITS;
use forge_services::types::client::{TypesClient, TypesError};
use forge_services::types::running::Running;

/// A run's type services, by unit.
pub(crate) struct RunTypes {
    running: Running,
}

impl RunTypes {
    /// The type services of the repository at `root`, none looked up yet.
    pub(crate) fn new(world: &World, root: &Path) -> RunTypes {
        RunTypes { running: Running::new(world, root) }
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
        let socket = self.running.socket(unit)?;
        let mut waits = WAITS;
        waits.question = waits.question.min(left);
        waits.ping = waits.ping.min(left);
        TypesClient::new(&socket, unit, waits).types(lang, matches, left)
    }
}
