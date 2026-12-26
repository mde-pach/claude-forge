//! The `python` pack's ecosystem code (`pypi`): versions and ranges as PEP 440, Poetry and Pipenv write them; the
//! Python that trove classifiers name; PEP 503 names; the modules installed distributions provide; and what a copy of a
//! project with its virtual environments linked needs.

mod environment;
mod imports;
mod installed;
mod modules;
mod probe;
mod reach;
mod types;

use forge_core::keypath::Segments;
use forge_core::pattern::{Fixed, fixed};
use forge_sdk::Registry;
use forge_sdk::ecosystem::{Allowed, Unwritable, WriteDepsInput, Written, WrittenFile};
use forge_sdk::kind;
use forge_sdk::version::{Requirement, Version, pep440_version, pep503, poetry_lowest, poetry_range};
use serde_json::Value;

/// Registers the python pack's code.
pub fn register(r: &mut Registry) {
    r.add::<kind::Form>("python-classifiers", python_classifiers)
        .add::<kind::Versions>("python", versions)
        .add::<kind::Names>("python", pep503)
        .add::<kind::Modules>("python", modules::holding)
        .add::<kind::Prepare>("python", environment::python_paths)
        .add::<kind::Probe>("python", probe::python_sysconfig)
        .add::<kind::TypeService>("ty", types::TY)
        .add::<kind::WriteDeps>("python", pyproject_deps);
}

/// Versions `python`: a PEP 440 specifier, or a Poetry or Pipenv constraint, which adds a version alone, `^`, `~` and
/// `*` to it.
fn versions(text: &str) -> Allowed {
    Allowed { version: poetry_lowest(text), range: poetry_range(text) }
}

/// Form `python-classifiers`: trove classifiers (a list, one per line, or the strings of a setup.py), as the dependency
/// `python` (06.158) from the lowest `Programming Language :: Python :: <version>` they name to the last release of the
/// highest (`3.6` → before `3.7`, `3` → before `4`); nothing without one.
fn python_classifiers(input: &Value) -> Vec<Written> {
    static CLASSIFIER: Fixed =
        fixed(r#"(?m)(?:^|['"])\s*Programming Language :: Python :: ([0-9][0-9.]*)\s*(?:['"]|$)"#);
    let text = match input {
        Value::Array(lines) => lines.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n"),
        other => other.as_str().unwrap_or_default().to_owned(),
    };
    let named = CLASSIFIER.captures_iter(&text).filter_map(|c| c.get(1)).map(|m| m.as_str());
    let mut named: Vec<(Version, &str)> = named.filter_map(|v| Some((pep440_version(v)?, v))).collect();
    named.sort_by(|a, b| a.0.cmp(&b.0));
    let (Some((_, low)), Some((last, high))) = (named.first(), named.last()) else { return Vec::new() };
    let below = match high.split('.').count() {
        1 => (last.major() + 1).to_string(),
        _ => format!("{}.{}", last.major(), last.minor() + 1),
    };
    vec![Written { name: "python".to_owned(), version: Some(format!(">={low},<{below}")) }]
}

/// The manifest a rule test's project declares its PyPI packages in.
const PYPROJECT: &str = "pyproject.toml";

/// Write-deps `python`: the case's `pyproject.toml` (else a minimal project) with each
/// package it does not declare yet added to `[project] dependencies` as `name==version`.
pub fn pyproject_deps(input: &WriteDepsInput<'_>) -> Result<Vec<WrittenFile>, Unwritable> {
    let text = input.files.get(PYPROJECT).map_or("[project]\nname = \"forge-test\"\nversion = \"0\"\n", String::as_str);
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| Unwritable(e.to_string()))?;
    let project = forge_core::toml_doc::table_mut(doc.as_table_mut(), &Segments::new(["project"]))
        .ok_or_else(|| Unwritable(format!("{PYPROJECT}: [project] is not a table")))?;
    let deps = project
        .entry("dependencies")
        .or_insert(toml_edit::value(toml_edit::Array::new()))
        .as_array_mut()
        .ok_or_else(|| Unwritable(format!("{PYPROJECT}: project.dependencies is not a list")))?;
    // a package the manifest declares already keeps the case's own requirement (the case may test it)
    let declared: Vec<String> =
        deps.iter().filter_map(|v| Requirement::parse(v.as_str()?)).map(|r| pep503(&r.name)).collect();
    for d in input.deps.iter().filter(|d| !declared.contains(&pep503(&d.name))) {
        deps.push(format!("{}=={}", d.name, d.version));
    }
    Ok(vec![WrittenFile { path: PYPROJECT.to_owned(), text: forge_core::toml_doc::rendered(&doc, text) }])
}
