//! `keys` enforcements (04.49–04.55, 04.128): configuration files read by format, values asserted at key paths.

use forge_packs::model::items::Keys;

use super::{Done, Exec, Job};
use crate::outcome::Skip;

/// Runs a `keys` enforcement.
pub(crate) fn run(_exec: &Exec<'_>, _job: &Job<'_>, _keys: &Keys) -> Done {
    Done::skipped(Skip::ByAction("`keys` enforcements are not run by this Forge yet".to_owned()))
}
