//! The `python` pack's ecosystem code (`pypi`): PEP 508 requirements, pip's requirements
//! files, Poetry's and Pipenv's constraints, and the locks of uv, Poetry, PDM (`[[package]]`
//! tables) and Pipenv; versions as PEP 440 and Poetry write them; and what a copy of a project
//! with its virtual environments linked needs (`python-paths`).

mod environment;
mod modules;
pub mod types;
pub mod untyped;

pub use environment::python_paths;
pub use modules::{IMPORT_NAMES_FILE, python_modules};

use std::sync::LazyLock;

use forge_packs::version::{coerce, lowest};
use regex::Regex;
use serde_json::Value;

use crate::Read;

static PEP440: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:===|==|>=|~=)\s*([0-9][0-9A-Za-z.]*)").expect("regex"));

/// The version a PEP 440 specifier pins or starts from (`==`, `>=`, `~=`, `===`), as semver; `""` without one.
pub fn pep440(spec: &str) -> String {
    PEP440
        .captures(spec)
        .map(|c| coerce(&c[1]))
        .unwrap_or_default()
}

/// A Poetry or Pipenv constraint (`^2.0`, `~1.4`, `>=1,<2`, `1.2.3`, `*`): its lowest version.
pub fn poetry(spec: &str) -> String {
    let s = spec.trim();
    if s.is_empty() || s == "*" {
        return String::new();
    }
    if (s.starts_with('^') || s.starts_with('~')) && !s.starts_with("~=") {
        return lowest(s);
    }
    if s.starts_with(|c: char| c.is_ascii_digit()) {
        return coerce(s);
    }
    pep440(s)
}

/// A requirement string (`fastapi[all]>=0.110 ; python_version>"3"`): its name as written and
/// its version.
pub fn parse_requirement(req: &str) -> Option<(String, String)> {
    static REQ: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^\s*([A-Za-z0-9][A-Za-z0-9._-]*)\s*(?:\[[^\]]*\])?\s*(.*)$").expect("regex")
    });
    let c = REQ.captures(req)?;
    Some((c[1].to_string(), pep440(&c[2])))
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

/// Names `pep503`: lower case, each run of `-`, `_` and `.` one `-`.
pub fn pep503() -> crate::Names {
    fn normalise(name: &str) -> String {
        static RUN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[-_.]+").expect("regex"));
        RUN.replace_all(&name.to_lowercase(), "-").into_owned()
    }
    crate::Names {
        norm: normalise,
        ..crate::Names::EXACT
    }
}

/// Form `requirements`: a list of PEP 508 requirement strings (a `*` key: lists of them).
pub fn requirements(v: &Value, _star: bool) -> Read {
    Read {
        deps: flat_strings(v)
            .into_iter()
            .filter_map(parse_requirement)
            .collect(),
        pin: None,
    }
}

/// Form `requirements-file`: a requirements file's text.
pub fn requirements_file(v: &Value, _star: bool) -> Read {
    Read {
        deps: v.as_str().map(requirements_lines).unwrap_or_default(),
        pin: None,
    }
}

/// A requirements file's requirements (options, includes, editable installs and URLs skipped).
pub fn requirements_lines(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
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
        if let Some(r) = parse_requirement(line) {
            out.push(r);
        }
    }
    out
}

/// Form `constraints`: name → a Poetry or Pipenv constraint (a `*` key: a list of such tables).
pub fn constraints(v: &Value, star: bool) -> Read {
    let tables: Vec<&Value> = match v {
        Value::Array(a) if star => a.iter().collect(),
        other => vec![other],
    };
    let mut deps = Vec::new();
    for t in tables {
        for (n, spec) in t.as_object().into_iter().flatten() {
            deps.push((n.clone(), table_spec(spec)));
        }
    }
    Read { deps, pin: None }
}

/// A Poetry or Pipenv dependency value: a constraint string, or a table with `version`
/// (a list of tables, for multiple constraints: the first).
fn table_spec(spec: &Value) -> String {
    match spec {
        Value::String(s) => poetry(s),
        Value::Object(o) => o
            .get("version")
            .and_then(Value::as_str)
            .map(poetry)
            .unwrap_or_default(),
        Value::Array(a) => a.first().map(table_spec).unwrap_or_default(),
        _ => String::new(),
    }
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

/// Lock reader `toml-packages`: `[[package]]` tables with `name` and `version` (uv, Poetry and
/// PDM locks).
pub fn toml_packages(text: &str) -> Vec<(String, String)> {
    let Ok(t) = toml::from_str::<toml::Table>(text) else {
        return Vec::new();
    };
    t.get("package")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| {
            Some((
                p.get("name")?.as_str()?.to_string(),
                p.get("version")?.as_str()?.to_string(),
            ))
        })
        .collect()
}

/// Lock reader `pipfile-lock`: Pipfile.lock's `default` and `develop`, `{"version": "==1.2.3"}`.
pub fn pipfile_lock(text: &str) -> Vec<(String, String)> {
    let Ok(v) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for section in ["default", "develop"] {
        for (name, p) in v
            .get(section)
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            if let Some(ver) = p.get("version").and_then(Value::as_str) {
                out.push((name.clone(), ver.trim_start_matches('=').to_string()));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn versions() {
        assert_eq!(pep440(">=0.110,<1"), "0.110.0");
        assert_eq!(pep440(""), "");
        assert_eq!(poetry("^2.0"), "2.0.0");
        assert_eq!(poetry("1.4.2"), "1.4.2");
        assert_eq!(poetry(">=3.1,<4"), "3.1.0");
        assert_eq!(poetry("*"), "");
    }

    #[test]
    fn forms() {
        let r = requirements(&json!([["FastAPI[all]>=0.110"], "x==1"]), true);
        assert_eq!(
            r.deps,
            [
                ("FastAPI".into(), "0.110.0".into()),
                ("x".into(), "1.0.0".into())
            ]
        );
        let r = requirements_file(
            &json!(
                "# c\n-r base.txt\nrequests==2.31.0 ; python_version > '3'\nflask  # web\n-e .\ngit+https://x/y\npkg @ https://x\n"
            ),
            false,
        );
        assert_eq!(
            r.deps,
            [
                ("requests".into(), "2.31.0".into()),
                ("flask".into(), String::new()),
                ("pkg".into(), String::new())
            ]
        );
        let r = constraints(
            &json!([{"Django": "^5.0", "celery": {"version": "~5.3"}}, {"x": [{"version": "1.2"}]}]),
            true,
        );
        assert_eq!(
            r.deps,
            [
                ("Django".into(), "5.0.0".into()),
                ("celery".into(), "5.3.0".into()),
                ("x".into(), "1.2.0".into())
            ]
        );
    }

    #[test]
    fn locks() {
        assert_eq!(
            toml_packages("[[package]]\nname = \"Django\"\nversion = \"5.1.2\"\n"),
            [("Django".into(), "5.1.2".into())]
        );
        assert!(toml_packages("[[package]").is_empty());
        assert_eq!(
            pipfile_lock(r#"{"default": {"requests": {"version": "==2.31.0"}}}"#),
            [("requests".into(), "2.31.0".into())]
        );
    }

    #[test]
    fn requirements_pins() {
        assert!(unpinned_requirement("django>=5.0"));
        assert!(!unpinned_requirement("django==5.0"));
        assert_eq!(requirements_pinned("a==1\n# x\n"), Some(true));
        assert_eq!(requirements_pinned("a\n"), Some(false));
        assert_eq!(requirements_pinned("-r x.txt\n"), None);
    }
}
