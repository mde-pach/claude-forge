//! `grep` enforcements (04.30–04.42) and the ratchet of either pattern kind (04.24, 04.25).

use std::collections::{BTreeMap, BTreeSet};

use forge_core::fs::Content;
use forge_core::output::{Finding, Location, Severity};
use forge_packs::model::grep::{Grep, GrepPattern};
use forge_packs::model::items::PatternMode;

use super::{Done, Exec, Job};
use crate::outcome::{Candidate, Ran, RuleRun};

/// The findings in one text: per line, one per distinct message, at the line (04.30, 04.35).
fn scan(text: &str, patterns: &[GrepPattern], description: &str) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let messages = patterns.iter().filter_map(|p| {
            let caps = p.pattern.captures(line).filter(|caps| !p.leaves_out(caps))?;
            Some(p.message(&caps, None).unwrap_or_else(|| description.to_owned()))
        });
        let mut said = BTreeSet::new();
        let n = u32::try_from(i + 1).unwrap_or(u32::MAX);
        out.extend(messages.filter(|m| said.insert(m.clone())).map(|m| (n, m)));
    }
    out
}

/// Runs a `grep` enforcement on the job's files.
pub(crate) fn grep(exec: &Exec<'_>, job: &Job<'_>, g: &Grep) -> Done {
    let models = match &g.records {
        Some(r) if r.installs.is_some() => exec.catalog.command_models(),
        _ => forge_guard::CommandModels::none(),
    };
    let cwd = exec.unit_dir(&job.unit.dir);
    let description = job.rule.description.as_str();
    let asks = g.records.as_ref().map(|records| super::records::Asks {
        records,
        patterns: &g.patterns,
        description,
        models: &models,
        cwd: &cwd,
    });
    run(exec, job, g.mode, |text| match &asks {
        Some(a) => super::records::scan(a, text),
        None => scan(text, &g.patterns, description),
    })
}

/// The driver both pattern kinds share: `forbid` gives a finding per match in the job's files; a ratchet with no
/// change is not applicable (08.28); with a change it compares the per-file counts before and after (04.24, 04.25,
/// 04.30). `scan` gives each match's line and message.
pub(crate) fn run(
    exec: &Exec<'_>,
    job: &Job<'_>,
    mode: PatternMode,
    scan: impl Fn(&str) -> Vec<(u32, String)>,
) -> Done {
    let read = |path: &std::path::Path| {
        let held = Content::read(path).held().filter(|h| !super::is_binary(h.bytes()))?;
        Some(String::from_utf8_lossy(held.bytes()).into_owned())
    };
    let severity = super::rule_severity(job.rule);
    match (mode, exec.coverage.change()) {
        (PatternMode::Forbid, _) => {
            let at = |f: &String, (line, m): (u32, String)| super::finding_at(&job.rule.id, severity, f, Some(line), m);
            let texts = job.files.iter().filter_map(|f| Some((f, read(&exec.root.join(f))?)));
            let findings = texts.flat_map(|(f, text)| scan(&text).into_iter().map(move |hit| at(f, hit))).collect();
            let found =
                super::candidates(findings, |f| exec.origin_by_file(f.location.as_ref().map(|l| l.path.as_str())));
            Done::of(RuleRun::Ran(if found.is_empty() { Ran::Clean } else { Ran::Found(found) }))
        }
        (PatternMode::NoIncrease | PatternMode::NoDecrease, None) => Done::of(RuleRun::NotApplicable),
        (mode, Some(change)) => {
            let count = |t: Option<String>| t.map_or(0, |t| scan(&t).len());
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

/// A ratchet over the change's files: the count before and after, one finding when it moved the wrong way, at the
/// first file whose count moved that way, the others related (04.24, 04.25).
fn ratchet(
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
    let moved_wrong = |(b, a): &(usize, usize)| if mode == PatternMode::NoIncrease { a > b } else { a < b };
    let moved: Vec<&String> = per_file.iter().filter(|(_, counts)| moved_wrong(counts)).map(|(f, _)| f).collect();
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
