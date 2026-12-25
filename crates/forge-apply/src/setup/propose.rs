//! Proposing setups: each one's actions run on an overlay of the repository, in each unit it is active in.

use forge_packs::ids::RoleName;
use std::collections::{BTreeMap, BTreeSet};

use forge_core::ids::SetupId;
use forge_core::template::Template;
use forge_model::{Judge, Plan, ProjectFacts, UnitId};
use forge_packs::ids::ActionId;
use forge_packs::model::items::{DependencyRole, Setup, SetupAction, SetupStep};
use forge_packs::model::setup::{ActionHole, AddLines, LinesHole, WhyHole};
use forge_sdk::setup::{DevPackage, FileEdit, SetupResponse};
use forge_tools::format::Format;

use super::edit::with_values;
use forge_core::relpath::{dir_of, join};

use super::{Command, Deletion, FileChange, Run, SetupProposal, SetupRunner, setup_written};
use crate::actual::Actual;
use crate::place::ArtifactPath;

/// The files a proposal is computed on: the actual state with the earlier actions' edits.
struct Overlay<'a> {
    actual: &'a Actual,
    files: BTreeMap<String, Edit>,
    /// The files they delete.
    deleted: BTreeSet<String>,
}

/// A file as the actions so far leave it.
struct Edit {
    /// Its text.
    text: String,
    /// What to say when it cannot be written: the last action's that edits it.
    failed: String,
}

impl Overlay<'_> {
    /// A file's text; an error where it is there and cannot be read as text, so no edit is made of what it is not.
    fn get(&self, rel: &str) -> Result<Option<String>, String> {
        if self.deleted.contains(rel) {
            return Ok(None);
        }
        match self.files.get(rel) {
            Some(e) => Ok(Some(e.text.clone())),
            None => {
                let path = ArtifactPath::base(rel).map_err(|e| e.to_string())?;
                self.actual.text(&path).map_err(|e| e.to_string())
            }
        }
    }

    fn exists(&self, rel: &str) -> bool {
        let there = || ArtifactPath::base(rel).is_ok_and(|p| self.actual.exists(&p));
        !self.deleted.contains(rel) && (self.files.contains_key(rel) || there())
    }

    /// Sets a file, for the action that says `failed`; whether it changed. One whose text cannot be read is not set, nor
    /// one an action before it deletes: the deletion comes after every edit.
    fn set(&mut self, rel: &str, text: String, failed: &str) -> Result<bool, String> {
        if self.deleted.contains(rel) {
            return Err(format!("{rel} is deleted by an action before"));
        }
        if self.get(rel)?.as_ref() == Some(&text) {
            return Ok(false);
        }
        self.files.insert(rel.to_owned(), Edit { text, failed: failed.to_owned() });
        Ok(true)
    }

    /// Its edits as changes, each file as `format` leaves it (10.13); a file left as it is makes none.
    fn changes(&self, format: &dyn Format) -> Vec<FileChange> {
        self.files
            .iter()
            .filter_map(|(rel, Edit { text, failed })| {
                let path = ArtifactPath::base(rel).ok()?;
                let before = self.actual.text(&path).ok().flatten();
                let after = format.format_text(text.clone(), rel);
                let changed = before.as_ref() != Some(&after);
                changed.then(|| FileChange { change: setup_written(path, before, after), failed: failed.clone() })
            })
            .collect()
    }
}

/// `text` with the `missing` lines added at its end, under `header` when it lacks it.
fn with_lines(text: &str, header: Option<&str>, missing: &[&String]) -> String {
    let mut new = text.to_owned();
    if !new.is_empty() && !new.ends_with('\n') {
        new.push('\n');
    }
    if let Some(header) = header.filter(|h| !text.lines().any(|l| l.trim() == *h)) {
        if !new.is_empty() {
            new.push('\n');
        }
        new.push_str(header);
        new.push('\n');
    }
    for line in missing {
        new.push_str(line);
        new.push('\n');
    }
    new
}

/// One action's edit of the overlay in a unit; the files it changed, or why it cannot be judged.
struct Doing<'a, 'o> {
    overlay: &'o mut Overlay<'a>,
    unit: &'o str,
    runner: &'o dyn SetupRunner,
    unit_files: &'o dyn Fn(&RoleName) -> Vec<String>,
    /// What to say when what it does fails: its `failed` text, else what it does.
    failed: &'o str,
    changed: Vec<String>,
    runs: Vec<Run>,
    /// The packages it needs that the unit does not declare (05.82).
    waiting: Vec<DevPackage>,
    /// Why, as an extension says it of each thing it adds (05.70).
    whys: Vec<String>,
}

impl Doing<'_, '_> {
    fn put(&mut self, rel: String, text: String) -> Result<(), String> {
        if self.overlay.set(&rel, text, self.failed)? {
            self.changed.push(rel);
        }
        Ok(())
    }

    /// Deletes a file that is there, whatever it holds, after what the actions before it do (05.74).
    fn delete(&mut self, rel: String) -> Result<(), String> {
        if !self.overlay.exists(&rel) {
            return Ok(());
        }
        let path = ArtifactPath::base(&rel).map_err(|e| e.to_string())?;
        if let Some(was) = self.overlay.actual.hash(&path).map_err(|e| e.to_string())? {
            self.runs.push(Run::Delete(Deletion { path, was, failed: self.failed.to_owned() }));
        }
        self.overlay.files.remove(&rel);
        self.overlay.deleted.insert(rel.clone());
        self.changed.push(rel);
        Ok(())
    }

    /// Waits for the `packages` the unit does not declare, if any (05.82).
    fn need(&mut self, packages: &[DevPackage]) {
        self.waiting.extend(self.runner.missing_packages(self.unit, packages));
    }

    /// The file `lines` adds to, for each file of its role, else the unit's one: the first of the names that exists,
    /// else the last (05.93).
    fn lines_files(&self, e: &AddLines) -> Vec<String> {
        let first = |names: Vec<String>| names.iter().find(|n| self.overlay.exists(n)).or(names.last()).cloned();
        let Some(role) = &e.each else {
            return first(e.file.iter().filter_map(|f| join(self.unit, f.as_str())).collect()).into_iter().collect();
        };
        let name = |path: &String| {
            let dir = match dir_of(path) {
                "" => String::new(),
                d => format!("{d}/"),
            };
            let filled = |t: &Template<LinesHole>| {
                t.fill(|hole| match hole {
                    LinesHole::Path => path.as_str().into(),
                    LinesHole::Dir => dir.as_str().into(),
                })
            };
            first(e.file.iter().map(filled).collect())
        };
        (self.unit_files)(role).iter().filter_map(name).collect()
    }

    /// The lines each file lacks, added (unless a regex of `unless` matches its text).
    fn lines(&mut self, e: &AddLines) -> Result<(), String> {
        for file in self.lines_files(e) {
            let text = self.overlay.get(&file)?.unwrap_or_default();
            let have: BTreeSet<&str> = text.lines().map(str::trim).collect();
            let missing: Vec<&String> = e.add.iter().filter(|l| !have.contains(l.as_str())).collect();
            if !missing.is_empty() && !e.unless.iter().any(|u| u.is_match(&text)) {
                self.put(file, with_lines(&text, e.header.as_deref(), &missing))?;
            }
        }
        Ok(())
    }

    fn step(&mut self, setup: &Setup, step: &SetupStep) -> Result<(), String> {
        let unit = self.unit;
        let at = |rel: &str| join(unit, rel).ok_or_else(|| format!("{rel} is not a path in the repository"));
        match step {
            SetupStep::Set(set) => {
                let file = at(&set.file)?;
                let before = self.overlay.get(&file)?;
                if let Some(edit) = with_values(set, before.as_deref()).map_err(|e| format!("{file}: {e}"))? {
                    self.put(file, edit.text)?;
                }
            }
            SetupStep::Lines(e) => self.lines(e)?,
            SetupStep::AddTool(tool) => {
                let package = setup.adds_to.as_ref().and_then(|to| self.runner.tool_package(&to.ecosystem, tool));
                self.need(&package.into_iter().collect::<Vec<_>>());
            }
            SetupStep::AddPackage(package) => {
                let version = package.range.as_ref().map(|r| r.as_str().to_owned()).unwrap_or_default();
                self.need(&[DevPackage { name: package.name.clone(), version }]);
            }
            SetupStep::Create { file, from } => {
                let file = at(file)?;
                if !self.overlay.exists(&file) {
                    let text = setup.templates.get(from).ok_or_else(|| format!("no {from} beside setup.yaml"))?;
                    self.put(file, text.clone())?;
                }
            }
            SetupStep::Operation { creates: Some(c), .. } if self.overlay.exists(&at(c)?) => {}
            SetupStep::Operation { tool, op, creates } => {
                let creates = creates.as_deref().map(at).transpose()?;
                let (unit, failed) = (unit.to_owned(), self.failed.to_owned());
                self.runs.push(Run::Command(Command { unit, tool: tool.clone(), op: op.clone(), creates, failed }));
            }
            SetupStep::Delete(path) => self.delete(at(path)?)?,
            SetupStep::Extension { code, value } => match self.runner.extension(setup, code, unit, value) {
                SetupResponse::NothingToDo => {}
                SetupResponse::Failed(why) => return Err(why),
                SetupResponse::Proposed { edits, packages, whys } => {
                    for e in edits {
                        match e {
                            FileEdit::Write { path, content } => self.put(at(&path)?, content)?,
                            FileEdit::Delete { path } => self.delete(at(&path)?)?,
                        }
                    }
                    self.need(&packages);
                    self.whys.extend(whys);
                }
            },
        }
        Ok(())
    }
}

/// A setup's `why` as the question says it (05.70): `{why}` joined from the actions' `why`; a `why`
/// whose `{why}` no action fills is not said, never shown with the placeholder.
fn rendered_why(template: Option<&Template<WhyHole>>, whys: &[String]) -> Option<String> {
    let joined = whys.join("; ");
    if whys.is_empty() && template.is_none_or(|t| t.holes().next().is_some()) {
        return None;
    }
    Some(template.map_or_else(|| joined.clone(), |t| t.fill(|WhyHole::Why| joined.as_str().into())))
}

/// What to say when `action` fails (05.75): its `failed` text, else what it does; the files it changes are not known
/// then, but for the one it names.
fn failed_text(action: &SetupAction) -> String {
    let file = action.step.set().map_or("the files it changes", |set| set.file.as_str());
    action.failed.as_ref().unwrap_or(&action.what).fill(|ActionHole::Files| file.into())
}

/// The repository paths of the unit's files of `role`.
fn role_files(facts: &ProjectFacts<'_>, unit: UnitId, role: &RoleName) -> Vec<String> {
    let u = facts.units().get(unit);
    facts.role_files_in(role, unit).filter_map(|f| u.path_of(f)).collect()
}

/// A setup's proposal so far: its edits of the overlay and what its actions with something to do did.
struct Proposing<'a> {
    overlay: Overlay<'a>,
    what: Vec<String>,
    whys: Vec<String>,
    runs: Vec<Run>,
    waiting: Vec<DevPackage>,
}

impl Proposing<'_> {
    fn add(&mut self, action: &SetupAction, changed: &[String], runs: Vec<Run>, whys: Vec<String>) {
        let line = action.what.fill(|ActionHole::Files| changed.join(", ").into());
        if !self.what.contains(&line) {
            self.what.push(line);
        }
        for w in action.why.iter().cloned().chain(whys) {
            if !self.whys.contains(&w) {
                self.whys.push(w);
            }
        }
        self.runs.extend(runs);
    }

    /// Runs a setup's actions in one unit, each once its `when` holds and the actions it comes `after` made something;
    /// the failing action's note, if one fails.
    fn unit<'c>(&mut self, by: &Proposer<'_, '_, 'c>, setup: &'c Setup, unit: UnitId) -> Result<(), String> {
        let (judge, runner) = (by.judge, by.runner);
        let facts = by.plan.facts();
        let dir = facts.units().get(unit).dir().to_owned();
        let unit_files = |role: &RoleName| role_files(facts, unit, role);
        let mut made: BTreeSet<&ActionId> = BTreeSet::new();
        for action in &setup.actions {
            let when = action.when.is_always() || judge.eval(&action.when, unit).holds();
            if !when || !action.after.iter().all(|a| made.contains(a)) {
                continue;
            }
            let failed = &failed_text(action);
            let mut doing = Doing {
                overlay: &mut self.overlay,
                unit: &dir,
                runner,
                unit_files: &unit_files,
                failed,
                changed: Vec::new(),
                runs: Vec::new(),
                waiting: Vec::new(),
                whys: Vec::new(),
            };
            doing.step(setup, &action.step).map_err(|e| format!("{}: {failed} ({e})", setup.title))?;
            let (changed, runs, whys) = (doing.changed, doing.runs, doing.whys);
            for p in doing.waiting {
                if !self.waiting.contains(&p) {
                    self.waiting.push(p);
                }
            }
            if !changed.is_empty() || !runs.is_empty() {
                made.extend(&action.id);
                self.add(action, &changed, runs, whys);
            }
        }
        Ok(())
    }
}

/// A waiting setup's note (05.82): `<setup>: waiting for test dependencies: a>=1, b; add them …`.
fn waiting(setup: &Setup, packages: &[DevPackage]) -> String {
    let kind = setup.adds_to.as_ref().map_or(DependencyRole::Dev, |to| to.role).words();
    let list: Vec<String> = packages.iter().map(|p| format!("{}{}", p.name, p.version)).collect();
    format!(
        "{}: waiting for {kind}: {}; add them where this project keeps its {kind}, install them, then run {} apply",
        setup.id,
        list.join(", "),
        forge_core::PROGRAM
    )
}

/// What proposing setups reads: the project plan, the judge of its `when`s, what runs their actions and what formats
/// the files they write (10.13).
pub struct Proposer<'a, 'p, 'c> {
    /// The project plan.
    pub plan: &'a Plan<'p, 'c>,
    /// The judge of setups' and actions' `when`.
    pub judge: &'a Judge<'p, 'c>,
    /// What runs the actions.
    pub runner: &'a dyn SetupRunner,
    /// What formats the written files.
    pub format: &'a dyn Format,
}

/// The open setups of a project plan, in `order` then id (05.69), each computed on the repository as it is: after
/// accepting one, the caller proposes again from the new state ([`propose_again`]).
pub fn propose(by: &Proposer<'_, '_, '_>, actual: &Actual) -> (Vec<SetupProposal>, Vec<String>) {
    proposals(by, actual, None)
}

/// `setup` proposed again on the repository as it is now (05.74: an accepted setup before it changed its files);
/// `None` when it has nothing left to do or cannot be proposed.
pub fn propose_again(by: &Proposer<'_, '_, '_>, setup: &SetupId, actual: &Actual) -> Option<SetupProposal> {
    proposals(by, actual, Some(setup)).0.pop()
}

fn proposals(by: &Proposer<'_, '_, '_>, actual: &Actual, only: Option<&SetupId>) -> (Vec<SetupProposal>, Vec<String>) {
    let (plan, judge, format) = (by.plan, by.judge, by.format);
    let mut out = Vec::new();
    let mut notes = Vec::new();
    let mut setups: Vec<_> =
        plan.setups().filter(|s| s.binding.proposes() && only.is_none_or(|id| *id == s.setup.id)).collect();
    setups.sort_by(|a, b| (a.setup.order, &a.setup.id).cmp(&(b.setup.order, &b.setup.id)));
    for planned in setups {
        let Some(at) = planned.placement.at() else {
            continue;
        };
        let setup = planned.setup;
        let overlay = Overlay { actual, files: BTreeMap::new(), deleted: BTreeSet::new() };
        let mut proposing =
            Proposing { overlay, what: Vec::new(), whys: Vec::new(), runs: Vec::new(), waiting: Vec::new() };
        let before = notes.len();
        // 05.69: only where its own `when` holds; holding at the root does not carry it to the other units
        // its run atoms (an environment found, 03) judged on this machine
        let holds = |u: &UnitId| planned.placement.holds_in(*u) && judge.eval(&setup.when, *u).holds();
        let units = plan.facts().units();
        let mut open: Vec<UnitId> = at.units(units).filter(holds).collect();
        open.sort_by(|a, b| units.get(*a).dir().cmp(units.get(*b).dir()));
        // 05.67: a unit under one it made a change in waits for the next round, judged from what that wrote
        let mut changed: Vec<String> = Vec::new();
        for unit in open {
            let dir = units.get(unit).dir();
            if changed.iter().any(|c| forge_core::relpath::under(c, dir)) {
                continue;
            }
            let (files, runs) = (proposing.overlay.files.len(), proposing.runs.len());
            notes.extend(proposing.unit(by, setup, unit).err());
            if proposing.overlay.files.len() > files || proposing.runs.len() > runs {
                changed.push(dir.to_owned());
            }
        }
        if notes.len() > before {
            continue;
        }
        // 05.82: nothing is written before the project declares every package the setup needs
        if !proposing.waiting.is_empty() {
            notes.push(waiting(setup, &proposing.waiting));
            continue;
        }
        if proposing.overlay.files.is_empty() && proposing.runs.is_empty() {
            continue;
        }
        out.push(SetupProposal {
            setup: setup.id.clone(),
            title: setup.title.clone(),
            what: proposing.what,
            why: rendered_why(setup.why.as_ref(), &proposing.whys),
            files: proposing.overlay.changes(format),
            runs: proposing.runs,
        });
    }
    (out, notes)
}
