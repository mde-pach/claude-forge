//! Small packs chapter 03's tests share: facts, an ecosystem with dependencies and locks, a language.

use forge_tests::{Pack, Project, Value, json};

use crate::s02_packs::support::marker_rule;

/// A pack `id` whose `when` is `condition`, holding the rule `marker` (`MARK` in `.txt` files).
pub(crate) fn marked_when(id: &str, condition: Value) -> Pack {
    Pack::new(id).when(condition).rule("marker", marker_rule())
}

/// The marker rule with a rule-level `when` (a run-time site).
pub(crate) fn marker_when(condition: Value) -> Value {
    let mut rule = marker_rule();
    rule["when"] = condition;
    rule
}

/// A pack declaring two facts: `acme.mode`, a machine fact (`on` where `ACME_MODE` is set, else `off`), and
/// `acme.kind`, a repo fact (`a` where `a.flag` exists, else `b` where `b.flag` does, else `none`).
pub(crate) fn facts_pack() -> Pack {
    Pack::new("facts").ecosystem(json!({
        "facts": {
            "acme.mode": {"description": "Whether ACME_MODE is set on this machine.", "otherwise": "off"},
            "acme.kind": {"description": "Which flag file the unit holds.", "otherwise": "none"},
        },
        "signals": {
            "acme.mode": [{"rank": 10, "value": "on", "when": {"env": {"var": "ACME_MODE"}}}],
            "acme.kind": [
                {"rank": 10, "value": "a", "when": {"files": ["a.flag"]}},
                {"rank": 20, "value": "b", "when": {"files": ["b.flag"]}},
            ],
        },
    }))
}

/// Writes, as a child of the bundled `python` pack (02.8, so it may name python's code: `requirements`, `pep503`,
/// `toml-packages`), a never-active pack whose `ecosystem.yaml` (read anyway, 02.39) declares the ecosystem
/// `acmedeps`: dependencies in `deps.toml` (`deps = [...]`, rank 10, strict) and `extra.toml` (rank 20), locks
/// `deps.lock` (rank 10) and `other.lock` (rank 20) of `[[package]]` tables, and a unit per directory holding
/// `deps.toml`. `extra` is merged over the ecosystem file (`libraries`, `publish`, ...).
pub(crate) fn deps_ecosystem(p: &Project, extra: Value) {
    let mut eco = json!({
        "ecosystems": {"acmedeps": {"description": "Test packages.", "names": "pep503"}},
        "dependencies": [
            {"rank": 10, "name": "acme-deps", "ecosystem": "acmedeps", "files": "deps.toml", "format": "toml",
             "strict": true, "read": [{"key": "deps", "form": "requirements"}]},
            {"rank": 20, "name": "acme-extra", "ecosystem": "acmedeps", "files": "extra.toml", "format": "toml",
             "read": [{"key": "deps", "form": "requirements"}]},
        ],
        "locks": [
            {"rank": 10, "ecosystem": "acmedeps", "lock": "deps.lock", "reader": "toml-packages"},
            {"rank": 20, "ecosystem": "acmedeps", "lock": "other.lock", "reader": "toml-packages"},
        ],
        "workspaces": {"packages": ["deps.toml"]},
    });
    if let (Value::Object(base), Value::Object(more)) = (&mut eco, extra) {
        base.extend(more);
    }
    Pack::new("acmedeps")
        .when(json!({"files": ["never.flag"]}))
        .ecosystem(eco)
        .write_into(&p.path(".forge/packs/python"));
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
