//! `settings` enforcements (04.49–04.55, 04.128): the project's configuration files read by format, and the values at
//! key paths checked.
//!
//! Two kinds of check: a **`never`** compares each changed file with its base copy (04.51, 04.52); a **`must`** is
//! asked of each file now and at its base, and what fails now and did not at the base, or fails in a file the change
//! created, is the change's (04.53, 04.128). Findings are taken as they are (self-attributed, 08.48). The engine knows
//! formats, paths and tests; which files, keys and values matter is the rule's.

mod entries;
mod hit;
mod must;
mod never;
mod tree;
mod versions;

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::path::Path;

use forge_core::ids::ToolId;
use forge_core::output::{self, Finding, Note, Severity};
use forge_packs::model::settings::{Check, Place, Places, SettingHole, SettingWord, Settings, Test};
use forge_packs::model::values::DataFormat;
use forge_tools::config::{self, Location, ProjectFiles};

use self::hit::{Hit, line, texts_at};
use self::tree::{Loaded, Side, SideFiles, Tree};
use super::{Done, Exec, Job};
use crate::change::Coverage;
use crate::outcome::{Candidate, Part, Ran, RuleRun};
use crate::tools::ToolBench;

/// One run of an enforcement over the tree.
struct Eval<'t> {
    tree: &'t Tree<'t>,
    settings: &'t Settings,
    severity: Severity,
    /// The files its places name, each with its place: every literal one, and those a glob matches (04.50).
    files: Vec<(String, Place)>,
    findings: Vec<Finding>,
    notes: Vec<Note>,
    /// Files already said not to parse.
    broken: BTreeSet<String>,
    /// The places of the rule's earlier `settings` enforcements, which say their files do not parse.
    said_elsewhere: Vec<Place>,
}

/// Runs a `settings` enforcement.
pub(crate) fn run(exec: &Exec<'_>, job: &Job<'_>, settings: &Settings) -> Done {
    let tree = Tree { exec, job };
    let mut eval = Eval {
        tree: &tree,
        settings,
        severity: super::rule_severity(job.rule),
        files: files(&tree, &places_of(exec, settings)),
        findings: Vec::new(),
        notes: Vec::new(),
        broken: BTreeSet::new(),
        said_elsewhere: earlier_places(exec, job),
    };
    for c in &settings.checks {
        match &c.test {
            // the full report has no base to compare with
            Test::Never(never) if !tree.exec.whole() => eval.never(c, never),
            Test::Never(_) => {}
            Test::Must { must, missing_fails } => eval.must(c, must, *missing_fails),
        }
    }
    let Eval { findings, notes, .. } = eval;
    let origin = exec.self_origin();
    let candidates: Vec<Candidate> = findings.into_iter().map(|finding| Candidate { finding, origin }).collect();
    let mut done = Done::of(RuleRun::Ran(if candidates.is_empty() { Ran::Clean } else { Ran::Found(candidates) }));
    done.notes = notes.into_iter().map(|n| n.about(&job.rule.id)).collect();
    done
}

/// Whether the change holds the config a `must` on a tool reads for the unit at `dir`, now or at the base: it may be in
/// a directory above it, out of the unit's files (04.50).
pub(crate) fn config_changed(
    settings: &Settings,
    tools: &ToolBench<'_>,
    root: &Path,
    coverage: &Coverage,
    dir: &str,
) -> bool {
    let Some(tool) = settings.unit_config() else { return false };
    let read = |side| config::location(tools.catalog().tool(tool)?, &SideFiles { root, coverage, side }, dir);
    [Side::Now, Side::Base].into_iter().filter_map(read).any(|found| coverage.is_changed(&found.file))
}

/// The places of an enforcement: its files, or its tool's configuration files, in any directory of the unit.
fn places_of(exec: &Exec<'_>, settings: &Settings) -> Vec<Place> {
    let place =
        |l: &Location| Place { file: l.anywhere.clone(), format: format_of(l.format), key: l.within.settings() };
    match &settings.places {
        Places::Files(files) | Places::FirstExisting(files) => files.clone(),
        Places::Tool(tool) => {
            let config = exec.tools.catalog().tool(tool).and_then(|s| s.config.as_ref());
            config.into_iter().flat_map(|c| &c.files).map(place).collect()
        }
    }
}

/// The format of a tool's configuration file: text where no entry names it (a module).
fn format_of(format: Option<DataFormat>) -> DataFormat {
    format.unwrap_or(DataFormat::Text)
}

/// The places of the `settings` enforcements of the job's rule before the job's own.
fn earlier_places(exec: &Exec<'_>, job: &Job<'_>) -> Vec<Place> {
    let Part::Enforcement(own) = job.part else {
        return Vec::new();
    };
    let before = &job.rule.enforce[..own.min(job.rule.enforce.len())];
    before.iter().filter_map(|e| e.settings()).flat_map(|s| places_of(exec, s)).collect()
}

/// The files `places` name (repository-relative), each once per place: a file may hold several (pyproject.toml's
/// tables).
fn files(tree: &Tree<'_>, places: &[Place]) -> Vec<(String, Place)> {
    let mut out: Vec<(String, Place)> = Vec::new();
    let mut push = |f: String, p: &Place| {
        if !out.iter().any(|(g, q)| *g == f && q == p) {
            out.push((f, p.clone()));
        }
    };
    for p in places.iter().filter(|p| p.file.is_literal()) {
        push(tree.repo(p.file.as_str()), p);
    }
    for c in tree.candidates() {
        let rel = tree.job.unit.relative(&c);
        for p in places.iter().filter(|p| !p.file.is_literal() && p.file.is_match(&rel)) {
            push(c.clone(), p);
        }
    }
    out
}

impl Eval<'_> {
    /// The first of `first_existing` that exists on `side`.
    fn first(&self, side: Side) -> Option<&(String, Place)> {
        self.files.iter().find(|(f, _)| self.tree.files(side).is_file(f))
    }

    /// A file read at its place on `side`.
    fn load(&self, side: Side, file: &str, place: &Place) -> Loaded {
        self.tree.load(side, file, place.format, place.key.as_ref())
    }

    /// The file `tool` reads its settings from in the unit, on a side (06.57).
    fn configured(&self, tool: &ToolId, side: Side) -> Option<Loaded> {
        let (tree, exec) = (self.tree, self.tree.exec);
        let found = config::location(exec.tools.catalog().tool(tool)?, &tree.files(side), &tree.job.unit.dir)?;
        Some(tree.load(side, &found.file, format_of(found.format), found.within.settings().as_ref()))
    }

    /// A changed file that no longer parses (04.55), said once.
    fn unparsed(&mut self, l: &Loaded) {
        let Some(e) = &l.error else { return };
        let rel = self.tree.job.unit.relative(&l.path);
        let said = |p: &Place| p.file.is_match(&rel) || p.file.as_str().trim_start_matches("**/") == rel;
        if self.said_elsewhere.iter().any(said) || !self.broken.insert(l.path.clone()) {
            return;
        }
        let first = e.lines().next().unwrap_or(e);
        self.findings.push(
            Finding::new(self.tree.job.rule.id.clone(), self.severity, format!("cannot be parsed ({first})"))
                .at(output::Location::file(l.path.clone())),
        );
    }

    /// The finding of `h` about `l` (04.55): at the key's or entry's line, the whole file when it lacks it.
    fn finding(&self, c: &Check, l: &Loaded, h: &Hit) -> Finding {
        let word = |word: &SettingWord| -> Cow<'_, str> {
            match word {
                SettingWord::File => l.path.as_str().into(),
                SettingWord::Table => l.shown_table().into(),
                SettingWord::Entry => h.entry.as_ref().map_or("", |(shown, _)| shown.as_str()).into(),
                word => h.vars.get(word).map_or("", String::as_str).into(),
            }
        };
        let message = c.says.fill(|hole| match hole {
            SettingHole::Word(w) => word(w),
            SettingHole::Captured(n) => h.caps.get(n - 1).map_or("", String::as_str).into(),
            SettingHole::EntryAt(path) => h.entry.as_ref().map_or_else(String::new, |(_, v)| texts_at(path, v)).into(),
        });
        let location = match line(l, h) {
            Some(n) => output::Location::line(l.path.clone(), n),
            None => output::Location::file(l.path.clone()),
        };
        Finding::new(self.tree.job.rule.id.clone(), self.severity, message).at(location)
    }
}
