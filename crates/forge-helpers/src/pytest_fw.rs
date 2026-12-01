//! pytest's filterwarnings turns a framework's next-version deprecations into errors
//! (`pytest_filterwarnings.py`). Arguments: `<entry> <dependency>`.
//!
//! Reads the pytest configuration pytest itself uses (the first place of the builtin data
//! `pytest`'s `config` that holds: pytest.ini, .pytest.ini, pyproject.toml with `[tool.pytest]`
//! or `[tool.pytest.ini_options]`, tox.ini with `[pytest]`, setup.cfg with `[tool:pytest]`) and
//! reports when its filterwarnings has neither `<entry>` nor a
//! bare "error". A project with no pytest configuration has nothing to report. In a change, a
//! configuration that already lacked the entry is the project's (the checker compares with the
//! base, §10.4).

use forge_core::Report;
use forge_core::builtin::{Builtin, BuiltinCtx};
use serde_json::Value;

use forge_packs::builtin_data::ConfigPlace;

use crate::util::{Change, Ini, at, could_not_run, get, obj, parse_toml, py_str, strip_script};

pub struct PytestFilterwarnings;

impl Builtin for PytestFilterwarnings {
    fn name(&self) -> &'static str {
        "pytest_filterwarnings"
    }

    fn run(&self, ctx: &BuiltinCtx, args: &[String]) -> Report {
        let (_, args) = strip_script(args);
        let mut r = Report::default();
        let (Some(entry), Some(dep)) = (args.first(), args.get(1)) else {
            r.notes.push(could_not_run(
                &ctx.rule,
                "the pytest filterwarnings check needs an entry and a dependency",
            ));
            return r;
        };
        let ch = Change::new(ctx);
        let places = match places(Some(&ctx.root)) {
            Ok(p) => p,
            Err(e) => {
                r.notes.push(could_not_run(&ctx.rule, e));
                return r;
            }
        };
        // no pytest configuration: nothing to hold to (adding one is the project's setup)
        let Some((path, entries)) = config(&ch, &places) else {
            return r;
        };
        let norm: Vec<String> = entries.iter().map(|e| e.replace(' ', "")).collect();
        if norm.contains(&entry.replace(' ', "")) || norm.iter().any(|e| e == "error") {
            return r;
        }
        r.findings.push(at(
            &ctx.rule,
            &path,
            0,
            format!("pytest filterwarnings has no \"{entry}\": {dep} deprecations only warn, so tests pass on code the next {dep} release breaks; add it"),
        ));
        r
    }
}

fn ini(ch: &Change, path: &str, section: &str) -> Option<Vec<String>> {
    let p = Ini::parse(&ch.now(path)?).ok()?;
    if !p.has_section(section) {
        return None;
    }
    Some(
        p.get(section, "filterwarnings")
            .unwrap_or_default()
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect(),
    )
}

/// What `forge_helper pytest_filterwarnings` reads (builtin data `pytest`,
/// `packs/python/pytest/builtins/pytest.yaml`).
#[derive(serde::Deserialize)]
struct PytestData {
    /// Where pytest reads its settings, in its order.
    config: Vec<ConfigPlace>,
}

/// Where pytest reads its settings, in its order (the builtin data `pytest`'s `config`).
pub fn places(root: Option<&std::path::Path>) -> Result<Vec<ConfigPlace>, String> {
    let d: PytestData = forge_packs::builtin_data::read("pytest", root)?;
    Ok(d.config)
}

fn toml(ch: &Change, path: &str, table: &str) -> Option<Vec<String>> {
    let doc = parse_toml(&ch.now(path)?).ok()?;
    let mut v = obj(Some(&doc));
    let mut parts = table.split('.').peekable();
    while let Some(k) = parts.next() {
        match get(v, k) {
            Some(Value::Object(m)) => v = m,
            _ => return None,
        }
        if parts.peek().is_none() {
            break;
        }
    }
    let pytest = v;
    // pytest 9 reads [tool.pytest] itself, older versions [tool.pytest.ini_options]
    let opts = if pytest.contains_key("ini_options") {
        obj(pytest.get("ini_options"))
    } else {
        pytest
    };
    let items: Vec<String> = match opts.get("filterwarnings") {
        None => vec![],
        Some(Value::Array(a)) => a.iter().map(py_str).collect(),
        Some(v) => py_str(v).lines().map(str::to_owned).collect(),
    };
    Some(
        items
            .iter()
            .map(|x| x.trim().to_owned())
            .filter(|x| !x.is_empty())
            .collect(),
    )
}

/// The pytest configuration pytest reads, and its filterwarnings entries; `None` without one.
fn config(ch: &Change, places: &[ConfigPlace]) -> Option<(String, Vec<String>)> {
    for p in places {
        if !ch.exists(&p.file) {
            continue;
        }
        let found = match (&p.section, &p.table) {
            (Some(s), _) if p.always => Some(ini(ch, &p.file, s).unwrap_or_default()),
            (Some(s), _) => ini(ch, &p.file, s),
            (None, Some(t)) => toml(ch, &p.file, t),
            (None, None) => None,
        };
        if let Some(e) = found {
            return Some((p.file.clone(), e));
        }
    }
    None
}
