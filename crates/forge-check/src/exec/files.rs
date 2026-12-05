//! `files` enforcements (04.56–04.66): pairs, immutable files, forbidden files, related names.

use forge_packs::model::items::FilesCheck;

use super::{Done, Exec, Job};
use crate::outcome::Skip;

/// Runs a `files` enforcement.
pub(crate) fn run(_exec: &Exec<'_>, _job: &Job<'_>, _check: &FilesCheck) -> Done {
    Done::skipped(Skip::ByAction("`files` enforcements are not run by this Forge yet".to_owned()))
}
