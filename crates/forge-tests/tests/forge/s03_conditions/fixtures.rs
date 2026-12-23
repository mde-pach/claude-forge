//! Small packs chapter 03's tests share: facts, an ecosystem with dependencies and locks, a language.

use forge_tests::{Pack, Project, Value, json};

use forge_tests::fixtures::*;

/// The marker rule with a rule-level `when` (a run-time site).
pub(crate) fn marker_when(condition: Value) -> Value {
    let mut rule = marker_rule();
    rule["when"] = condition;
    rule
}

/// A `deps.toml` declaring `requirements`.
pub(crate) fn deps_toml(requirements: &[&str]) -> String {
    let items: Vec<String> = requirements.iter().map(|r| format!("{r:?}")).collect();
    format!("deps = [{}]\n", items.join(", "))
}

/// A lock of `[[package]]` tables.
pub(crate) fn lock(packages: &[(&str, &str)]) -> String {
    packages
        .iter()
        .map(|(name, version)| format!("[[package]]\nname = \"{name}\"\nversion = \"{version}\"\n\n"))
        .collect()
}

/// A marker pack active where `name` is an `acmedeps` dependency in `range`.
pub(crate) fn needs_dep(id: &str, name: &str, range: &str) -> Pack {
    marked_when(id, json!({"dep": {"ecosystem": "acmedeps", "name": name, "version": range}}))
}

/// Whether the marker pack `id` finds its `MARK` line: it is active at the root.
#[track_caller]
pub(crate) fn active_at_root(p: &Project, id: &str) -> bool {
    !p.check().findings_of(&format!("{id}/marker")).is_empty()
}
