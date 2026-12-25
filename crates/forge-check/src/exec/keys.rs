//! `keys` enforcements (04.49–04.55, 04.128): configuration files read by format, values asserted at key paths.
//!
//! Two kinds of operation: the **comparisons** compare each changed file with its base copy (04.51, 04.52); the
//! **requirements** are asked of each file now and at its base, and what fails now and did not at the base, or
//! fails in a file the change created, is the change's (04.53, 04.128). Findings are taken as they are
//! (self-attributed, 08.48). The engine knows formats, paths and operations; which files, keys and values matter is
//! the rule's.

mod compare;
mod doc;
mod ops;
mod require;
mod tree;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use forge_core::ids::ToolId;
use forge_core::keypath::Segments;
use forge_core::output::{self, Finding, Note, Severity};
use forge_packs::model::keys::{KeyAssert, KeyCheck, KeyHole, KeyPlaces, KeyWord, Keys, KeysFile, Pick};
use forge_packs::model::setup::SetValues;
use forge_packs::model::values::DataFormat;
use forge_tools::config::{self, Location};
use serde_json::Value;

use self::doc::line;
use self::ops::{Hit, Loaded};
use self::tree::{Side, SideFiles, Tree, holds};
use super::{Done, Exec, Job};
use crate::change::Coverage;
use crate::outcome::{Candidate, Ran, RuleRun};
use crate::tools::Tools;

/// Whether the assertion's precondition (`if`) holds on a document.
fn precondition(k: &KeyAssert, doc: &Value) -> bool {
    k.if_.as_ref().is_none_or(|c| ops::has_any(c, doc))
}

/// What judging gave.
#[derive(Default)]
struct Out {
    findings: Vec<Finding>,
    notes: Vec<Note>,
    /// Files already said not to parse.
    broken: BTreeSet<String>,
    /// The places of the rule's earlier `keys` enforcements, which say their files do not parse.
    said_elsewhere: Vec<KeysFile>,
}

/// One run of an enforcement over the tree.
struct Eval<'t> {
    tree: &'t Tree<'t>,
    keys: &'t Keys,
    severity: Severity,
    /// The setup action's value of each key it sets, by the key's whole path (`{setup}`, a `version-at-least` without
    /// `version`).
    setup: BTreeMap<Segments, String>,
    out: Out,
}

/// Runs a `keys` enforcement.
pub(crate) fn run(exec: &Exec<'_>, job: &Job<'_>, keys: &Keys) -> Done {
    let all_places = places_of(exec, keys);
    let tree = Tree { exec, job };
    // a file another `keys` enforcement of the rule reads before this one says it cannot be parsed there
    let said_elsewhere = earlier_places(exec, job);
    let mut eval = Eval {
        tree: &tree,
        keys,
        severity: super::rule_severity(job.rule),
        setup: setup_values(exec, keys),
        out: Out { broken: BTreeSet::new(), said_elsewhere, ..Out::default() },
    };
    let files = eval.files(&all_places);
    for (i, a) in keys.asserts.iter().enumerate() {
        let own;
        let files: &[(String, KeysFile)] = match &a.file {
            Some(f) => {
                own = [(tree.repo(f.file.as_str()), f.clone())];
                &own
            }
            None => &files,
        };
        match &a.check {
            KeyCheck::Compare(op) if !tree.whole() => eval.compare(a, op, files),
            KeyCheck::Compare(_) => {}
            KeyCheck::Require(req) => eval.require(i, a, req, files),
        }
    }
    let Out { findings, notes, .. } = eval.out;
    let origin = exec.self_origin();
    let candidates: Vec<Candidate> = findings.into_iter().map(|finding| Candidate { finding, origin }).collect();
    let mut done = Done::of(RuleRun::Ran(if candidates.is_empty() { Ran::Clean } else { Ran::Found(candidates) }));
    done.notes = notes.into_iter().map(|n| n.about(&job.rule.id)).collect();
    done
}

/// Whether the change holds the config a `pick: first` reads for the unit at `dir`, now or at the base: it may be in a
/// directory above it, out of the unit's files (04.50).
pub(crate) fn config_changed(keys: &Keys, tools: &dyn Tools, root: &Path, coverage: &Coverage, dir: &str) -> bool {
    let Some(tool) = keys.unit_config() else { return false };
    let read = |side| config::location(tools.spec(tool)?, &SideFiles { root, coverage, side }, dir);
    [Side::Now, Side::Base].into_iter().filter_map(read).any(|found| coverage.is_changed(&found.file))
}

/// The places of a `keys` enforcement: its `files`, or its tool's configuration locations.
fn places_of(exec: &Exec<'_>, keys: &Keys) -> Vec<KeysFile> {
    match &keys.places {
        KeyPlaces::Files(files) => files.clone(),
        KeyPlaces::Config(tool) => config_places(exec, tool),
    }
}

/// The places of the `keys` enforcements of the job's rule before the job's own.
fn earlier_places(exec: &Exec<'_>, job: &Job<'_>) -> Vec<KeysFile> {
    let crate::outcome::Part::Enforcement(own) = job.part else {
        return Vec::new();
    };
    job.rule.enforce[..own.min(job.rule.enforce.len())]
        .iter()
        .filter_map(|e| e.keys().map(|k| places_of(exec, k)))
        .flatten()
        .collect()
}

/// The places of a tool's configuration locations (`config: <tool>`, 04.50, chapter 06), in any directory of the unit.
fn config_places(exec: &Exec<'_>, tool: &ToolId) -> Vec<KeysFile> {
    let locations = exec.tools.spec(tool).and_then(|s| s.config.as_ref()).map_or(&[][..], |c| &c.locations);
    let place = |l: &Location| KeysFile {
        file: l.anywhere.clone(),
        format: l.format.unwrap_or(DataFormat::Text),
        table: l.within.settings(),
        always: l.always,
    };
    locations.iter().map(place).collect()
}

/// The setup action's value of each key it sets (04.54), by the key's whole path.
fn setup_values(exec: &Exec<'_>, keys: &Keys) -> BTreeMap<Segments, String> {
    let Some((setup, action)) = &keys.setup else {
        return BTreeMap::new();
    };
    exec.catalog
        .setup(setup)
        .and_then(|s| s.action(action))
        .and_then(|a| a.step.set())
        .map(SetValues::texts)
        .unwrap_or_default()
}

impl Eval<'_> {
    /// The value the setup action sets at the key `a` asserts: the one whose path is the key's, or ends with it (the
    /// assert names it under its file's table); none when several that differ do (04.54).
    fn setup_value(&self, a: &KeyAssert) -> Option<&str> {
        let key = a.keys.first()?.first().literal()?;
        if let Some(value) = self.setup.get(&key) {
            return Some(value.as_str());
        }
        let mut ends = self.setup.iter().filter(|(path, _)| path.segments().ends_with(key.segments()));
        let (_, value) = ends.next()?;
        ends.all(|(_, other)| other == value).then_some(value.as_str())
    }

    /// The files the enforcement reads: with `pick: first`, those of its `files` (each side picks its own); else every
    /// literal place, and the judged files a glob place matches.
    fn files(&self, places: &[KeysFile]) -> Vec<(String, KeysFile)> {
        let tree = self.tree;
        if self.keys.pick == Pick::First {
            let KeyPlaces::Files(files) = &self.keys.places else { return Vec::new() };
            return files.iter().map(|p| (tree.repo(p.file.as_str()), p.clone())).collect();
        }
        let mut out: Vec<(String, KeysFile)> = Vec::new();
        // a file may hold several places (pyproject.toml's tables)
        let mut push = |f: String, p: &KeysFile| {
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

    /// The file `pick: first` reads on a side for an assertion: the first of `files` that holds, else, unless the
    /// assertion names its own, the tool's config there (06.57).
    fn picked(&self, a: &KeyAssert, files: &[(String, KeysFile)], side: Side) -> Option<Loaded> {
        let mut read = files.iter().map(|(f, p)| (self.tree.load(side, f, p.format, p.table.as_ref()), p));
        let own = read.find_map(|(l, p)| holds(&l, p).then_some(l));
        own.or_else(|| match &self.keys.places {
            KeyPlaces::Config(tool) if a.file.is_none() => self.configured(tool, side),
            KeyPlaces::Config(_) | KeyPlaces::Files(_) => None,
        })
    }

    /// The file a tool reads its settings from in the unit, on a side.
    fn configured(&self, tool: &ToolId, side: Side) -> Option<Loaded> {
        let (tree, exec) = (self.tree, self.tree.exec);
        let found = config::location(exec.tools.spec(tool)?, &tree.files(side), &tree.job.unit.dir)?;
        let format = found.format.unwrap_or(DataFormat::Text);
        Some(tree.load(side, &found.file, format, found.within.settings().as_ref()))
    }

    /// A changed file that no longer parses (04.55), said once.
    fn unparsed(&mut self, l: &Loaded) {
        let Some(e) = &l.error else { return };
        let rel = self.tree.job.unit.relative(&l.path);
        if self
            .out
            .said_elsewhere
            .iter()
            .any(|p| p.file.is_match(&rel) || p.file.as_str().trim_start_matches("**/") == rel)
            || !self.out.broken.insert(l.path.clone())
        {
            return;
        }
        let first = e.lines().next().unwrap_or(e);
        self.out.findings.push(
            Finding::new(self.tree.job.rule.id.clone(), self.severity, format!("cannot be parsed ({first})"))
                .at(output::Location::file(l.path.clone())),
        );
    }

    /// The finding of `h` about `l` (04.55): at the key's or entry's line, the whole file when it lacks it.
    fn finding(&self, a: &KeyAssert, l: &Loaded, h: &Hit) -> Finding {
        let word = |word: &KeyWord| -> Cow<'_, str> {
            match word {
                KeyWord::File => l.path.as_str().into(),
                KeyWord::Table => l.shown_table().into(),
                KeyWord::Setup => self.setup_value(a).unwrap_or_default().into(),
                KeyWord::Entry => h.entry.as_ref().map_or("", |(shown, _)| shown).into(),
                word => h.vars.get(word).map_or("", String::as_str).into(),
            }
        };
        let message = a.says.fill(|hole| match hole {
            KeyHole::Word(w) => word(w),
            KeyHole::Captured(c) => c.of(&h.caps).into(),
            KeyHole::EntryAt(path) => h.entry.as_ref().map_or_else(String::new, |(_, v)| ops::texts_at(path, v)).into(),
        });
        let location = match line(l, h) {
            Some(n) => output::Location::line(l.path.clone(), n),
            None => output::Location::file(l.path.clone()),
        };
        Finding::new(self.tree.job.rule.id.clone(), self.severity, message).at(location)
    }
}
