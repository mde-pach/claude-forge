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

use std::collections::{BTreeMap, BTreeSet};

use forge_core::glob::{Dialect, Glob};
use forge_core::keypath::Segments;
use forge_core::output::{Finding, Location, Note, Severity};
use forge_packs::model::items::SetupStep;
use forge_packs::model::keys::{KeyAssert, KeyCheck, Keys, Pick};
use forge_tools::config::Within;
use serde_json::Value;

use self::doc::locate;
use self::ops::{Assertion, Hit, Loaded};
use self::tree::{Place, Side, Tree, holds};
use super::{Done, Exec, Job};
use crate::outcome::{Candidate, Ran, RuleRun};

/// Forge's release cooldown (`at_least: cooldown`): a version published less than this long ago is not resolved.
const COOLDOWN_SECONDS: u64 = 3 * 86_400;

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
    said_elsewhere: Vec<Place>,
}

/// One run of an enforcement over the tree.
struct Eval<'t> {
    tree: &'t Tree<'t>,
    keys: &'t Keys,
    severity: Severity,
    /// The setup action's value of each key it writes (`{setup}`, a `version-at-least` without `version`).
    setup: BTreeMap<Segments, String>,
    out: Out,
}

/// Runs a `keys` enforcement.
pub(crate) fn run(exec: &Exec<'_>, job: &Job<'_>, keys: &Keys) -> Done {
    let all_places = places_of(exec, keys);
    let asserted: Vec<Assertion<'_>> =
        keys.asserts.iter().map(|k| Assertion { k, keys: &k.keys, says: k.says.as_str(), e: &k.entries }).collect();
    let formats = exec.catalog.engine().config_formats.clone();
    let tree = Tree { exec, job, formats };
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
    for (i, a) in asserted.iter().enumerate() {
        let k = a.k;
        let own;
        let files: &[(String, Place)] = match &k.file {
            Some(f) => {
                own = Glob::new(f, Dialect::FILES)
                    .map(|file| (tree.repo(f), Place { file, format: None, table: None, always: true }))
                    .into_iter()
                    .collect::<Vec<_>>();
                &own
            }
            None => &files,
        };
        match &k.check {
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

/// The places of a `keys` enforcement: its `files`, then its tool's configuration locations.
fn places_of(exec: &Exec<'_>, keys: &Keys) -> Vec<Place> {
    let mut all: Vec<Place> = keys.files.iter().map(Place::of).collect();
    if let Some(tool) = &keys.config {
        all.extend(config_places(exec, tool, keys.pick));
    }
    all
}

/// The places of the `keys` enforcements of the job's rule before the job's own.
fn earlier_places(exec: &Exec<'_>, job: &Job<'_>) -> Vec<Place> {
    let crate::outcome::Part::Enforcement(own) = job.part else {
        return Vec::new();
    };
    job.rule.enforce[..own.min(job.rule.enforce.len())]
        .iter()
        .filter_map(|e| e.keys().map(|k| places_of(exec, k)))
        .flatten()
        .collect()
}

/// The places of a tool's configuration locations (`config: <tool>`, 04.50, chapter 06): in any directory of the
/// unit, or with `pick: first` the unit's own, in the tool's search order.
fn config_places(exec: &Exec<'_>, tool: &forge_core::ids::ToolId, pick: Pick) -> Vec<Place> {
    let Some(config) = exec.tools.spec(tool).and_then(|s| s.config.as_ref()) else {
        return Vec::new();
    };
    config
        .locations
        .iter()
        .filter_map(|l| {
            let file = match pick {
                Pick::First => l.file.clone(),
                Pick::Each => format!("**/{}", l.file),
            };
            Some(Place {
                file: Glob::new(&file, Dialect::FILES).ok()?,
                format: None,
                table: match &l.within {
                    Within::File => None,
                    Within::Table(t) => Some(t.clone()),
                    Within::Section(s) => Some(Segments::new([s])),
                },
                always: l.always || l.ends_search,
            })
        })
        .collect()
}

/// The setup action's value of each key its edit writes (04.54), as written in the setup.
fn setup_values(exec: &Exec<'_>, keys: &Keys) -> BTreeMap<Segments, String> {
    let Some((setup, action)) = &keys.setup else {
        return BTreeMap::new();
    };
    let Some(step) = exec
        .catalog
        .setup(setup)
        .and_then(|s| s.actions.iter().find(|a| a.id.as_ref() == Some(action)))
        .map(|a| &a.step)
    else {
        return BTreeMap::new();
    };
    let as_text = |v: &Value| match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    match step {
        SetupStep::Toml(e) => e.keys.iter().map(|(k, v)| (Segments::new([k]), as_text(v))).collect(),
        SetupStep::Ini(e) => e.keys.iter().map(|(k, v)| (Segments::new([k]), v.clone())).collect(),
        SetupStep::Json(e) => BTreeMap::from([(e.pointer.clone(), as_text(&e.value))]),
        _ => BTreeMap::new(),
    }
}

impl Eval<'_> {
    /// The files the enforcement reads: with `pick: first`, every place (each side picks its own); else every
    /// literal place, and the judged files a glob place matches.
    fn files(&self, places: &[Place]) -> Vec<(String, Place)> {
        let tree = self.tree;
        if self.keys.pick == Pick::First {
            return places.iter().map(|p| (tree.repo(p.file.as_str()), p.clone())).collect();
        }
        let mut out: Vec<(String, Place)> = Vec::new();
        // a file may hold several places (pyproject.toml's tables)
        let mut push = |f: String, p: &Place| {
            if !out.iter().any(|(g, q)| *g == f && q == p) {
                out.push((f, p.clone()));
            }
        };
        for p in places.iter().filter(|p| p.literal()) {
            push(tree.repo(p.file.as_str()), p);
        }
        for c in tree.candidates() {
            let rel = tree.job.unit.relative(&c);
            for p in places.iter().filter(|p| !p.literal() && p.matches(&rel)) {
                push(c.clone(), p);
            }
        }
        out
    }

    /// The file `pick: first` reads on a side.
    fn picked(&self, files: &[(String, Place)], side: Side) -> Option<Loaded> {
        files.iter().find_map(|(f, p)| {
            let l = self.tree.load(side, f, p);
            holds(&l, p).then_some(l)
        })
    }

    /// A changed file that no longer parses (04.55), said once.
    fn unparsed(&mut self, l: &Loaded) {
        let Some(e) = &l.error else { return };
        let rel = self.tree.job.unit.relative(&l.path);
        if self.out.said_elsewhere.iter().any(|p| p.matches(&rel) || p.file.as_str().trim_start_matches("**/") == rel)
            || !self.out.broken.insert(l.path.clone())
        {
            return;
        }
        let first = e.lines().next().unwrap_or(e);
        self.out.findings.push(
            Finding::new(self.tree.job.rule.id.clone(), self.severity, format!("cannot be parsed ({first})"))
                .at(Location::file(l.path.clone())),
        );
    }

    /// The finding of `hit` about `l` (04.55): at the key's or entry's line, the whole file when it lacks it.
    fn finding(&self, a: &Assertion<'_>, l: &Loaded, h: &Hit) -> Finding {
        let mut vars = h.vars.clone();
        vars.entry("file".into()).or_insert_with(|| l.path.clone());
        vars.entry("table".into()).or_insert_with(|| l.table.clone());
        if let Some(v) = a.keys.first().and_then(|k| self.setup.get(&k.first().literal()?)) {
            vars.entry("setup".into()).or_insert_with(|| v.clone());
        }
        let message = ops::render(a.says, &vars, &h.caps, (h.entry.as_ref(), &a.k.entry_paths));
        let line = l.text.as_deref().and_then(|t| h.at.iter().find_map(|(n, item)| locate(t, l.format, n, *item)));
        let location = match line {
            Some(n) => Location::line(l.path.clone(), n),
            None => Location::file(l.path.clone()),
        };
        Finding::new(self.tree.job.rule.id.clone(), self.severity, message).at(location)
    }
}
