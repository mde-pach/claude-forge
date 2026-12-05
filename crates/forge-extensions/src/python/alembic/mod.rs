//! The `python/sqlalchemy/alembic` pack's extensions, and the revision files they share: which revisions a run
//! examines, and their `revision` and `down_revision`.

mod fk_index;
mod squawk;

use std::collections::{BTreeMap, BTreeSet};

use forge_sdk::Registry;

use crate::support::{Call, ExtError, regex};

/// The role of Alembic's revision files.
const MIGRATIONS: &str = "alembic-migrations";

/// Registers the `python/sqlalchemy/alembic` pack's extensions.
pub(super) fn register(r: &mut Registry) {
    fk_index::register(r);
    squawk::register(r);
}

/// The quoted ids of a line's value (`["a", "b"]`, `"a"`).
fn quoted_ids(s: &str) -> Vec<String> {
    regex!(r#"["']([^"']+)["']"#).captures_iter(s).map(|c| c[1].to_owned()).collect()
}

/// A revision file's own id (`revision = "0002"`).
fn revision_of(text: &str) -> Option<String> {
    text.lines().find_map(|l| regex!(r#"^revision[^=]*=[ \t]*['"]([^'"]*)['"]"#).captures(l).map(|c| c[1].to_owned()))
}

/// The value of a revision file's `down_revision` as written (`""` without one).
fn down_revision_of(text: &str) -> String {
    text.lines()
        .find_map(|l| regex!(r"^down_revision[^=]*=[ \t]*(.*)$").captures(l).map(|c| c[1].to_owned()))
        .unwrap_or_default()
}

/// The revision files to examine: the run's revision files, else the head revisions' (no file names them as a
/// `down_revision`), so revisions written before a rule was adopted do not fail the whole project's run.
fn targets(call: &Call<'_>) -> Result<Vec<String>, ExtError> {
    let revisions = call.role(MIGRATIONS)?;
    let own: Vec<String> =
        call.files().iter().filter(|f| f.ends_with(".py") && revisions.contains(f)).cloned().collect();
    if !own.is_empty() {
        return Ok(own);
    }
    heads(call, revisions)
}

/// The files of the head revisions among `revisions`.
fn heads(call: &Call<'_>, revisions: &[String]) -> Result<Vec<String>, ExtError> {
    let mut ids: BTreeMap<String, String> = BTreeMap::new();
    let mut down: BTreeSet<String> = BTreeSet::new();
    for f in revisions.iter().filter(|f| f.ends_with(".py")) {
        let Some(t) = call.read(f)? else { continue };
        if let Some(id) = revision_of(&t) {
            ids.insert(f.clone(), id);
        }
        down.extend(quoted_ids(&down_revision_of(&t)));
    }
    Ok(ids.into_iter().filter(|(_, id)| !down.contains(id)).map(|(f, _)| f).collect())
}
