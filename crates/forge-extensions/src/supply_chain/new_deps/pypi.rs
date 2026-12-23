//! PyPI: the names a changed `pyproject.toml` gains, looked up on PyPI.

use std::collections::{BTreeMap, HashSet};

use forge_core::keypath::{KeyPath, Match, Segments};
use forge_core::toml_doc;
use forge_sdk::version::{Requirement, pep503};
use serde_json::{Map, Value};

use super::{Run, changed_named, date_of, parse_iso8601, table};
use crate::support::ExtError;

/// pyproject.toml's keys holding lists of PEP 508 requirement strings (`*`: every entry of a table).
const REQUIREMENT_KEYS: &[&str] =
    &["project.dependencies", "project.optional-dependencies.*", "dependency-groups.*", "tool.uv.dev-dependencies"];

/// pyproject.toml's keys holding Poetry's name → constraint tables (`python` is no dependency).
const CONSTRAINT_KEYS: &[&str] =
    &["tool.poetry.dependencies", "tool.poetry.dev-dependencies", "tool.poetry.group.*.dependencies"];

/// The names a constraint table holds that are no package.
const NOT_PACKAGES: &[&str] = &["python"];

/// The values at each of `keys` in a document.
fn at_keys(doc: &Value, keys: &[&str]) -> Vec<Match> {
    let paths = keys.iter().map(|k| KeyPath::parse(k).expect("a key path"));
    paths.flat_map(|p| p.matches(doc)).collect()
}

/// A value as a list: an array's items, a single value alone.
fn items(v: Option<&Value>) -> Vec<&Value> {
    match v {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(v) => vec![v],
        None => Vec::new(),
    }
}

/// Poetry's constraint tables of a pyproject.toml, each at its key.
fn constraint_tables(doc: &Value) -> Vec<(Segments, Map<String, Value>)> {
    let found = at_keys(doc, CONSTRAINT_KEYS).into_iter();
    found.filter_map(|m| Some((Segments::new(&m.keys), m.value.as_object()?.clone()))).collect()
}

/// Normalised names a private index (or a source that is not an index) serves.
fn private(doc: &Value) -> HashSet<String> {
    let mut out = HashSet::new();
    let Value::Object(root) = doc else { return out };
    let tool = table(root, "tool");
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
                out.insert(pep503(name));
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
    for (_, t) in constraint_tables(doc) {
        for (name, spec) in &t {
            for s in items(Some(spec)) {
                if let Value::Object(s) = s
                    && (s.get("source").is_some_and(|x| sources.contains(&x))
                        || ["path", "git", "url"].iter().any(|k| s.contains_key(*k)))
                {
                    out.insert(pep503(name));
                }
            }
        }
    }
    out
}

/// Where a pyproject.toml declares a dependency: a key, or an item of the list there.
type Place = (Segments, Option<usize>);

/// The dependencies of a pyproject.toml, by name as written, each where it is declared first (a requirement naming
/// its source is not looked up).
fn py_deps(doc: Option<&Value>) -> BTreeMap<String, Place> {
    let mut out = BTreeMap::new();
    let Some(doc) = doc else { return out };
    for m in at_keys(doc, REQUIREMENT_KEYS) {
        let key = Segments::new(&m.keys);
        for (i, v) in m.value.as_array().into_iter().flatten().enumerate() {
            if let Some(r) = v.as_str().and_then(Requirement::parse).filter(|r| !r.is_direct()) {
                out.entry(r.name).or_insert((key.clone(), Some(i)));
            }
        }
    }
    for (key, t) in constraint_tables(doc) {
        for name in t.keys().filter(|k| !NOT_PACKAGES.contains(&pep503(k).as_str())) {
            out.entry(name.clone()).or_insert((key.child(name), None));
        }
    }
    out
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
        let Ok(now) = toml_doc::parse(&text) else {
            continue;
        };
        let base = run.call.before(path)?.and_then(|t| toml_doc::parse(&t).ok());
        let then: HashSet<String> = py_deps(base.as_ref()).keys().map(|n| pep503(n)).collect();
        let skip = private(&now);
        for (name, (key, item)) in py_deps(Some(&now)) {
            let normal = pep503(&name);
            if then.contains(&normal) || skip.contains(&normal) {
                continue;
            }
            let line = toml_doc::line_of(&text, &key, item).unwrap_or(0);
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
            run.cooldown_days()
        )
    });
    yanked.into_iter().chain(recent).collect()
}
