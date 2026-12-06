//! `keys` enforcements (04.49–04.55, 04.128): configuration files read by format, values asserted at key paths.
//!
//! Two kinds of operation: the **comparisons** compare each changed file with its base copy (04.51, 04.52); the
//! **requirements** are asked of each file now and at its base, and what fails now and did not at the base, or
//! fails in a file the change created, is the change's (04.53, 04.128). Findings are taken as they are
//! (self-attributed, 08.48). The engine knows formats, paths and operations; which files, keys and values matter is
//! the rule's.

mod doc;
mod ops;
mod path;

use std::collections::{BTreeMap, BTreeSet};

use forge_core::glob::{Dialect, Glob};
use forge_core::output::{Finding, Location, Note, NoteSubject, Severity};
use forge_packs::model::items::{KeyCheck, KeyOp, Keys, Presence, SetupStep};
use forge_tools::config::{OnMissingTable, Presence as ConfigPresence, Within};
use serde::Deserialize;
use serde_json::{Map, Value};

use self::doc::{Format, locate, parse};
use self::ops::{Assertion, Failing, Hit, Loaded, Params, Switch};
use self::path::KeyPath;
use super::{Done, Exec, Job};
use crate::change::Coverage;
use crate::outcome::{Candidate, Ran, RuleRun, Skip};

/// Forge's release cooldown (`at_least: cooldown`): a version published less than this long ago is not resolved.
const COOLDOWN_SECONDS: u64 = 3 * 86_400;

/// The engine data mapping a file name, or `*.<extension>`, to its format (03.59).
const CONFIG_FORMATS: &str = "config-formats";

/// A `files` entry of a `keys` enforcement.
#[derive(Debug, Clone, Deserialize)]
struct FileEntry {
    file: String,
    format: Option<Format>,
    table: Option<String>,
    #[serde(default)]
    always: bool,
}

/// Which places a `keys` enforcement reads (04.50).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Pick {
    /// Every matching changed file.
    #[default]
    Each,
    /// The first place that holds, each side on its own.
    First,
}

/// How a file missing on one side of a comparison is read (04.51).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Absent {
    /// As an empty document.
    Empty,
}

/// The places of a `keys` enforcement, as validated.
#[derive(Debug, Clone, Default, Deserialize)]
struct Places {
    #[serde(default)]
    files: Vec<FileEntry>,
    #[serde(default)]
    pick: Pick,
    absent: Option<Absent>,
}

/// A place of settings: a file (a glob or path relative to the unit), its format, the table holding the settings,
/// and whether it holds for `pick: first` without its table.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Place {
    file: String,
    format: Option<Format>,
    table: Option<String>,
    always: bool,
}

impl Place {
    /// A path rather than a glob.
    fn literal(&self) -> bool {
        !self.file.contains(['*', '?', '[', '{'])
    }

    fn matches(&self, unit_relative: &str) -> bool {
        if self.literal() {
            return self.file == unit_relative;
        }
        Glob::new(&self.file, Dialect::FILES).is_ok_and(|g| g.is_match(unit_relative))
    }

    /// What `{table}` says: `tool.ruff.`, an INI file's `[pytest] `, or nothing.
    fn shown(&self, format: Format) -> String {
        match (&self.table, format) {
            (None, _) => String::new(),
            (Some(t), Format::Ini) => format!("[{t}] "),
            (Some(t), _) => format!("{t}."),
        }
    }
}

/// The side of the change a file is read on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Now,
    Base,
}

/// The files the assertions read: the tree now and at the change's base.
struct Tree<'e> {
    exec: &'e Exec<'e>,
    job: &'e Job<'e>,
    /// The config-formats data, by file name or `*.<extension>`.
    formats: BTreeMap<String, Format>,
}

impl Tree<'_> {
    fn whole(&self) -> bool {
        matches!(self.exec.coverage, Coverage::Whole(_))
    }

    /// A unit-relative path as the repository's.
    fn repo(&self, unit_relative: &str) -> String {
        self.job.unit.repo_path(unit_relative)
    }

    fn now(&self, path: &str) -> Option<String> {
        std::fs::read(self.exec.root.join(path)).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
    }

    fn is_changed(&self, path: &str) -> bool {
        self.exec.coverage.change().is_some_and(|c| c.changed.iter().any(|p| p == path))
    }

    /// A file at the change's base: a changed file's base copy (`None`: the change created it), any other as it is.
    fn base(&self, path: &str) -> Option<String> {
        match self.exec.coverage.change() {
            Some(c) if self.is_changed(path) => {
                c.base_copy(path).and_then(|p| std::fs::read(p).ok()).map(|b| String::from_utf8_lossy(&b).into_owned())
            }
            _ => self.now(path),
        }
    }

    fn read(&self, side: Side, path: &str) -> Option<String> {
        match side {
            Side::Now => self.now(path),
            Side::Base => self.base(path),
        }
    }

    /// The change created it.
    fn created(&self, path: &str) -> bool {
        !self.whole() && self.is_changed(path) && self.base(path).is_none()
    }

    /// The files a glob place may match: the judged files and the unit's deleted ones; every file of the unit in
    /// the full report. Repository-relative.
    fn candidates(&self) -> Vec<String> {
        match self.exec.coverage {
            Coverage::Whole(_) => self.job.unit.listing.iter().map(|f| self.repo(f)).collect(),
            Coverage::Change(c) => {
                let mut out: BTreeSet<String> = self.job.files.iter().cloned().collect();
                out.extend(c.deleted.iter().filter(|p| self.in_unit(p)).cloned());
                out.into_iter().collect()
            }
        }
    }

    fn in_unit(&self, path: &str) -> bool {
        self.job.unit.dir.is_empty() || path.starts_with(&format!("{}/", self.job.unit.dir))
    }

    /// The format a file's name implies: the config-formats data by its name, else by `*.<extension>` (03.59).
    fn format_of(&self, path: &str) -> Option<Format> {
        let name = path.rsplit('/').next().unwrap_or(path);
        let ext = name.rsplit_once('.').map_or("", |x| x.1);
        self.formats.get(name).or_else(|| self.formats.get(&format!("*.{ext}"))).copied()
    }

    /// A file of `place` read on `side`; `path` repository-relative.
    fn load(&self, side: Side, path: &str, place: &Place) -> Loaded {
        let format = place.format.or_else(|| self.format_of(path)).unwrap_or(Format::Text);
        let text = self.read(side, path);
        let (doc, error) = match text.as_deref().map(|t| parse(format, t)) {
            None => (None, None),
            Some(Ok(v)) => (Some(doc::table(&v, format, place.table.as_deref()).cloned().unwrap_or(Value::Null)), None),
            Some(Err(e)) => (None, Some(e)),
        };
        Loaded { path: path.to_owned(), format, table: place.shown(format), text, doc, error }
    }

    /// A whole file (unit-relative) parsed on `side`, its format given or from its name.
    fn document(&self, side: Side, unit_relative: &str, format: Option<Format>) -> Option<Value> {
        self.document_at(side, &self.repo(unit_relative), format)
    }

    /// A whole file (repository-relative) parsed on `side`, its format given or from its name.
    fn document_at(&self, side: Side, path: &str, format: Option<Format>) -> Option<Value> {
        let format = format.or_else(|| self.format_of(path))?;
        parse(format, &self.read(side, path)?).ok()
    }

    /// A file (unit-relative) parsed on `side` from the nearest directory holding it: the unit's own, else each
    /// directory above it up to the repository root (an `in-set` set read in a workspace member, from its project).
    fn enclosing_document(&self, side: Side, unit_relative: &str, format: Option<Format>) -> Option<Value> {
        let mut dir = self.job.unit.dir.clone();
        loop {
            let path = if dir.is_empty() { unit_relative.to_owned() } else { format!("{dir}/{unit_relative}") };
            if let Some(text) = self.read(side, &path) {
                let format = format.or_else(|| self.format_of(&path))?;
                return parse(format, &text).ok();
            }
            if dir.is_empty() {
                return None;
            }
            dir = dir.rsplit_once('/').map_or(String::new(), |(d, _)| d.to_owned());
        }
    }

    /// The files named `name` (repository-relative) in the packages of the unit's workspace: its project root and
    /// the root's members (spec 03), wherever the unit is among them.
    fn workspace_files(&self, name: &str) -> Vec<String> {
        self.job
            .unit
            .project
            .iter()
            .map(|d| if d.is_empty() { name.to_owned() } else { format!("{d}/{name}") })
            .collect()
    }
}

/// Whether a file holds a place for `pick: first`: it is there, and has its table or `always`.
fn holds(l: &Loaded, place: &Place) -> bool {
    l.text.is_some() && (place.always || place.table.is_none() || l.doc.as_ref().is_some_and(|d| !d.is_null()))
}

/// One assertion of the enforcement, ready to judge.
struct Asserted {
    a: Assertion,
    check: KeyCheck,
}

impl Asserted {
    fn compares(&self) -> bool {
        matches!(
            self.check,
            KeyCheck::Op(
                KeyOp::NoNewEntries
                    | KeyOp::NoRemovedEntries
                    | KeyOp::CoverageByPrefix
                    | KeyOp::StaysOn
                    | KeyOp::StaysOff
                    | KeyOp::Unchanged
                    | KeyOp::NoLoosen
            )
        )
    }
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
    places: &'t Places,
    severity: Severity,
    /// The setup action's value of each key it writes (`{setup}`, a `version-at-least` without `version`).
    setup: BTreeMap<String, String>,
    out: Out,
}

/// Runs a `keys` enforcement.
pub(crate) fn run(exec: &Exec<'_>, job: &Job<'_>, keys: &Keys) -> Done {
    let (places, all_places) = match places_of(exec, keys) {
        Ok(p) => p,
        Err(e) => return Done::skipped(Skip::DoesNotCompile(format!("its files: {e}"))),
    };
    let mut asserted = Vec::new();
    for k in &keys.asserts {
        let p: Params = match serde_json::from_value(k.params.value().clone()) {
            Ok(p) => p,
            Err(e) => return Done::skipped(Skip::DoesNotCompile(format!("an assertion: {e}"))),
        };
        let parsed: Result<Vec<KeyPath>, String> = k.keys.iter().map(|s| KeyPath::parse(s)).collect();
        let paths = match parsed {
            Ok(p) => p,
            Err(e) => return Done::skipped(Skip::DoesNotCompile(e)),
        };
        let a = Assertion { keys: k.keys.clone(), paths, says: k.says.as_str().to_owned(), p };
        asserted.push(Asserted { a, check: k.check });
    }
    let formats = exec
        .catalog
        .all_data()
        .find(|d| d.name.as_str() == CONFIG_FORMATS)
        .map(|d| {
            d.entries
                .iter()
                .filter_map(|(k, v)| serde_json::from_value::<Format>(v.clone()).ok().map(|f| (k.clone(), f)))
                .collect()
        })
        .unwrap_or_default();
    let tree = Tree { exec, job, formats };
    // a file another `keys` enforcement of the rule reads before this one says it cannot be parsed there
    let said_elsewhere = earlier_places(exec, job);
    let mut eval = Eval {
        tree: &tree,
        places: &places,
        severity: super::rule_severity(job.rule),
        setup: setup_values(exec, keys),
        out: Out { broken: BTreeSet::new(), said_elsewhere, ..Out::default() },
    };
    let files = eval.files(&all_places);
    for (i, a) in asserted.iter().enumerate() {
        let own;
        let files: &[(String, Place)] = match &a.a.p.file {
            Some(f) => {
                own = vec![(tree.repo(f), Place { file: f.clone(), format: None, table: None, always: true })];
                &own
            }
            None => &files,
        };
        if a.compares() {
            if !tree.whole() {
                eval.compare(a, files);
            }
        } else {
            eval.require(i, a, files);
        }
    }
    let Out { findings, notes, .. } = eval.out;
    let origin = exec.self_origin();
    let candidates: Vec<Candidate> = findings.into_iter().map(|finding| Candidate { finding, origin }).collect();
    let mut done = Done::of(RuleRun::Ran(if candidates.is_empty() { Ran::Clean } else { Ran::Found(candidates) }));
    done.notes = notes.into_iter().map(|n| n.about(NoteSubject::Rule(job.rule.id.clone()))).collect();
    done
}

/// The places of a `keys` enforcement: its `files`, then its tool's configuration locations.
fn places_of(exec: &Exec<'_>, keys: &Keys) -> Result<(Places, Vec<Place>), serde_json::Error> {
    let places: Places = serde_json::from_value(keys.files.value().clone())?;
    let mut all: Vec<Place> = places
        .files
        .iter()
        .map(|f| Place { file: f.file.clone(), format: f.format, table: f.table.clone(), always: f.always })
        .collect();
    if let Some(tool) = &keys.config {
        all.extend(config_places(exec, tool, places.pick));
    }
    Ok((places, all))
}

/// The places of the `keys` enforcements of the job's rule before the job's own.
fn earlier_places(exec: &Exec<'_>, job: &Job<'_>) -> Vec<Place> {
    let crate::outcome::Part::Enforcement(own) = job.part else {
        return Vec::new();
    };
    job.rule.enforce[..own.min(job.rule.enforce.len())]
        .iter()
        .filter_map(|e| match e {
            forge_packs::model::items::Enforcement::Keys(k) => places_of(exec, k).ok().map(|(_, p)| p),
            _ => None,
        })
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
        .map(|l| Place {
            file: match pick {
                Pick::First => l.file.clone(),
                Pick::Each => format!("**/{}", l.file),
            },
            format: None,
            table: match &l.within {
                Within::File => None,
                Within::Table(t) => Some(t.join(".")),
                Within::Section(s) => Some(s.clone()),
            },
            always: l.presence == ConfigPresence::Always || l.missing == OnMissingTable::EndSearch,
        })
        .collect()
}

/// The setup action's value of each key its edit writes (04.54), as written in the setup.
fn setup_values(exec: &Exec<'_>, keys: &Keys) -> BTreeMap<String, String> {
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
        SetupStep::Toml(s) | SetupStep::Ini(s) => s
            .get("keys")
            .and_then(Value::as_object)
            .map(|m| m.iter().map(|(k, v)| (k.clone(), as_text(v))).collect())
            .unwrap_or_default(),
        SetupStep::Json(s) => match (s.get("key").or_else(|| s.get("pointer")).and_then(Value::as_str), s.get("value"))
        {
            (Some(k), Some(v)) => BTreeMap::from([(k.trim_start_matches('/').replace('/', "."), as_text(v))]),
            _ => BTreeMap::new(),
        },
        _ => BTreeMap::new(),
    }
}

impl Eval<'_> {
    /// The files the enforcement reads: with `pick: first`, every place (each side picks its own); else every
    /// literal place, and the judged files a glob place matches.
    fn files(&self, places: &[Place]) -> Vec<(String, Place)> {
        let tree = self.tree;
        if self.places.pick == Pick::First {
            return places.iter().map(|p| (tree.repo(&p.file), p.clone())).collect();
        }
        let mut out: Vec<(String, Place)> = Vec::new();
        // a file may hold several places (pyproject.toml's tables)
        let mut push = |f: String, p: &Place| {
            if !out.iter().any(|(g, q)| *g == f && q == p) {
                out.push((f, p.clone()));
            }
        };
        for p in places.iter().filter(|p| p.literal()) {
            push(tree.repo(&p.file), p);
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
        if self.out.said_elsewhere.iter().any(|p| p.matches(&rel) || p.file.trim_start_matches("**/") == rel)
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
    fn finding(&self, a: &Assertion, l: &Loaded, h: &Hit) -> Finding {
        let mut vars = h.vars.clone();
        vars.entry("file".into()).or_insert_with(|| l.path.clone());
        vars.entry("table".into()).or_insert_with(|| l.table.clone());
        if let Some(v) = a.keys.first().and_then(|k| self.setup.get(k.split('|').next().unwrap_or(k))) {
            vars.entry("setup".into()).or_insert_with(|| v.clone());
        }
        let message = ops::render(&a.says, &vars, &h.caps, h.entry.as_ref());
        let line = l.text.as_deref().and_then(|t| h.at.iter().find_map(|(n, item)| locate(t, l.format, n, *item)));
        let location = match line {
            Some(n) => Location::line(l.path.clone(), n),
            None => Location::file(l.path.clone()),
        };
        Finding::new(self.tree.job.rule.id.clone(), self.severity, message).at(location)
    }

    // ------------------------------------------------------------ comparisons

    fn compare(&mut self, asserted: &Asserted, files: &[(String, Place)]) {
        let tree = self.tree;
        let a = &asserted.a;
        let pairs: Vec<(Loaded, Loaded)> = if self.places.pick == Pick::First {
            match (self.picked(files, Side::Base), self.picked(files, Side::Now)) {
                (Some(b), Some(n)) if tree.is_changed(&n.path) => vec![(b, n)],
                _ => vec![],
            }
        } else {
            files
                .iter()
                .filter(|(f, _)| tree.is_changed(f))
                .map(|(f, p)| (tree.load(Side::Base, f, p), tree.load(Side::Now, f, p)))
                .collect()
        };
        let empty = self.places.absent == Some(Absent::Empty);
        let mut removed: Vec<(usize, Finding, String)> = Vec::new();
        let mut added: Vec<(usize, String)> = Vec::new();
        for (fi, (mut b, mut n)) in pairs.into_iter().enumerate() {
            if b.error.is_some() {
                continue;
            }
            if n.error.is_some() {
                self.unparsed(&n);
                continue;
            }
            // a file missing on one side asserts nothing, unless it is read as empty
            let mut missing = false;
            for l in [&mut b, &mut n] {
                if l.text.is_none() {
                    if empty {
                        l.doc = Some(Value::Object(Map::new()));
                    } else {
                        missing = true;
                    }
                }
            }
            if missing {
                continue;
            }
            let (Some(bd), Some(nd)) = (b.doc.clone(), n.doc.clone()) else {
                continue;
            };
            let KeyCheck::Op(op) = asserted.check else {
                continue;
            };
            let hits = match op {
                KeyOp::NoNewEntries => ops::entries_hits(a, (&bd, &nd), &n, true),
                KeyOp::NoRemovedEntries => {
                    for h in ops::entries_hits(a, (&bd, &nd), &n, false) {
                        added.push((fi, h.vars.get("entry").cloned().unwrap_or_default()));
                    }
                    for h in ops::entries_hits(a, (&nd, &bd), &b, false) {
                        let entry = h.vars.get("entry").cloned().unwrap_or_default();
                        // what was removed is said about the file as it is, not at a line of it
                        let mut f = self.finding(a, &b, &h);
                        if let Some(loc) = &mut f.location {
                            loc.position = None;
                        }
                        removed.push((fi, f, entry));
                    }
                    continue;
                }
                KeyOp::CoverageByPrefix => ops::coverage(a, &bd, &nd, &b),
                KeyOp::StaysOn => ops::switched(a, (&bd, &nd), (&b, &n), Switch::StaysOn),
                KeyOp::StaysOff => ops::switched(a, (&bd, &nd), (&b, &n), Switch::StaysOff),
                KeyOp::Unchanged => ops::unchanged(a, (&bd, &nd), (&b, &n)),
                KeyOp::NoLoosen => ops::loosened(a, (&bd, &nd), (&b, &n)),
                _ => Vec::new(),
            };
            for h in hits {
                let f = self.finding(a, &n, &h);
                self.out.findings.push(f);
            }
        }
        // an entry moved to another file of the enforcement is not removed
        for (fi, f, entry) in removed {
            if let Some(i) = added.iter().position(|(g, e)| *g != fi && *e == entry) {
                added.remove(i);
                continue;
            }
            self.out.findings.push(f);
        }
    }

    // ------------------------------------------------------------ requirements

    fn require(&mut self, index: usize, asserted: &Asserted, files: &[(String, Place)]) {
        let tree = self.tree;
        let first = self.places.pick == Pick::First && asserted.a.p.file.is_none();
        let now = self.fails(asserted, files, Side::Now, first);
        let base = if tree.whole() { Vec::new() } else { self.fails(asserted, files, Side::Base, first) };
        let key = |f: &(String, String, Finding)| format!("{index}\0{}\0{}", if first { "" } else { &f.0 }, f.1);
        let before: BTreeSet<String> = base.iter().map(key).collect();
        for f in &now {
            let placed = f.2.location.as_ref().map_or("", |l| l.path.as_str());
            if tree.whole() || tree.created(placed) || !before.contains(&key(f)) {
                self.out.findings.push(f.2.clone());
            }
        }
    }

    /// What fails on a side: (file, what, the finding).
    fn fails(
        &mut self,
        asserted: &Asserted,
        files: &[(String, Place)],
        side: Side,
        first: bool,
    ) -> Vec<(String, String, Finding)> {
        let tree = self.tree;
        let a = &asserted.a;
        let loaded: Vec<Loaded> = if first {
            self.picked(files, side).into_iter().collect()
        } else {
            files.iter().map(|(f, p)| tree.load(side, f, p)).collect()
        };
        let mut out = Vec::new();
        for l in loaded {
            if l.error.is_some() {
                if side == Side::Now && tree.base(&l.path) != l.text {
                    self.unparsed(&l);
                }
                continue;
            }
            // an absent file has none of its settings
            let doc = l.doc.clone().unwrap_or(Value::Null);
            if let Some(c) = &a.p.if_
                && !ops::has_any(c, &doc)
            {
                continue;
            }
            let hits: Vec<Failing> = match asserted.check {
                KeyCheck::Present(p) => ops::presence(a, p == Presence::Required, &doc, &l),
                KeyCheck::Op(KeyOp::AtLeast) => ops::at_least(a, &doc, &l, COOLDOWN_SECONDS),
                KeyCheck::Op(KeyOp::VersionAtLeast) => match self.wanted_version(a) {
                    Some(want) => ops::version_at_least(a, &want, &doc, &l),
                    None => Vec::new(),
                },
                KeyCheck::Op(KeyOp::ContainsAny) => ops::contains_any(a, &doc, &l),
                KeyCheck::Op(KeyOp::Satisfies) => {
                    if l.text.is_none() {
                        continue;
                    }
                    let other = a.p.of.as_ref().and_then(|of| tree.document(side, &of.file, None));
                    ops::satisfies(a, &doc, &l, other.as_ref())
                }
                KeyCheck::Op(KeyOp::InSet) => {
                    let Some(set) = &a.p.set else { continue };
                    let sources = if set.workspaces { tree.workspace_files(&set.file) } else { vec![set.file.clone()] };
                    let docs: Vec<Value> = if set.workspaces {
                        sources.iter().filter_map(|f| tree.document_at(side, f, set.format)).collect()
                    } else {
                        sources.iter().filter_map(|f| tree.enclosing_document(side, f, set.format)).collect()
                    };
                    let names = ops::set_names(set, &docs);
                    if names.is_empty() {
                        continue;
                    }
                    ops::in_set(a, &doc, &l, &names)
                }
                KeyCheck::Op(KeyOp::SameMajor) => {
                    let (h, notes) = ops::same_major(a, &doc, &l);
                    if side == Side::Now {
                        self.out.notes.extend(notes);
                    }
                    h
                }
                KeyCheck::Op(_) => Vec::new(),
            };
            for (what, h, other) in hits {
                let mut f = self.finding(a, &l, &h);
                // a finding about two files is placed in the one the change touched
                if let Some(o) = other {
                    let o = tree.repo(&o);
                    if !tree.is_changed(&l.path) && tree.is_changed(&o) {
                        f.location = Some(Location::file(o));
                    }
                }
                out.push((l.path.clone(), what, f));
            }
        }
        out
    }

    /// The version a `version-at-least` holds values to: its `version`, else the setup action's value of its key
    /// read through its `pattern` (04.54).
    fn wanted_version(&mut self, a: &Assertion) -> Option<String> {
        if let Some(v) = &a.p.version {
            return Some(v.clone());
        }
        let key = a.keys.first()?.split('|').next()?.to_owned();
        let raw = self.setup.get(&key)?;
        let value = raw.trim().strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(raw.trim());
        match a.p.pattern.as_deref().map(fancy_regex::Regex::new) {
            Some(Ok(re)) => re
                .captures(value)
                .ok()?
                .and_then(|c| c.get(1).or_else(|| c.get(0)))
                .map(|m| m.as_str().trim().to_owned()),
            _ => Some(value.to_owned()),
        }
    }
}
