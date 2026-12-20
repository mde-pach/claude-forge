//! The `python` pack's ecosystem code (`pypi`): PEP 508 requirements, pip's requirements files, Poetry's and
//! Pipenv's constraints; the locks of uv, Poetry and PDM (`[[package]]` tables) and Pipenv; PEP 503 names; the
//! modules installed distributions provide; and what a copy of a project with its virtual environments linked
//! needs.

mod environment;
mod imports;
mod modules;
mod probe;
mod reach;
mod requirements;
mod types;

use std::sync::LazyLock;

use forge_core::keypath::Segments;
use forge_sdk::Registry;
use forge_sdk::ecosystem::{
    Declared, FormInput, Locked, NamesCode, Unreadable, Unwritable, WriteDepsInput, WrittenFile,
};
use forge_sdk::kind;
use forge_sdk::version::{
    DepVersion, Version, VersionRange, pep440_dep, pep440_lowest, pep440_range, pep440_version, poetry_lowest,
    poetry_range,
};
use regex::Regex;
use serde_json::Value;

use requirements::{Requirement, requirements_lines};

/// Registers the python pack's code.
pub fn register(r: &mut Registry) {
    r.add::<kind::Form>("requirements", requirements)
        .add::<kind::Form>("requirements-file", requirements_file)
        .add::<kind::Form>("constraints", constraints)
        .add::<kind::Form>("python-requires", python_requires)
        .add::<kind::Form>("python-classifiers", python_classifiers)
        .add::<kind::Form>("setup-py-python", setup_py_python)
        .add::<kind::LockReader>("toml-packages", toml_packages)
        .add::<kind::LockReader>("pipfile-lock", pipfile_lock)
        .add::<kind::Names>("pep503", PEP503)
        .add::<kind::Modules>("python-modules", modules::PYTHON_MODULES)
        .add::<kind::Prepare>("python-paths", environment::python_paths)
        .add::<kind::Probe>("python-sysconfig", probe::python_sysconfig)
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
    let (version, range) = (r.lowest(), pep440_range(&r.specifier));
    Declared { name: r.name, version, range }
}

/// Form `requirements`: a list of PEP 508 requirement strings.
fn requirements(input: &FormInput<'_>) -> Vec<Declared> {
    let strings = input.value.as_array().into_iter().flatten().filter_map(Value::as_str);
    strings.filter_map(Requirement::parse).map(declared).collect()
}

/// Form `requirements-file`: a requirements file's text.
fn requirements_file(input: &FormInput<'_>) -> Vec<Declared> {
    input.value.as_str().map(requirements_lines).unwrap_or_default().into_iter().map(declared).collect()
}

/// The language as a dependency (06.158): `python`, the versions the project says it runs on.
const LANGUAGE: &str = "python";

/// Form `python-requires`: a PEP 440 specifier of the Python the project runs on (`requires-python`,
/// `python_requires`), as the dependency `python` in that range.
fn python_requires(input: &FormInput<'_>) -> Vec<Declared> {
    let Some(spec) = input.value.as_str() else { return Vec::new() };
    vec![language(spec)]
}

/// The dependency `python` a PEP 440 specifier declares: its lowest version and its range.
fn language(spec: &str) -> Declared {
    Declared { name: LANGUAGE.to_owned(), version: pep440_lowest(spec), range: pep440_range(spec) }
}

/// Form `python-classifiers`: trove classifiers (a list, or one per line), as the dependency `python` at the lowest
/// `Programming Language :: Python :: <version>` they name, in the range up to the highest; nothing without one.
fn python_classifiers(input: &FormInput<'_>) -> Vec<Declared> {
    let lines: Vec<&str> = match input.value {
        Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
        Value::String(s) => s.lines().collect(),
        _ => Vec::new(),
    };
    lowest_named(lines.iter().filter_map(|l| l.trim().strip_prefix("Programming Language :: Python :: ")))
}

/// Form `setup-py-python`: a `setup.py`'s `python_requires="…"`, else its Python classifiers, as the dependency
/// `python`.
fn setup_py_python(input: &FormInput<'_>) -> Vec<Declared> {
    static REQUIRES: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"python_requires\s*=\s*['"]([^'"]+)['"]"#).expect("a valid regex"));
    static CLASSIFIER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"['"]Programming Language :: Python :: ([0-9][0-9.]*)['"]"#).expect("a valid regex")
    });
    let Some(text) = input.value.as_str() else { return Vec::new() };
    if let Some(c) = REQUIRES.captures(text) {
        return vec![language(&c[1])];
    }
    lowest_named(CLASSIFIER.captures_iter(text).filter_map(|c| c.get(1)).map(|m| m.as_str()))
}

/// `versions` (`2.7`, `3`; anything else skipped) as the dependency `python`: at the lowest, in the range from it
/// to the highest's last release (`3.6` → before `3.7.0`, `3` → before `4.0.0`).
fn lowest_named<'a>(versions: impl Iterator<Item = &'a str>) -> Vec<Declared> {
    let named: Vec<(&str, Version)> = versions
        .filter(|v| v.starts_with(|c: char| c.is_ascii_digit()))
        .filter_map(|v| Some((v, pep440_version(v)?)))
        .collect();
    let (Some((_, low)), Some((text, high))) =
        (named.iter().min_by(|a, b| a.1.cmp(&b.1)), named.iter().max_by(|a, b| a.1.cmp(&b.1)))
    else {
        return Vec::new();
    };
    let below = match text.split('.').count() {
        1 => pep440_version(&(high.major() + 1).to_string()),
        _ => pep440_version(&format!("{}.{}", high.major(), high.minor() + 1)),
    };
    let range = Some(VersionRange::span(Some(low), below.as_ref()));
    vec![Declared { name: LANGUAGE.to_owned(), version: DepVersion::Known(low.clone()), range }]
}

/// Form `constraints`: name → a Poetry or Pipenv constraint.
fn constraints(input: &FormInput<'_>) -> Vec<Declared> {
    input
        .value
        .as_object()
        .into_iter()
        .flatten()
        .map(|(name, spec)| Declared {
            name: name.clone(),
            version: table_spec(spec),
            range: table_constraint(spec).and_then(poetry_range),
        })
        .collect()
}

/// A Poetry or Pipenv dependency value's constraint string: the string, a table's `version`, a list's first.
fn table_constraint(spec: &Value) -> Option<&str> {
    match spec {
        Value::String(s) => Some(s),
        Value::Object(o) => o.get("version").and_then(Value::as_str),
        Value::Array(a) => a.first().and_then(table_constraint),
        _ => None,
    }
}

/// A Poetry or Pipenv dependency value: a constraint string, or a table with `version` (a list of tables, for
/// multiple constraints: the first).
fn table_spec(spec: &Value) -> DepVersion {
    match spec {
        Value::String(s) => poetry_lowest(s),
        Value::Object(o) => o.get("version").and_then(Value::as_str).map_or(DepVersion::Unreadable, poetry_lowest),
        Value::Array(a) => a.first().map_or(DepVersion::Unreadable, table_spec),
        _ => DepVersion::Unreadable,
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
            Some(Locked { name: p.get("name")?.as_str()?.to_owned(), version: pep440_dep(p.get("version")?.as_str()?) })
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
                out.push(Locked { name: name.clone(), version: pep440_dep(ver.trim_start_matches('=')) });
            }
        }
    }
    Ok(out)
}

/// The manifest a rule test's project declares its PyPI packages in.
const PYPROJECT: &str = "pyproject.toml";

/// Write-deps `pyproject-deps` (resolution 156): the case's `pyproject.toml` (else a minimal project) with each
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
    Ok(vec![WrittenFile { path: PYPROJECT.to_owned(), text: doc.to_string() }])
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn python(form: fn(&FormInput<'_>) -> Vec<Declared>, value: Value) -> Vec<String> {
        form(&FormInput { value: &value }).into_iter().map(|d| format!("{}={:?}", d.name, d.version)).collect()
    }

    #[test]
    fn the_language_is_read_from_requires_python_classifiers_and_setup_py() {
        let v = |s: &str| vec![format!("python={:?}", pep440_dep(s))];
        assert_eq!(python(python_requires, json!(">=2.7, !=3.0.*")), v("2.7"));
        let classifiers = json!(["Programming Language :: Python :: 3.6", "Programming Language :: Python :: 2.7"]);
        assert_eq!(python(python_classifiers, classifiers), v("2.7"));
        let cfg = json!("\nProgramming Language :: Python\nProgramming Language :: Python :: 3.8\n");
        assert_eq!(python(python_classifiers, cfg), v("3.8"));
        let setup = "setup(name='a', python_requires='>=3.9', classifiers=['Programming Language :: Python :: 2.7'])";
        assert_eq!(python(setup_py_python, json!(setup)), v("3.9"));
        let setup = "classifiers=[\"Programming Language :: Python :: 3\", 'Programming Language :: Python :: 2.6']";
        assert_eq!(python(setup_py_python, json!(setup)), v("2.6"));
        assert!(python(setup_py_python, json!("setup(name='a')")).is_empty());
    }

    #[test]
    fn pep440_versions_keep_their_pre_releases_in_pep_440_order() {
        let read = |s: &str| pep440_version(s).map(|v| v.to_string());
        assert_eq!(read("2.0.0rc1").as_deref(), Some("2.0.0-rc.1"));
        assert_eq!(read("1.0a2").as_deref(), Some("1.0.0-alpha.2"));
        assert_eq!(read("1.0.0-beta.1").as_deref(), Some("1.0.0-beta.1"));
        assert_eq!(read("1.0.dev3").as_deref(), Some("1.0.0-0.dev.3"));
        assert_eq!(read("0.6.0.post1").as_deref(), Some("0.6.0"));
        assert_eq!(read("1.2+local.1").as_deref(), Some("1.2.0"));
        assert_eq!(read("1!2.0"), None);
        let order: Vec<Version> =
            ["1.0.dev1", "1.0a1", "1.0b1", "1.0rc1", "1.0"].iter().filter_map(|s| pep440_version(s)).collect();
        assert!(order.len() == 5 && order.is_sorted(), "{order:?}");
        let range = VersionRange::parse(">=2.0.0").expect("a range");
        assert!(!pep440_dep("2.0.0rc1").satisfies(&range));
    }

    #[test]
    fn a_pep440_specifiers_lowest_is_its_ranges_else_its_pin() {
        let lowest = |s: &str| pep440_lowest(s).to_string();
        assert_eq!(lowest("<5"), "0.0.0");
        assert_eq!(lowest(">=0.110,<1"), "0.110.0");
        assert_eq!(lowest("==1.2.3"), "1.2.3");
        assert_eq!(lowest("==1.*"), "1.0.0");
        assert_eq!(lowest(">=2.0.0rc1"), "2.0.0-rc.1");
        let above = pep440_version("1.0").expect("a version");
        assert!(matches!(pep440_lowest(">1.0"), DepVersion::Known(v) if v > above));
        assert_eq!(pep440_lowest(""), DepVersion::Unreadable);
    }
}
