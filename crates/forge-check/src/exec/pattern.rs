//! `grep` enforcements (04.30–04.40), what a match of either pattern kind is, and their ratchet (04.24, 04.25).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use forge_core::fs::Content;
use forge_core::output::{Finding, Location};
use forge_core::template::Template;
use forge_packs::model::grep::{Grep, GrepPattern, LooksFor};
use forge_packs::model::items::Ratchet;

use super::{Done, Exec, Job};
use crate::outcome::{Candidate, Ran, RuleRun};

/// The findings in one text: per line, one per distinct message, at the line (04.30, 04.35).
fn scan(text: &str, patterns: &[GrepPattern], description: &str) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let messages = patterns.iter().filter_map(|p| {
            let caps = p.pattern.captures(line).filter(|caps| !p.leaves_out(caps))?;
            Some(p.message(&caps).unwrap_or_else(|| description.to_owned()))
        });
        let mut said = BTreeSet::new();
        let n = u32::try_from(i + 1).unwrap_or(u32::MAX);
        out.extend(messages.filter(|m| said.insert(m.clone())).map(|m| (n, m)));
    }
    out
}

/// Runs a `grep` enforcement on the job's files.
pub(crate) fn grep(exec: &Exec<'_>, job: &Job<'_>, g: &Grep) -> Done {
    let models = match &g.looks_for {
        LooksFor::Installs(..) => exec.catalog.command_models(),
        LooksFor::Patterns(_) => forge_guard::CommandModels::none(),
    };
    let cwd = exec.unit_dir(&job.unit.dir);
    let description = job.rule.description.as_str();
    let scan = |text: &str| match (&g.records, &g.looks_for) {
        (None, LooksFor::Patterns(patterns)) => scan(text, patterns, description),
        (None, LooksFor::Installs(..)) => Vec::new(), // refused at load: installs are of records
        (Some(records), looks_for) => {
            let asks = super::records::Asks { records, looks_for, description, models: &models, cwd: &cwd };
            super::records::scan(&asks, text)
        }
    };
    let Some(mode) = g.mode else {
        let hits = job.files.iter().filter_map(|f| Some((f, text(&exec.root.join(f))?)));
        return found(exec, job, hits.flat_map(|(f, text)| scan(&text).into_iter().map(|(n, m)| (f.clone(), n, m))));
    };
    // one message says how many there are (04.25), so it names none of them
    let says = match &g.looks_for {
        LooksFor::Patterns(patterns) => patterns.iter().find_map(|p| p.says.as_ref()).map(Template::to_string),
        LooksFor::Installs(..) => None,
    };
    counted(exec, job, mode, says.as_deref().unwrap_or(description), |text| scan(text).len())
}

/// The text of the file at `path`; none for a binary one.
pub(crate) fn text(path: &Path) -> Option<String> {
    let held = Content::read(path).held().filter(|h| !super::is_binary(h.bytes()))?;
    Some(String::from_utf8_lossy(held.bytes()).into_owned())
}

/// What the matches of a pattern are: a finding each, `(file, line, message)`.
pub(crate) fn found(exec: &Exec<'_>, job: &Job<'_>, hits: impl IntoIterator<Item = (String, u32, String)>) -> Done {
    let severity = super::rule_severity(job.rule);
    let at = |(file, line, m): (String, u32, String)| super::finding_at(&job.rule.id, severity, &file, Some(line), m);
    let found = super::candidates(hits.into_iter().map(at).collect(), |f| {
        exec.origin_by_file(f.location.as_ref().map(|l| l.path.as_str()))
    });
    Done::of(RuleRun::Ran(if found.is_empty() { Ran::Clean } else { Ran::Found(found) }))
}

/// The matches of a pattern counted, `count` in each text: before and after the change, over its files (04.24, 04.25); a
/// run without a change has no count to compare with (08.28).
pub(crate) fn counted(
    exec: &Exec<'_>,
    job: &Job<'_>,
    mode: Ratchet,
    message: &str,
    count: impl Fn(&str) -> usize,
) -> Done {
    let Some(change) = exec.coverage.change() else { return Done::of(RuleRun::NotApplicable) };
    let count = |text: Option<String>| text.map_or(0, |text| count(&text));
    let counts = |f: &String| {
        let before = count(change.base_copy(f).and_then(|p| text(&p)));
        (f.clone(), (before, count(text(&exec.root.join(f)))))
    };
    ratchet(exec, job, mode, message, &job.files.iter().map(counts).collect())
}

/// A ratchet over the change's files: the count before and after, one finding when it moved the wrong way, at the
/// first file whose count moved that way, the others related (04.24, 04.25).
fn ratchet(
    exec: &Exec<'_>,
    job: &Job<'_>,
    mode: Ratchet,
    message: &str,
    per_file: &BTreeMap<String, (usize, usize)>,
) -> Done {
    let before: usize = per_file.values().map(|(b, _)| b).sum();
    let after: usize = per_file.values().map(|(_, a)| a).sum();
    let wrong = match mode {
        Ratchet::NoIncrease => after > before,
        Ratchet::NoDecrease => after < before,
    };
    if !wrong {
        return Done::of(RuleRun::Ran(Ran::Clean));
    }
    let moved_wrong = |(b, a): &(usize, usize)| if mode == Ratchet::NoIncrease { a > b } else { a < b };
    let moved: Vec<&String> = per_file.iter().filter(|(_, counts)| moved_wrong(counts)).map(|(f, _)| f).collect();
    let mut finding =
        Finding::new(job.rule.id.clone(), super::rule_severity(job.rule), format!("{message} ({before} -> {after})"));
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
