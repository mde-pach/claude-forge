//! Requirements files keep their pinning convention.

use std::collections::BTreeMap;

use forge_core::Report;

use crate::support::data::Run;
use crate::support::util::re;

/// `forge_pinned_requirements`: an entry a change adds to a requirements file pins an exact
/// version where the file does: its base copy pins every entry, or the change created it (an
/// added entry: a line the base copy does not have). A
/// file that writes ranges or bare names keeps its own convention, and the whole project
/// (`--all`) has no change to hold to one.
pub fn pinned_requirements(run: &Run<'_>, _args: &[String]) -> Report {
    run.check.mark_attributed();
    let mut r = Report::default();
    if run.all() {
        return r;
    }
    for f in run.files() {
        let base = run.base(f);
        if base
            .as_deref()
            .is_some_and(|b| forge_ecosystems::python::requirements_pinned(b) == Some(false))
        {
            continue;
        }
        // the entries the change added: lines its base copy does not have (as many times)
        let mut before: BTreeMap<&str, usize> = BTreeMap::new();
        for l in base.as_deref().unwrap_or("").lines() {
            *before.entry(l.trim()).or_default() += 1;
        }
        let text = run.read(f).unwrap_or_default();
        for (i, line) in text.lines().enumerate() {
            let n = u32::try_from(i + 1).unwrap_or(u32::MAX);
            if let Some(k) = before.get_mut(line.trim()).filter(|k| **k > 0) {
                *k -= 1;
                continue;
            }
            if !forge_ecosystems::python::unpinned_requirement(line) {
                continue;
            }
            let entry = line.split(" #").next().unwrap_or(line).trim();
            let name = re(r"^[A-Za-z0-9][A-Za-z0-9._-]*(\[[^\]]*\])?")
                .find(entry)
                .map_or(entry, |m| m.as_str());
            let why = if base.is_some() {
                "as the file's other entries are"
            } else {
                "so every install gets the same version"
            };
            r.findings.push(run.at(
                f,
                Some(n),
                format!("`{entry}` has no exact version: pin it (`{name}==<version>`), {why}."),
            ));
        }
    }
    r
}
