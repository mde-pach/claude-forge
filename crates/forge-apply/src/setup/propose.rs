//! Proposing setups: each one's actions run on an overlay of the repository, in each unit it is active in.

use std::collections::BTreeSet;

use forge_core::ids::SetupId;
use forge_core::template::Template;
use forge_model::{Judge, Plan, PlannedItem, UnitId};
use forge_packs::ids::ActionId;
use forge_packs::model::items::{DependencyRole, Setup, SetupAction};
use forge_packs::model::setup::{ActionHole, WhyHole};
use forge_packs::model::values::FilePatterns;
use forge_sdk::setup::DevPackage;
use forge_tools::format::Format;

use super::action::{Doing, failed_text};
use super::overlay::Overlay;
use super::{Run, SetupProposal, SetupRunner};
use crate::actual::Actual;

/// A setup's `why` as the question says it (05.70): `{why}` joined from the actions' `why`; a `why`
/// whose `{why}` no action fills is not said, never shown with the placeholder.
fn rendered_why(template: Option<&Template<WhyHole>>, whys: &[String]) -> Option<String> {
    let joined = whys.join("; ");
    if whys.is_empty() && template.is_none_or(|t| t.holes().next().is_some()) {
        return None;
    }
    Some(template.map_or_else(|| joined.clone(), |t| t.fill(|WhyHole::Why| joined.as_str().into())))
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
        let unit_files = |list: &FilePatterns| facts.files_in(list, unit);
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
                formats: facts.catalog().engine(),
                failed,
                changed: Vec::new(),
                runs: Vec::new(),
                waiting: &mut self.waiting,
                whys: Vec::new(),
            };
            doing.step(setup, &action.step).map_err(|e| format!("{}: {failed} ({e})", setup.label))?;
            let (changed, runs, whys) = (doing.changed, doing.runs, doing.whys);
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

/// The open setups of a project plan, by `rank` then id (05.69), each computed on the repository as it is: after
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
    let mut out = Vec::new();
    let mut notes = Vec::new();
    let mut setups: Vec<_> =
        by.plan.setups().filter(|s| s.binding.proposes() && only.is_none_or(|id| *id == s.item.id)).collect();
    setups.sort_by(|a, b| (a.item.rank, &a.item.id).cmp(&(b.item.rank, &b.item.id)));
    for planned in setups {
        match proposal(by, actual, planned) {
            Ok(proposed) => out.extend(proposed),
            Err(why) => notes.extend(why),
        }
    }
    (out, notes)
}

/// One setup proposed, `None` when it has nothing to do; the notes that say why it cannot be.
fn proposal<'c>(
    by: &Proposer<'_, '_, 'c>,
    actual: &Actual,
    planned: &PlannedItem<'c, Setup>,
) -> Result<Option<SetupProposal>, Vec<String>> {
    let Some(at) = planned.placement.at() else { return Ok(None) };
    let setup = planned.item;
    let mut proposing = Proposing {
        overlay: Overlay::on(actual),
        what: Vec::new(),
        whys: Vec::new(),
        runs: Vec::new(),
        waiting: Vec::new(),
    };
    // 05.69: only where its own `when` holds; holding at the root does not carry it to the other units
    // its run atoms (an environment found, 03) judged on this machine
    let holds = |u: &UnitId| planned.placement.holds_in(*u) && by.judge.eval(&setup.when, *u).holds();
    let units = by.plan.facts().units();
    let mut open: Vec<UnitId> = at.units(units).filter(holds).collect();
    open.sort_by(|a, b| units.get(*a).dir().cmp(units.get(*b).dir()));
    let mut failed: Vec<String> = Vec::new();
    // 05.67: a unit under one it made a change in waits for the next round, judged from what that wrote
    let mut changed: Vec<&str> = Vec::new();
    for unit in open {
        let dir = units.get(unit).dir();
        if changed.iter().any(|c| forge_core::relpath::under(c, dir)) {
            continue;
        }
        let (files, runs) = (proposing.overlay.edited(), proposing.runs.len());
        failed.extend(proposing.unit(by, setup, unit).err());
        if proposing.overlay.edited() > files || proposing.runs.len() > runs {
            changed.push(dir);
        }
    }
    if !failed.is_empty() {
        return Err(failed);
    }
    // 05.82: nothing is written before the project declares every package the setup needs
    if !proposing.waiting.is_empty() {
        return Err(vec![waiting(setup, &proposing.waiting)]);
    }
    let nothing = proposing.overlay.edited() == 0 && proposing.runs.is_empty();
    Ok((!nothing).then(|| SetupProposal {
        setup: setup.id.clone(),
        title: setup.label.clone(),
        what: proposing.what,
        why: rendered_why(setup.why.as_ref(), &proposing.whys),
        files: proposing.overlay.changes(by.format),
        runs: proposing.runs,
    }))
}
