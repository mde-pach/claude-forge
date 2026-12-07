//! PyPI: the names a changed `pyproject.toml` gains, looked up on PyPI.

use std::collections::{BTreeSet, HashSet};

use serde_json::{Map, Value};

use super::{Run, changed_named, date_of, days_half_even, line_of, parse_iso8601, table};
use crate::support::{ExtError, regex};

/// pyproject.toml's keys holding lists of PEP 508 requirement strings (`*`: every entry of a table).
const REQUIREMENT_KEYS: &[&str] =
    &["project.dependencies", "project.optional-dependencies.*", "dependency-groups.*", "tool.uv.dev-dependencies"];

/// pyproject.toml's keys holding Poetry's name → constraint tables (`python` is no dependency).
const CONSTRAINT_KEYS: &[&str] =
    &["tool.poetry.dependencies", "tool.poetry.dev-dependencies", "tool.poetry.group.*.dependencies"];

/// The names a constraint table holds that are no package.
const NOT_PACKAGES: &[&str] = &["python"];

/// PEP 503: lower case, each run of `-`, `_` and `.` one `-`.
fn norm(n: &str) -> String {
    regex!(r"[-_.]+").replace_all(n, "-").to_lowercase()
}

/// The values at a dotted key of a document (`*`: every entry of a table).
fn at_key<'v>(doc: &'v Map<String, Value>, key: &str) -> Vec<&'v Value> {
    let mut parts = key.split('.');
    let first = parts.next().unwrap_or("");
    let mut cur: Vec<&Value> = if first == "*" { doc.values().collect() } else { doc.get(first).into_iter().collect() };
    for part in parts {
        cur = cur
            .into_iter()
            .flat_map(|x| -> Vec<&Value> {
                match (part, x) {
                    ("*", Value::Object(o)) => o.values().collect(),
                    (k, Value::Object(o)) => o.get(k).into_iter().collect(),
                    _ => Vec::new(),
                }
            })
            .collect();
    }
    cur
}

/// A value as a list: an array's items, a single value alone.
fn items(v: Option<&Value>) -> Vec<&Value> {
    match v {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(v) => vec![v],
        None => Vec::new(),
    }
}

/// Poetry's constraint tables of a pyproject.toml.
fn constraint_tables(doc: &Map<String, Value>) -> Vec<&Map<String, Value>> {
    CONSTRAINT_KEYS.iter().flat_map(|k| at_key(doc, k)).filter_map(Value::as_object).collect()
}

/// Normalised names a private index (or a source that is not an index) serves.
fn private(doc: &Map<String, Value>) -> HashSet<String> {
    let mut out = HashSet::new();
    let tool = table(doc, "tool");
    let uv = table(tool, "uv");
    let explicit: Vec<&Value> = items(uv.get("index"))
        .into_iter()
        .filter_map(|i| {
            let i = i.as_object()?;
            i.get("explicit").and_then(Value::as_bool).unwrap_or(false).then(|| i.get("name")).flatten()
        })
        .collect();
    for (name, src) in table(uv, "sources") {
        for s in items(Some(src)) {
            if let Value::Object(s) = s
                && (s.get("index").is_some_and(|i| explicit.contains(&i))
                    || ["path", "git", "url", "workspace"].iter().any(|k| s.contains_key(*k)))
            {
                out.insert(norm(name));
            }
        }
    }
    let poetry = table(tool, "poetry");
    let sources: Vec<&Value> = items(poetry.get("source"))
        .into_iter()
        .filter_map(|s| {
            let s = s.as_object()?;
            (s.get("priority").and_then(Value::as_str) == Some("explicit")).then(|| s.get("name")).flatten()
        })
        .collect();
    for t in constraint_tables(doc) {
        for (name, spec) in t {
            for s in items(Some(spec)) {
                if let Value::Object(s) = s
                    && (s.get("source").is_some_and(|x| sources.contains(&x))
                        || ["path", "git", "url"].iter().any(|k| s.contains_key(*k)))
                {
                    out.insert(norm(name));
                }
            }
        }
    }
    out
}

/// The dependency names of a pyproject.toml, sorted (a requirement naming a URL is not looked up).
fn py_deps(doc: Option<&Map<String, Value>>) -> BTreeSet<String> {
    let Some(doc) = doc else { return BTreeSet::new() };
    let lists = REQUIREMENT_KEYS.iter().flat_map(|k| at_key(doc, k)).flat_map(|v| items(Some(v)));
    let mut out: BTreeSet<String> = lists.flat_map(strings).filter_map(requirement_name).collect();
    for t in constraint_tables(doc) {
        out.extend(t.keys().filter(|k| !NOT_PACKAGES.iter().any(|x| norm(x) == norm(k))).cloned());
    }
    out
}

/// A string, or an array's strings.
fn strings(v: &Value) -> Vec<&str> {
    match v {
        Value::String(s) => vec![s.as_str()],
        Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

/// The name a PEP 508 requirement names; `None` for one naming a URL.
fn requirement_name(s: &str) -> Option<String> {
    if s.split(';').next().unwrap_or("").contains('@') {
        return None;
    }
    regex!(r"^\s*([A-Za-z0-9][A-Za-z0-9._-]*)").captures(s).map(|c| c[1].to_owned())
}

/// What PyPI says of a project: whether every release file is yanked, and the first upload.
struct PypiFacts {
    all_yanked: bool,
    first_upload: Option<u64>,
}

fn pypi_facts(doc: &Value) -> PypiFacts {
    let (mut files, mut yanked) = (0usize, 0usize);
    let mut first: Option<u64> = None;
    for rel in doc.get("releases").and_then(Value::as_object).into_iter().flat_map(Map::values) {
        for f in items(Some(rel)) {
            files += 1;
            if f.get("yanked")
                .is_some_and(|y| y.as_bool().unwrap_or(false) || y.as_str().is_some_and(|s| !s.is_empty()))
            {
                yanked += 1;
            }
            let up = f
                .get("upload_time_iso_8601")
                .or_else(|| f.get("upload_time"))
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty());
            if let Some(t) = up.and_then(parse_iso8601) {
                first = Some(first.map_or(t, |x| x.min(t)));
            }
        }
    }
    PypiFacts { all_yanked: files > 0 && yanked == files, first_upload: first }
}

pub(super) fn new_deps(run: &mut Run<'_>) -> Result<(), ExtError> {
    for path in changed_named(run.call, "pyproject.toml") {
        let Some(text) = run.call.read(path)? else {
            continue;
        };
        let Some(Value::Object(now)) = forge_core::toml_doc::parse(&text).ok() else {
            continue;
        };
        let base = run.call.before(path)?.and_then(|t| forge_core::toml_doc::parse(&t).ok());
        let then: HashSet<String> = py_deps(base.as_ref().and_then(Value::as_object)).iter().map(|n| norm(n)).collect();
        let skip = private(&now);
        let added = py_deps(Some(&now)).into_iter().filter(|n| !then.contains(&norm(n)) && !skip.contains(&norm(n)));
        for name in added {
            let pat = regex::Regex::new(&format!(r#"(?i)(^|["'\s]){}(["'\s\[<>=!~;,]|$)"#, regex::escape(&name)))
                .map_err(|e| ExtError::Unusable { what: format!("the name {name}"), why: e.to_string() })?;
            let line = line_of(&text, |l| pat.is_match(l));
            let url = format!("{}/pypi/{name}/json", run.base);
            run.look_up(&url, (path, line), (&name, "PyPI"), |doc, run| pypi_findings(&pypi_facts(doc), &name, run));
        }
    }
    Ok(())
}

/// What PyPI's facts of a new dependency report.
fn pypi_findings(f: &PypiFacts, name: &str, run: &Run<'_>) -> Vec<String> {
    let yanked = f.all_yanked.then(|| format!("{name}: every release on PyPI is yanked"));
    let recent = f.first_upload.filter(|t| run.recent(*t)).map(|first| {
        format!(
            "{name} was first uploaded {}, less than {} days ago; a new package needs the user's review before it is used",
            date_of(first),
            days_half_even(run.cooldown)
        )
    });
    yanked.into_iter().chain(recent).collect()
}
