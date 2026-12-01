//! Dependencies a directory declares, where the ecosystem data's dependency sources say
//! (`dependencies:` in the packs' `ecosystem.yaml`: package.json, pyproject.toml, requirements
//! files, Pipfile …). The forms of their entries (PEP 508 requirements, a requirements file,
//! npm ranges, Poetry/Pipenv constraints, a pinned package manager) are read here. Each name
//! maps to the lowest version its specifier admits (`""` when unknown).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use forge_packs::ecosystem::{Data, DepSource, Form, Format};
use forge_packs::model::Ecosystem;

use crate::versions::{coerce, from_pep440, from_poetry, from_range};

pub type Deps = BTreeMap<String, String>;

/// PyPI's name normalisation (PEP 503): lower case, runs of `-_.` as one `-`.
pub fn norm_py(name: &str) -> String {
    static RUN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[-_.]+").expect("regex"));
    RUN.replace_all(&name.to_lowercase(), "-").into_owned()
}

/// A requirement string (`fastapi[all]>=0.110 ; python_version>"3"`): its normalised name and version.
pub fn parse_requirement(req: &str) -> Option<(String, String)> {
    static REQ: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^\s*([A-Za-z0-9][A-Za-z0-9._-]*)\s*(?:\[[^\]]*\])?\s*(.*)$").expect("regex")
    });
    let c = REQ.captures(req)?;
    Some((norm_py(&c[1]), from_pep440(&c[2])))
}

/// What the dependency sources reading `file` (a path relative to its package: `pyproject.toml`,
/// `requirements/dev.txt`) declare in its parsed document (a file of format `text`: its text as
/// a string), from the built-in ecosystem data.
pub fn declared(file: &str, doc: &Value) -> Deps {
    declared_with(forge_packs::ecosystem::builtin(), file, doc)
}

/// [`declared`], with the given ecosystem data.
pub fn declared_with(data: &Data, file: &str, doc: &Value) -> Deps {
    let mut out = Deps::new();
    for s in data.dependencies.iter().filter(|s| reads(s, file)) {
        merge(&mut out, read_source(s, doc).0, s.replaces);
    }
    out
}

/// Whether a dependency source reads `file` (relative to its package).
pub fn reads(s: &DepSource, file: &str) -> bool {
    s.files.as_slice().iter().any(|g| {
        if g.contains(['*', '?', '[', '{']) {
            forge_packs::glob::glob_match(g, file)
        } else {
            g == file
        }
    })
}

/// The ecosystem whose manifest `path` is (any directory: `svc/package.json`), from the
/// built-in ecosystem data.
pub fn manifest_ecosystem(path: &str) -> Option<Ecosystem> {
    let data = forge_packs::ecosystem::builtin();
    data.dependencies
        .iter()
        .find(|s| {
            s.files
                .as_slice()
                .iter()
                .any(|g| forge_packs::glob::glob_match(&format!("**/{g}"), path))
        })
        .map(|s| s.ecosystem)
}

/// A manifest's text parsed as the sources reading `file` say (`None`: it does not parse).
pub fn parse_manifest(file: &str, text: &str) -> Option<Value> {
    let data = forge_packs::ecosystem::builtin();
    let s = data.dependencies.iter().find(|s| reads(s, file))?;
    parse_format(s.format, text).ok()
}

/// A text in a manifest format (JSON: with comments, unless `strict`); the error says why it
/// is not one.
pub fn parse_format(format: Format, text: &str) -> Result<Value, String> {
    parse_format_as(format, text, false)
}

pub fn parse_format_as(format: Format, text: &str, strict: bool) -> Result<Value, String> {
    match format {
        Format::Toml => parse_toml(text).map_err(|e| format!("not valid TOML: {}", e.message())),
        Format::Json if strict => {
            serde_json::from_str(text).map_err(|e| format!("not valid JSON: {e}"))
        }
        Format::Json => crate::jsonc::parse(text).map_err(|e| format!("not valid JSON: {e}")),
        Format::Text => Ok(Value::String(text.to_string())),
    }
}

/// Adds a file's declarations: the first declaration of a name stays, unless `replaces`.
pub fn merge(out: &mut Deps, add: Deps, replaces: bool) {
    for (k, v) in add {
        if replaces {
            out.insert(k, v);
        } else {
            out.entry(k).or_insert(v);
        }
    }
}

/// What one source declares in a document (each entry in turn: the last declaration of a name
/// wins; the package manager pinned last counts, at its version), and that pin.
pub fn read_source(s: &DepSource, doc: &Value) -> (Deps, Option<(String, String)>) {
    let mut out = Deps::new();
    let mut pin = None;
    let pypi = s.ecosystem == Ecosystem::Pypi;
    let name = |n: &str| if pypi { norm_py(n) } else { n.to_string() };
    for r in &s.read {
        let v = match &r.key {
            Some(k) => crate::roles::navigate(doc, k),
            None => Some(doc.clone()),
        };
        let Some(v) = v else { continue };
        let skip = |n: &str| r.skip.iter().any(|x| x.eq_ignore_ascii_case(n));
        match r.form {
            Form::Requirements => {
                for req in flat_strings(&v) {
                    if let Some((n, ver)) = parse_requirement(req)
                        && !skip(&n)
                    {
                        out.insert(n, ver);
                    }
                }
            }
            Form::RequirementsFile => {
                if let Some(text) = v.as_str() {
                    for (n, ver) in requirements_deps(text) {
                        if !skip(&n) {
                            out.insert(n, ver);
                        }
                    }
                }
            }
            Form::Ranges | Form::Constraints => {
                let tables: Vec<&Value> = match &v {
                    Value::Array(a) if r.key.as_deref().is_some_and(|k| k.contains('*')) => {
                        a.iter().collect()
                    }
                    other => vec![other],
                };
                for t in tables {
                    for (n, spec) in t.as_object().into_iter().flatten() {
                        if skip(n) {
                            continue;
                        }
                        let ver = match r.form {
                            Form::Ranges => match spec.as_str() {
                                Some(range) => from_range(range),
                                None => continue,
                            },
                            _ => table_spec(spec),
                        };
                        out.insert(name(n), ver);
                    }
                }
            }
            Form::Pin => {
                if let Some(p) = read_pin(&v) {
                    pin = Some(p);
                }
            }
        }
    }
    if let Some((n, version)) = &pin {
        let v = from_range(version);
        out.insert(n.clone(), if v.is_empty() { coerce(version) } else { v });
    }
    (out, pin)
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

/// A pinned package manager: `name@version` (`pnpm@9.1.0+sha…`), or `{name, version}`.
pub fn read_pin(v: &Value) -> Option<(String, String)> {
    static SPEC: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(@?[^@\s]+)@([^+\s]*)").expect("regex"));
    let spec = match v {
        Value::String(s) => s.clone(),
        Value::Object(_) => {
            let name = v.get("name")?.as_str()?;
            format!(
                "{name}@{}",
                v.get("version").and_then(Value::as_str).unwrap_or("")
            )
        }
        _ => return None,
    };
    let c = SPEC.captures(&spec)?;
    Some((c[1].to_string(), c[2].to_string()))
}

/// What a package.json declares, the package manager it pins included.
pub fn npm_deps(pkg: &Value) -> Deps {
    declared("package.json", pkg)
}

/// What a pyproject.toml declares (every source reading it: PEP 621, dependency groups,
/// uv's and Poetry's tables).
pub fn pyproject_deps(toml: &Value) -> Deps {
    declared("pyproject.toml", toml)
}

/// A Poetry or Pipenv dependency value: a constraint string, or a table with `version`
/// (a list of tables, for multiple constraints: the first).
fn table_spec(spec: &Value) -> String {
    match spec {
        Value::String(s) => from_poetry(s),
        Value::Object(o) => o
            .get("version")
            .and_then(Value::as_str)
            .map(from_poetry)
            .unwrap_or_default(),
        Value::Array(a) => a.first().map(table_spec).unwrap_or_default(),
        _ => String::new(),
    }
}

/// What a Pipfile declares.
pub fn pipfile_deps(toml: &Value) -> Deps {
    declared("Pipfile", toml)
}

/// A requirements file's requirements (options, includes, editable installs and URLs skipped).
pub fn requirements_deps(text: &str) -> Deps {
    let mut out = Deps::new();
    for raw in text.lines() {
        let line = match raw.find(" #") {
            Some(i) => &raw[..i],
            None => raw,
        }
        .trim();
        let line = line.split(';').next().unwrap_or("");
        let line = line.split(" @ ").next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('-') || line.contains("://")
        {
            continue;
        }
        if let Some((name, v)) = parse_requirement(line) {
            out.insert(name, v);
        }
    }
    out
}

/// Whether a requirements-file line is a package entry without an exact version: a bare name
/// or a range (`requests`, `django>=5.0`, `uvicorn[standard]~=0.30`). Pinned entries
/// (`name==1.2.3`), URL and VCS references, options (`-r`, `-e`, `--hash`), comments and blank
/// lines are not.
pub fn unpinned_requirement(line: &str) -> bool {
    static UNPINNED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^\s*[A-Za-z0-9][A-Za-z0-9._-]*(\[[^\]]*\])?\s*($|[;#<>!~])").expect("regex")
    });
    UNPINNED.is_match(line)
}

/// Whether a requirements file pins every package entry to an exact version; None when it has
/// no entry (only options, comments, includes).
pub fn requirements_pinned(text: &str) -> Option<bool> {
    let mut entries = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with('-'))
        .peekable();
    entries.peek()?;
    Some(!entries.any(unpinned_requirement))
}

/// The files of a directory (`own`, relative to it) that a PyPI dependency source reads as a
/// requirements file (`requirements*.txt`, `requirements/*.txt`).
pub fn requirements_files(own: &[String]) -> impl Iterator<Item = &String> {
    let data = forge_packs::ecosystem::builtin();
    let sources: Vec<&DepSource> = data
        .dependencies
        .iter()
        .filter(|s| s.read.iter().any(|r| r.form == Form::RequirementsFile))
        .collect();
    own.iter()
        .filter(move |f| sources.iter().any(|s| reads(s, f)))
}

/// A TOML file as JSON (`None` when missing or not TOML).
pub fn read_toml(path: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    parse_toml(&text).ok()
}

pub fn parse_toml(text: &str) -> Result<Value, toml::de::Error> {
    let t: toml::Table = toml::from_str(text)?;
    Ok(toml_to_json(toml::Value::Table(t)))
}

pub fn toml_to_json(v: toml::Value) -> Value {
    match v {
        toml::Value::String(s) => Value::String(s),
        toml::Value::Integer(i) => Value::from(i),
        toml::Value::Float(f) => Value::from(f),
        toml::Value::Boolean(b) => Value::Bool(b),
        toml::Value::Datetime(d) => Value::String(d.to_string()),
        toml::Value::Array(a) => Value::Array(a.into_iter().map(toml_to_json).collect()),
        toml::Value::Table(t) => {
            Value::Object(t.into_iter().map(|(k, v)| (k, toml_to_json(v))).collect())
        }
    }
}

/// A JSON (or JSONC) file (`None` when missing or invalid).
pub fn read_json(path: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    crate::jsonc::parse(&text).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pyproject_and_poetry() {
        let t = parse_toml(
            r#"
[project]
dependencies = ["FastAPI[all]>=0.110", "sqlalchemy==2.0.30"]
[project.optional-dependencies]
x = ["httpx~=0.27"]
[dependency-groups]
dev = ["pytest>=8", {include-group = "x"}]
[tool.poetry.dependencies]
python = "^3.12"
Django = "^5.0"
celery = {version = "~5.3", extras = ["redis"]}
[tool.poetry.group.test.dependencies]
pytest-django = "4.8.0"
"#,
        )
        .unwrap();
        let d = pyproject_deps(&t);
        assert_eq!(d["fastapi"], "0.110.0");
        assert_eq!(d["sqlalchemy"], "2.0.30");
        assert_eq!(d["httpx"], "0.27.0");
        assert_eq!(d["pytest"], "8.0.0");
        assert_eq!(d["django"], "5.0.0");
        assert_eq!(d["celery"], "5.3.0");
        assert_eq!(d["pytest-django"], "4.8.0");
        assert!(!d.contains_key("python"));
    }

    #[test]
    fn requirements_and_npm() {
        let d = requirements_deps(
            "# c\n-r base.txt\nrequests==2.31.0 ; python_version > '3'\nflask  # web\n-e .\ngit+https://x/y\npkg @ https://x\n",
        );
        assert_eq!(d["requests"], "2.31.0");
        assert_eq!(d["flask"], "");
        assert_eq!(d["pkg"], "");
        assert_eq!(d.len(), 3);
        let n = npm_deps(
            &json!({"dependencies": {"next": "^15.1.0", "x": "workspace:*"}, "packageManager": "pnpm@9.1.0+sha256.abc"}),
        );
        assert_eq!(n["next"], "15.1.0");
        assert_eq!(n["x"], "");
        assert_eq!(n["pnpm"], "9.1.0");
    }
}
