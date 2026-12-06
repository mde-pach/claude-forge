//! `pinned-requirements` (pack `python/pip`): an entry a change adds to a requirements file pins an exact version
//! where the file does: its base copy pins every entry, or the change created it. A file that writes ranges or
//! bare names keeps its own convention, and the whole project has no change to hold to one. The code compares
//! with the base itself, so its candidates are taken as they are.


use forge_sdk::action::{ActionResponse, Attribution};
use forge_sdk::version::{Pinning, requirements_pinning, unpinned_requirement};
use forge_sdk::{Registry, kind};

use crate::support::{Answer, Call, regex, respond};

/// Registers `pinned-requirements`.
pub(super) fn register(r: &mut Registry) {
    r.add::<kind::Check>("pinned-requirements", |req, ports| respond(req, ports, check));
}

fn check(call: &Call<'_>) -> Answer {
    let mut found = Vec::new();
    if call.change().is_none() {
        return Ok(ActionResponse::ran(found, Attribution::SelfAttributed));
    }
    for f in call.files() {
        let base = call.before(f)?;
        if base.as_deref().is_some_and(|b| requirements_pinning(b) == Pinning::SomeUnpinned) {
            continue;
        }
        let why =
            if base.is_some() { "as the file's other entries are" } else { "so every install gets the same version" };
        for (n, line) in call.added_lines(f)? {
            let line = line.as_str();
            if !unpinned_requirement(line) {
                continue;
            }
            let entry = line.split(" #").next().unwrap_or(line).trim();
            let name = regex!(r"^[A-Za-z0-9][A-Za-z0-9._-]*(\[[^\]]*\])?").find(entry).map_or(entry, |m| m.as_str());
            found.push(call.at_line(
                f,
                n,
                format!("`{entry}` has no exact version: pin it (`{name}==<version>`), {why}."),
            ));
        }
    }
    Ok(ActionResponse::ran(found, Attribution::SelfAttributed))
}
