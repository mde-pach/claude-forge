//! Proposing setups: each one's actions run on an overlay of the repository, in each unit it is active in.

use forge_packs::ids::RoleName;
use std::collections::{BTreeMap, BTreeSet};

use forge_core::ids::SetupId;
use forge_core::template::Template;
use forge_model::{Judge, Plan, ProjectFacts, UnitId};
use forge_packs::ids::ActionId;
use forge_packs::model::items::{NeedRole, Setup, SetupAction, SetupStep};
use forge_packs::model::setup::{ActionHole, IgnoreEdit, IgnoreHole, WhyHole};
use forge_sdk::setup::{DevPackage, FileEdit, SetupResponse};
use forge_tools::format::Format;

use super::edit::file_edit;
use forge_core::relpath::{dir_of, join};

use super::{Command, FileChange, SetupProposal, SetupRunner, setup_written};
use crate::actual::Actual;
use crate::place::ArtifactPath;

/// The files a proposal is computed on: the actual state with the earlier actions' edits.
struct Overlay<'a> {
    actual: &'a Actual,
    files: BTreeMap<String, Edit>,
}

/// A file as the actions so far leave it.
struct Edit {
    /// Its text; `None`: deleted.
    text: Option<String>,
    /// What to say when it cannot be written: the last action's that edits it.
    failed: String,
}

impl Overlay<'_> {
    /// A file's text; an error where it is there and cannot be read as text, so no edit is made of what it is not.
    fn get(&self, rel: &str) -> Result<Option<String>, String> {
        match self.files.get(rel) {
            Some(e) => Ok(e.text.clone()),
            None => {
                let path = ArtifactPath::base(rel).map_err(|e| e.to_string())?;
                self.actual.text(&path).map_err(|e| e.to_string())
            }
        }
    }

    fn exists(&self, rel: &str) -> bool {
        match self.files.get(rel) {
            Some(e) => e.text.is_some(),
            None => ArtifactPath::base(rel).is_ok_and(|p| self.actual.exists(&p)),
        }
    }

    /// Sets a file, for the action that says `failed`; whether it changed. One whose text cannot be read is not set.
    fn set(&mut self, rel: &str, text: Option<String>, failed: &str) -> Result<bool, String> {
        if self.get(rel)? == text {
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
                let after = text.clone().map(|t| format.format_text(t, rel));
                let changed = before != after;
                changed.then(|| FileChange { change: setup_written(path, before, after), failed: failed.clone() })
            })
            .collect()
    }
}

/// `text` with the `missing` patterns added at its end, under `header` when it lacks it.
fn with_patterns(text: &str, header: &str, missing: &[&String]) -> String {
    let mut new = text.to_owned();
    if !new.is_empty() && !new.ends_with('\n') {
        new.push('\n');
    }
    if !header.is_empty() && !text.lines().any(|l| l.trim() == header) {
        if !new.is_empty() {
            new.push('\n');
        }
        new.push_str(header);
        new.push('\n');
    }
    for p in missing {
        new.push_str(p);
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
    commands: Vec<Command>,
    /// The packages it needs that the unit does not declare (05.82).
    waiting: Vec<DevPackage>,
    /// Why, as an extension says it of each thing it adds (05.70).
    whys: Vec<String>,
}

impl Doing<'_, '_> {
    fn put(&mut self, rel: String, text: Option<String>) -> Result<(), String> {
        if self.overlay.set(&rel, text, self.failed)? {
            self.changed.push(rel);
        }
        Ok(())
    }

    /// Waits for the `packages` the unit does not declare, if any (05.82).
    fn need(&mut self, packages: &[DevPackage]) {
        self.waiting.extend(self.runner.missing_packages(self.unit, packages));
    }

    /// The ignore file of each file of the role, else the unit's one: the first of the names that exists, else
    /// the last (05.93).
    fn ignore_files(&self, e: &IgnoreEdit) -> Vec<String> {
        let first = |names: Vec<String>| names.iter().find(|n| self.overlay.exists(n)).or(names.last()).cloned();
        let Some(role) = &e.per else {
            return first(e.file.iter().filter_map(|f| join(self.unit, f.as_str())).collect()).into_iter().collect();
        };
        let name = |path: &String| {
            let dir = match dir_of(path) {
                "" => String::new(),
                d => format!("{d}/"),
            };
            let filled = |t: &Template<IgnoreHole>| {
                t.fill(|hole| match hole {
                    IgnoreHole::Path => path.as_str().into(),
                    IgnoreHole::Dir => dir.as_str().into(),
                })
            };
            first(e.file.iter().map(filled).collect())
        };
        (self.unit_files)(role).iter().filter_map(name).collect()
    }

    /// The patterns each ignore file lacks, added (unless a pattern of `unless` matches it).
    fn ignore(&mut self, e: &IgnoreEdit) -> Result<(), String> {
        for file in self.ignore_files(e) {
            let text = self.overlay.get(&file)?.unwrap_or_default();
            let have: BTreeSet<&str> = text.lines().map(str::trim).collect();
            let missing: Vec<&String> = e.patterns.iter().filter(|p| !have.contains(p.as_str())).collect();
            if !missing.is_empty() && !e.unless.iter().any(|u| u.is_match(&text)) {
                self.put(file, Some(with_patterns(&text, &e.header, &missing)))?;
            }
        }
        Ok(())
    }

    fn step(&mut self, setup: &Setup, step: &SetupStep) -> Result<(), String> {
        let unit = self.unit;
        let at = |rel: &str| join(unit, rel).ok_or_else(|| format!("{rel} is not a path in the repository"));
        match step {
            SetupStep::Toml(_) | SetupStep::Json(_) | SetupStep::Yaml(_) | SetupStep::Ini(_) => {
                let file = at(step.file().unwrap_or_default())?;
                let before = self.overlay.get(&file)?;
                if let Some(edit) = file_edit(step, before.as_deref()).map_err(|e| format!("{file}: {e}"))? {
                    self.put(file, Some(edit.text))?;
                }
            }
            SetupStep::Ignore(e) => self.ignore(e)?,
            SetupStep::AddTool(tool) => {
                let package = setup.needs.as_ref().and_then(|n| self.runner.tool_package(&n.ecosystem, tool));
                self.need(&package.into_iter().collect::<Vec<_>>());
            }
            SetupStep::AddPackage { name, version } => {
                self.need(&[DevPackage { name: name.clone(), version: version.clone() }]);
            }
            SetupStep::Template { file, template } => {
                let file = at(file)?;
                if !self.overlay.exists(&file) {
                    let text = setup.templates.get(template).ok_or(format!("no template {template}"))?;
                    self.put(file, Some(text.clone()))?;
                }
            }
            SetupStep::Operation { creates: Some(c), .. } if self.overlay.exists(&at(c)?) => {}
            SetupStep::Operation { tool, op, creates } => {
                let creates = creates.as_deref().map(at).transpose()?;
                let (unit, failed) = (unit.to_owned(), self.failed.to_owned());
                self.commands.push(Command { unit, tool: tool.clone(), op: op.clone(), creates, failed });
            }
            SetupStep::Delete(path) => {
                let file = at(path)?;
                if self.overlay.exists(&file) {
                    self.put(file, None)?;
                }
            }
            SetupStep::Extension { code, value } => match self.runner.extension(setup, code, unit, value) {
                SetupResponse::NothingToDo => {}
                SetupResponse::Failed(why) => return Err(why),
                SetupResponse::Proposed { edits, packages, whys } => {
                    for e in edits {
                        match e {
                            FileEdit::Write { path, content } => self.put(at(&path)?, Some(content))?,
                            FileEdit::Delete { path } => self.put(at(&path)?, None)?,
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
    let file = action.step.file().unwrap_or("the files it changes");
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
    commands: Vec<Command>,
    waiting: Vec<DevPackage>,
}

impl Proposing<'_> {
    fn add(&mut self, action: &SetupAction, changed: &[String], commands: Vec<Command>, whys: Vec<String>) {
        let line = action.what.fill(|ActionHole::Files| changed.join(", ").into());
        if !self.what.contains(&line) {
            self.what.push(line);
        }
        for w in action.why.iter().cloned().chain(whys) {
            if !self.whys.contains(&w) {
                self.whys.push(w);
            }
        }
        self.commands.extend(commands);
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
                commands: Vec::new(),
                waiting: Vec::new(),
                whys: Vec::new(),
            };
            doing.step(setup, &action.step).map_err(|e| format!("{}: {failed} ({e})", setup.title))?;
            let (changed, commands, whys) = (doing.changed, doing.commands, doing.whys);
            for p in doing.waiting {
                if !self.waiting.contains(&p) {
                    self.waiting.push(p);
                }
            }
            if !changed.is_empty() || !commands.is_empty() {
                made.extend(&action.id);
                self.add(action, &changed, commands, whys);
            }
        }
        Ok(())
    }
}

/// A waiting setup's note (05.82): `<setup>: waiting for test dependencies: a>=1, b; add them …`.
fn waiting(setup: &Setup, packages: &[DevPackage]) -> String {
    let kind = setup.needs.as_ref().map_or(NeedRole::Dev, |n| n.role).words();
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
        let overlay = Overlay { actual, files: BTreeMap::new() };
        let mut proposing =
            Proposing { overlay, what: Vec::new(), whys: Vec::new(), commands: Vec::new(), waiting: Vec::new() };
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
            let (files, commands) = (proposing.overlay.files.len(), proposing.commands.len());
            notes.extend(proposing.unit(by, setup, unit).err());
            if proposing.overlay.files.len() > files || proposing.commands.len() > commands {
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
        if proposing.overlay.files.is_empty() && proposing.commands.is_empty() {
            continue;
        }
        out.push(SetupProposal {
            setup: setup.id.clone(),
            title: setup.title.clone(),
            what: proposing.what,
            why: rendered_why(setup.why.as_ref(), &proposing.whys),
            files: proposing.overlay.changes(format),
            commands: proposing.commands,
        });
    }
    (out, notes)
}
