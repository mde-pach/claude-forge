//! The `python` pack's ecosystem code (`pypi`): PEP 508 requirements, pip's requirements files, Poetry's and
//! Pipenv's constraints; the locks of uv, Poetry and PDM (`[[package]]` tables) and Pipenv; PEP 503 names; the
//! modules installed distributions provide; and what a copy of a project with its virtual environments linked
//! needs.

mod environment;
mod modules;
mod types;

use std::sync::LazyLock;

use forge_sdk::Registry;
use forge_sdk::ecosystem::{
    Declared, FormInput, FormRead, KeyAt, Locked, NamesCode, Unreadable, Unwritable, WriteDepsInput, WrittenFile,
};
use forge_sdk::kind;
use forge_sdk::version::{DepVersion, Requirement, requirements_lines};
use regex::Regex;
use serde_json::Value;

/// Registers the python pack's code.
pub fn register(r: &mut Registry) {
    r.add::<kind::Form>("requirements", requirements)
        .add::<kind::Form>("requirements-file", requirements_file)
        .add::<kind::Form>("constraints", constraints)
        .add::<kind::LockReader>("toml-packages", toml_packages)
        .add::<kind::LockReader>("pipfile-lock", pipfile_lock)
        .add::<kind::Names>("pep503", PEP503)
        .add::<kind::Modules>("python-modules", modules::PYTHON_MODULES)
        .add::<kind::Prepare>("python-paths", environment::python_paths)
        .add::<kind::TypeService>("ty", types::TY)
        .add::<kind::WriteDeps>("pyproject-deps", pyproject_deps);
}

/// Names `pep503`: lower case, each run of `-`, `_` and `.` one `-`.
const PEP503: NamesCode = NamesCode { normalise: pep503, ..NamesCode::AS_WRITTEN };

fn pep503(name: &str) -> String {
    static RUN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[-_.]+").expect("a valid regex"));
    RUN.replace_all(&name.to_lowercase(), "-").into_owned()
}

fn declared(r: Requirement) -> Declared {
    let version = r.lowest();
    Declared { name: r.name, version }
}

/// The strings of a list, or of a list of lists (a `*` key).
fn flat_strings(v: &Value) -> Vec<&str> {
    let mut out = Vec::new();
    for item in v.as_array().into_iter().flatten() {
        match item {
            Value::String(s) => out.push(s.as_str()),
            Value::Array(a) => out.extend(a.iter().filter_map(Value::as_str)),
            _ => {}
        }
    }
    out
}

/// Form `requirements`: a list of PEP 508 requirement strings (a `*` key: lists of them).
fn requirements(input: &FormInput<'_>) -> FormRead {
    let deps = flat_strings(input.value).into_iter().filter_map(Requirement::parse).map(declared).collect();
    FormRead { deps, pin: None }
}

/// Form `requirements-file`: a requirements file's text.
fn requirements_file(input: &FormInput<'_>) -> FormRead {
    let deps = input.value.as_str().map(requirements_lines).unwrap_or_default().into_iter().map(declared).collect();
    FormRead { deps, pin: None }
}

/// Form `constraints`: name → a Poetry or Pipenv constraint (a `*` key: a list of such tables).
fn constraints(input: &FormInput<'_>) -> FormRead {
    let tables: Vec<&Value> = match (input.value, input.at) {
        (Value::Array(a), KeyAt::Star) => a.iter().collect(),
        (other, _) => vec![other],
    };
    let deps = tables
        .into_iter()
        .flat_map(|t| t.as_object().into_iter().flatten())
        .map(|(name, spec)| Declared { name: name.clone(), version: table_spec(spec) })
        .collect();
    FormRead { deps, pin: None }
}

/// A Poetry or Pipenv dependency value: a constraint string, or a table with `version` (a list of tables, for
/// multiple constraints: the first).
fn table_spec(spec: &Value) -> DepVersion {
    match spec {
        Value::String(s) => DepVersion::poetry_lowest(s),
        Value::Object(o) => {
            o.get("version").and_then(Value::as_str).map_or(DepVersion::Unknown, DepVersion::poetry_lowest)
        }
        Value::Array(a) => a.first().map_or(DepVersion::Unknown, table_spec),
        _ => DepVersion::Unknown,
    }
}

/// Lock reader `toml-packages`: `[[package]]` tables with `name` and `version` (uv, Poetry and PDM locks).
fn toml_packages(text: &str) -> Result<Vec<Locked>, Unreadable> {
    let doc = forge_core::toml_doc::parse(text).map_err(|e| Unreadable(e.to_string()))?;
    Ok(doc
        .get("package")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| {
            Some(Locked {
                name: p.get("name")?.as_str()?.to_owned(),
                version: DepVersion::coerce(p.get("version")?.as_str()?),
            })
        })
        .collect())
}

/// Lock reader `pipfile-lock`: Pipfile.lock's `default` and `develop`, `{"version": "==1.2.3"}`.
fn pipfile_lock(text: &str) -> Result<Vec<Locked>, Unreadable> {
    let v: Value = serde_json::from_str(text).map_err(|e| Unreadable(e.to_string()))?;
    let mut out = Vec::new();
    for section in ["default", "develop"] {
        for (name, p) in v.get(section).and_then(Value::as_object).into_iter().flatten() {
            if let Some(ver) = p.get("version").and_then(Value::as_str) {
                out.push(Locked { name: name.clone(), version: DepVersion::coerce(ver.trim_start_matches('=')) });
            }
        }
    }
    Ok(out)
}

/// The manifest a rule test's project declares its PyPI packages in.
const PYPROJECT: &str = "pyproject.toml";

/// Write-deps `pyproject-deps` (resolution 156): the case's `pyproject.toml` (else a minimal project) with each
/// package added to `[project] dependencies` as `name==version`.
pub fn pyproject_deps(input: &WriteDepsInput<'_>) -> Result<Vec<WrittenFile>, Unwritable> {
    let text = input.files.get(PYPROJECT).map_or("[project]\nname = \"forge-test\"\nversion = \"0\"\n", String::as_str);
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| Unwritable(e.to_string()))?;
    let project = doc
        .entry("project")
        .or_insert_with(|| toml_edit::Item::Table(toml_edit::Table::new()))
        .as_table_like_mut()
        .ok_or_else(|| Unwritable(format!("{PYPROJECT}: [project] is not a table")))?;
    let deps = project
        .entry("dependencies")
        .or_insert(toml_edit::value(toml_edit::Array::new()))
        .as_array_mut()
        .ok_or_else(|| Unwritable(format!("{PYPROJECT}: project.dependencies is not a list")))?;
    for d in input.deps {
        deps.push(format!("{}=={}", d.name, d.version));
    }
    Ok(vec![WrittenFile { path: PYPROJECT.to_owned(), text: doc.to_string() }])
}
