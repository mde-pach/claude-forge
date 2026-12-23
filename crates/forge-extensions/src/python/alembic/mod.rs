//! The `python/sqlalchemy/alembic` pack's extensions, and the revision files they share: which revisions a run
//! examines, and their `revision` and `down_revision`.

pub(crate) mod fk_index;
pub(crate) mod squawk;

use std::collections::{BTreeMap, BTreeSet};

use crate::support::pyast::{self, N, assign, body, elements, ident, string};
use crate::support::{Call, ExtError};

/// The role of Alembic's revision files.
const MIGRATIONS: &str = "alembic-migrations";

/// What a revision file says it is.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Revision {
    /// Its own id (`revision = "0002"`).
    id: String,
    /// The revisions it follows (`down_revision`): none for the first, several for a merge.
    down: Vec<String>,
}

/// The revision a file's module is; `None` for one that names none, or does not parse.
fn revision_of(text: &str) -> Option<Revision> {
    let module = pyast::parse(text)?;
    let root = module.root();
    let value = |name: &str| {
        let named = |t: &N| ident(t).as_deref() == Some(name);
        body(&root).iter().rev().find_map(|st| assign(st).filter(|a| a.targets.iter().any(named))?.value)
    };
    let ids = |v: N| match elements(&v) {
        Some(items) => items.iter().filter_map(string).collect(),
        None => string(&v).into_iter().collect(),
    };
    Some(Revision { id: string(&value("revision")?)?, down: value("down_revision").map(ids).unwrap_or_default() })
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
        if let Some(revision) = call.read(f)?.as_deref().and_then(revision_of) {
            ids.insert(f.clone(), revision.id);
            down.extend(revision.down);
        }
    }
    Ok(ids.into_iter().filter(|(_, id)| !down.contains(id)).map(|(f, _)| f).collect())
}
