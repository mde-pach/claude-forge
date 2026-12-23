//! PyPI: a new dependency, looked up on PyPI.

use forge_core::toml_doc;
use forge_sdk::action::NewDependency;
use forge_sdk::version::{Requirement, pep503};
use serde_json::{Map, Value};

use super::{Declared, Run, date_of, parse_iso8601};
use crate::support::ExtError;

/// A value as a list: an array's items, a single value alone.
fn items(v: Option<&Value>) -> Vec<&Value> {
    match v {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(v) => vec![v],
        None => Vec::new(),
    }
}

/// Whether a private index, or a source that is no index, serves `dep`, declared in the pyproject.toml `doc`: its
/// requirement or its table names one, or `[tool.uv.sources]` does.
fn private(doc: &Value, dep: &NewDependency) -> bool {
    let explicit = |list: Option<&Value>, mark: (&str, Value)| -> Vec<Value> {
        let marked = items(list).into_iter().filter(|i| i.get(mark.0) == Some(&mark.1));
        marked.filter_map(|i| i.get("name").cloned()).collect()
    };
    let served = |spec: &Value, index: &str, private: &[Value]| {
        items(Some(spec)).into_iter().filter_map(Value::as_object).any(|s| {
            s.get(index).is_some_and(|i| private.contains(i))
                || ["path", "git", "url", "workspace"].iter().any(|k| s.contains_key(*k))
        })
    };
    let uv = &doc["tool"]["uv"];
    let sources = uv["sources"].as_object().into_iter().flatten().filter(|(name, _)| pep503(name) == dep.name);
    dep.value.as_str().and_then(Requirement::parse).is_some_and(|r| r.is_direct())
        || served(&dep.value, "source", &explicit(doc["tool"]["poetry"].get("source"), ("priority", "explicit".into())))
        || sources.into_iter().any(|(_, s)| served(s, "index", &explicit(uv.get("index"), ("explicit", true.into()))))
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

/// Looks a new dependency up, unless PyPI does not serve it.
pub(super) fn look_up(run: &mut Run<'_>, declared: &Declared<'_>) -> Result<(), ExtError> {
    let dep = declared.first;
    let manifest = run.call.read(&dep.file)?.and_then(|t| toml_doc::parse(&t).ok()).unwrap_or_default();
    if declared.all().any(|d| private(&manifest, d)) {
        return Ok(());
    }
    let name = &dep.written;
    let url = format!("{}/pypi/{name}/json", run.base);
    run.look_up(&url, dep, (name, "PyPI"), |doc, run| pypi_findings(&pypi_facts(doc), name, run));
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
