//! `grep` enforcements (04.30–04.42) and the ratchet of either pattern kind (04.24, 04.25).

use std::collections::{BTreeMap, BTreeSet};

use fancy_regex::{Captures, Regex, RegexBuilder};
use forge_core::output::{Finding, Location, Severity};
use forge_packs::model::items::{Grep, PatternMode};
use serde::Deserialize;
use serde_json::Value;

use super::{Done, Exec, Job};
use crate::outcome::{Candidate, Ran, RuleRun, Skip};

/// One written `patterns` entry (04.33–04.36).
#[derive(Debug, Clone, Deserialize)]
struct Entry {
    pattern: String,
    #[serde(default)]
    rows: Option<BTreeMap<String, Value>>,
    says: Option<String>,
    unless: Option<Unless>,
    at: Option<usize>,
}

/// An entry's `unless` (04.36).
#[derive(Debug, Clone, Deserialize)]
struct Unless {
    group: usize,
    field: Option<String>,
    matches: Option<String>,
    rows: Option<BTreeMap<String, Value>>,
}

/// The fields of a `grep` enforcement this executor reads.
#[derive(Debug, Clone, Default, Deserialize)]
struct Options {
    pattern: Option<String>,
    #[serde(default)]
    patterns: Vec<Entry>,
    #[serde(default)]
    ignore_case: bool,
    says: Option<String>,
    records: Option<String>,
    #[serde(default)]
    key: Vec<String>,
    after: Option<super::records::After>,
    installs: Option<super::records::Installs>,
}

/// One pattern ready to match: rendered for its record, compiled.
pub(crate) struct Compiled {
    pub(crate) regex: Regex,
    says: Option<String>,
    /// The record it was rendered for: its key and fields.
    record: Option<(String, Value)>,
    unless: Option<(usize, UnlessTest)>,
    pub(crate) at: Option<usize>,
}

enum UnlessTest {
    Matches(Regex),
    /// The group equals one of these values.
    OneOf(BTreeSet<String>),
}

/// Whether a record's fields pass `rows` (04.34).
fn selects(rows: &BTreeMap<String, Value>, fields: &Value) -> bool {
    rows.iter().all(|(field, test)| {
        let v = fields.get(field).unwrap_or(&Value::Null);
        match test {
            Value::Object(o) if o.contains_key("not") => o.get("not") != Some(v),
            Value::Object(o) if o.contains_key("present") => o.get("present") == Some(&Value::Bool(!v.is_null())),
            Value::Array(items) => items.contains(v),
            other => other == v,
        }
    })
}

fn scalar(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// `{key}` and `{<field>}` of a record in `text`, each value passed through `escape`.
fn render(text: &str, key: &str, fields: &Value, escape: impl Fn(&str) -> String) -> String {
    let mut out = text.replace("{key}", &escape(key));
    if let Value::Object(map) = fields {
        for (k, v) in map {
            if let Some(s) = scalar(v) {
                out = out.replace(&format!("{{{k}}}"), &escape(&s));
            }
        }
    }
    out
}

fn regex_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if "\\.+*?()|[]{}^$#&-~".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn compile(pattern: &str, ignore_case: bool) -> Result<Regex, String> {
    RegexBuilder::new(pattern).case_insensitive(ignore_case).build().map_err(|e| e.to_string())
}

/// The patterns of the enforcement, each rendered once per selected record.
fn patterns(exec: &Exec<'_>, g: &Grep, o: &Options) -> Result<Vec<Compiled>, String> {
    let table = g.table.as_ref().and_then(|t| exec.catalog.data(t));
    let mut out = Vec::new();
    if let Some(p) = &o.pattern {
        out.push(Compiled {
            regex: compile(p, o.ignore_case)?,
            says: o.says.clone(),
            record: None,
            unless: None,
            at: None,
        });
    }
    for e in &o.patterns {
        let records: Vec<(String, Value)> = match (&e.rows, table) {
            (Some(rows), Some(t)) => {
                t.entries.iter().filter(|(_, f)| selects(rows, f)).map(|(k, f)| (k.clone(), f.clone())).collect()
            }
            _ => vec![],
        };
        let unless = |record: Option<&(String, Value)>| -> Result<Option<(usize, UnlessTest)>, String> {
            let Some(u) = &e.unless else { return Ok(None) };
            if let Some(m) = &u.matches {
                return Ok(Some((u.group, UnlessTest::Matches(compile(m, o.ignore_case)?))));
            }
            let _ = record;
            let values = table
                .map(|t| {
                    t.entries
                        .iter()
                        .filter(|(_, f)| u.rows.as_ref().is_none_or(|r| selects(r, f)))
                        .filter_map(|(k, f)| match &u.field {
                            Some(field) => f.get(field).and_then(scalar),
                            None => Some(k.clone()),
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(Some((u.group, UnlessTest::OneOf(values))))
        };
        if e.rows.is_some() {
            for record in records {
                let p = render(&e.pattern, &record.0, &record.1, regex_escape);
                out.push(Compiled {
                    regex: compile(&p, o.ignore_case)?,
                    says: e.says.clone().or_else(|| o.says.clone()),
                    unless: unless(Some(&record))?,
                    record: Some(record),
                    at: e.at,
                });
            }
        } else {
            out.push(Compiled {
                regex: compile(&e.pattern, o.ignore_case)?,
                says: e.says.clone().or_else(|| o.says.clone()),
                unless: unless(None)?,
                record: None,
                at: e.at,
            });
        }
    }
    Ok(out)
}

/// The message of a match (04.35).
pub(crate) fn message(c: &Compiled, caps: &Captures<'_, str>, description: &str) -> String {
    let Some(says) = &c.says else {
        return description.to_owned();
    };
    let mut text = match &c.record {
        Some((k, f)) => render(says, k, f, str::to_owned),
        None => says.clone(),
    };
    for i in (0..caps.len()).rev() {
        let value = caps.get(i).map_or("", |m| m.as_str());
        text = text.replace(&format!("{{{i}}}"), value);
    }
    text
}

pub(crate) fn dropped(c: &Compiled, caps: &Captures<'_, str>) -> bool {
    let Some((group, test)) = &c.unless else {
        return false;
    };
    let Some(m) = caps.get(*group) else {
        return false;
    };
    match test {
        UnlessTest::Matches(re) => re.is_match(m.as_str()).unwrap_or(false),
        UnlessTest::OneOf(values) => values.contains(m.as_str()),
    }
}

/// The findings in one text: per line, one per distinct message, at the line (04.30, 04.35).
fn scan(text: &str, compiled: &[Compiled], description: &str) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let mut said = BTreeSet::new();
        for c in compiled {
            let Ok(Some(caps)) = c.regex.captures(line) else {
                continue;
            };
            if dropped(c, &caps) {
                continue;
            }
            let _ = c.at;
            let m = message(c, &caps, description);
            if said.insert(m.clone()) {
                out.push((u32::try_from(i + 1).unwrap_or(u32::MAX), m));
            }
        }
    }
    out
}

/// Runs a `grep` enforcement on the job's files.
pub(crate) fn grep(exec: &Exec<'_>, job: &Job<'_>, g: &Grep) -> Done {
    let options: Options = match serde_json::from_value(g.options.value().clone()) {
        Ok(o) => o,
        Err(e) => return Done::skipped(Skip::DoesNotCompile(e.to_string())),
    };
    let compiled = match patterns(exec, g, &options) {
        Ok(c) => c,
        Err(e) => return Done::skipped(Skip::DoesNotCompile(e)),
    };
    let syntax = match options.records.as_deref().map(|name| record_syntax(exec, name)).transpose() {
        Ok(s) => s,
        Err(e) => return Done::skipped(Skip::DoesNotCompile(e)),
    };
    let models = match &syntax {
        Some(_) if options.installs.is_some() => match forge_guard::CommandModels::from_catalog(exec.catalog) {
            Ok(m) => m,
            Err(e) => return Done::skipped(Skip::DoesNotCompile(e.to_string())),
        },
        _ => forge_guard::CommandModels::none(),
    };
    let cwd = exec.unit_dir(&job.unit.dir);
    let asks = syntax.as_ref().map(|syntax| super::records::Asks {
        syntax,
        keys: &options.key,
        after: options.after.as_ref(),
        installs: options.installs.as_ref(),
        models: &models,
        cwd: &cwd,
    });
    let scan = |text: &str, compiled: &[Compiled], description: &str| match &asks {
        // A record syntax that reads nothing gives nothing; its patterns compiled already.
        Some(a) => super::records::scan(a, text, compiled, description).unwrap_or_default(),
        None => scan(text, compiled, description),
    };
    let read = |path: &std::path::Path| {
        std::fs::read(path).ok().filter(|b| !super::is_binary(b)).map(|b| String::from_utf8_lossy(&b).into_owned())
    };
    let severity = super::rule_severity(job.rule);
    let description = job.rule.description.as_str();
    let listed = exec.policy.ratchet_matches == crate::policy::RatchetMatches::ListedAsAdvice;
    match (g.mode, exec.coverage.change(), listed) {
        (PatternMode::Forbid, _, _) | (PatternMode::NoIncrease, None, true) => {
            let severity = if g.mode == PatternMode::Forbid { severity } else { Severity::Advice };
            let mut findings = Vec::new();
            for f in &job.files {
                let Some(text) = read(&exec.root.join(f)) else {
                    continue;
                };
                for (line, m) in scan(&text, &compiled, description) {
                    findings.push(super::finding_at(&job.rule.id, severity, f, Some(line), m));
                }
            }
            let found =
                super::candidates(findings, |f| exec.origin_by_file(f.location.as_ref().map(|l| l.path.as_str())));
            Done::of(RuleRun::Ran(if found.is_empty() { Ran::Clean } else { Ran::Found(found) }))
        }
        (PatternMode::NoIncrease | PatternMode::NoDecrease, None, _) => Done::of(RuleRun::NotApplicable),
        (mode, Some(change), _) => {
            let count = |t: Option<String>| t.map_or(0, |t| scan(&t, &compiled, description).len());
            let per_file = job
                .files
                .iter()
                .map(|f| {
                    let now = count(read(&exec.root.join(f)));
                    let before = count(change.base_copy(f).and_then(|p| read(&p)));
                    (f.clone(), (before, now))
                })
                .collect();
            ratchet(exec, job, mode, &per_file, severity)
        }
    }
}

/// The record syntax of the data `name` (04.38).
fn record_syntax(exec: &Exec<'_>, name: &str) -> Result<super::records::Syntax, String> {
    let data = exec.catalog.all_data().find(|d| d.name.as_str() == name).ok_or_else(|| format!("no data {name}"))?;
    let entries = data.entries.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    super::records::Syntax::of(&entries)
}

/// A ratchet over the change's files: the count before and after, one finding when it moved the wrong way, at the
/// first file whose count moved that way, the others related (04.24, 04.25).
pub(crate) fn ratchet(
    exec: &Exec<'_>,
    job: &Job<'_>,
    mode: PatternMode,
    per_file: &BTreeMap<String, (usize, usize)>,
    severity: Severity,
) -> Done {
    let before: usize = per_file.values().map(|(b, _)| b).sum();
    let after: usize = per_file.values().map(|(_, a)| a).sum();
    let wrong = match mode {
        PatternMode::NoIncrease => after > before,
        PatternMode::NoDecrease => after < before,
        PatternMode::Forbid => false,
    };
    if !wrong {
        return Done::of(RuleRun::Ran(Ran::Clean));
    }
    let moved: Vec<&String> = per_file
        .iter()
        .filter(|(_, (b, a))| match mode {
            PatternMode::NoIncrease => a > b,
            _ => a < b,
        })
        .map(|(f, _)| f)
        .collect();
    let mut finding =
        Finding::new(job.rule.id.clone(), severity, format!("{} ({before} -> {after})", job.rule.description));
    let mut paths = moved.into_iter();
    if let Some(first) = paths.next() {
        finding = finding.at(Location::file(first.clone()));
    }
    for p in paths {
        finding = finding.also(Location::file(p.clone()));
    }
    let origin = exec.self_origin();
    Done::of(RuleRun::Ran(Ran::Found(vec![Candidate { finding, origin }])))
}
