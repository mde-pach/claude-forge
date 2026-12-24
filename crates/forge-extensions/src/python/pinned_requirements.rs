//! `pinned-requirements` (pack `python/pip`): an entry a change adds to a requirements file pins an exact version
//! where the file does: its base copy pins every entry, or the change created it. A file that writes ranges or
//! bare names keeps its own convention, and the whole project has no change to hold to one. The code compares
//! with the base itself, so its candidates are taken as they are.

use forge_sdk::action::{ActionResponse, Attribution, Change};
use forge_sdk::version::{Requirement, requirements_lines};

use crate::support::{Answer, Call};

pub(crate) fn check(call: &Call<'_>, change: &Change) -> Answer {
    let mut found = Vec::new();
    for f in call.files() {
        let base = call.before(f)?;
        if base.as_deref().is_some_and(|b| requirements_lines(b).iter().any(unpinned)) {
            continue;
        }
        let why =
            if base.is_some() { "as the file's other entries are" } else { "so every install gets the same version" };
        for (n, line) in call.added_lines(change, f)? {
            let Some(r) = Requirement::of_line(&line).filter(unpinned) else {
                continue;
            };
            let name = format!("{}{}", r.name, r.extras);
            found.push(call.at_line(
                f,
                n,
                format!("`{name}{}` has no exact version: pin it (`{name}==<version>`), {why}.", r.specifier),
            ));
        }
    }
    Ok(ActionResponse::ran(found, Attribution::SelfAttributed))
}

/// Whether an entry has no exact version: a bare name or a range (`requests`, `django>=5.0`), not one that names its
/// source.
fn unpinned(r: &Requirement) -> bool {
    !r.is_direct() && !r.is_pinned()
}
