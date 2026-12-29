//! What the jobs of a step share, so that nothing runs twice: a project several units see (08.72), a whole run of units
//! that would run the same (08.67), what a rule's fix reported (04.81).

use std::collections::BTreeMap;

use forge_core::ids::{RuleId, ToolId};
use forge_core::relpath::{join, under, within};
use forge_packs::model::items::{Action, Enforcement, Phase};
use forge_tools::ResolvedTool;
use forge_tools::config::location;

use super::Planned;
use crate::exec::{ActionMode, Done, Exec, Job, Places, SharedRun, Work};
use crate::host::Held;
use crate::outcome::{Part, RuleRun};
use crate::policy::traits;

/// 08.72: each project a rule's operation runs in is one job's: that of the unit holding it when it is due, else the
/// first that has it. A job left with none is another's.
pub(super) fn share_projects(planned: &mut [Planned<'_>], indices: &[usize]) {
    let mut owners: BTreeMap<(RuleId, Part, String), usize> = BTreeMap::new();
    for &i in indices {
        let job = &planned[i].job;
        let Places::Projects(projects) = &job.places else { continue };
        for p in projects {
            let owner = owners.entry((job.rule.id.clone(), job.part, p.dir())).or_insert(i);
            if p.unit.dir == job.unit.dir {
                *owner = i;
            }
        }
    }
    for &i in indices {
        let Planned { job, done, .. } = &mut planned[i];
        let (rule, part) = (&job.rule.id, job.part);
        let Places::Projects(projects) = &mut job.places else { continue };
        projects.retain(|p| owners.get(&(rule.clone(), part, p.dir())) == Some(&i));
        if projects.is_empty() {
            *done = Some(Done::of(RuleRun::NotDue));
        }
    }
}

/// 08.67: a rule's whole tool or extension runs in a unit and the units under it are one run when they would
/// run the same (the same resolved tools, environments and config locations); a tool run with units under it
/// that run apart is given its units' own files where its files action only reads them. `units`: every unit's directory.
pub(super) fn share_runs(units: &[String], exec: &Exec<'_>, planned: &mut [Planned<'_>], indices: &[usize]) {
    for jobs in whole_runs(planned, indices) {
        let mut left: Vec<(usize, String)> =
            jobs.into_iter().filter_map(|i| Some((i, runs_as(exec, &planned[i].job)?))).collect();
        while !left.is_empty() {
            let (first, run) = left.remove(0);
            let joins = |(i, theirs): &(usize, String)| {
                *theirs == run && is_below(&planned[first].job.unit.dir, &planned[*i].job.unit.dir)
            };
            let (below, others): (Vec<_>, Vec<_>) = left.into_iter().partition(joins);
            left = others;
            let group: Vec<usize> = std::iter::once(first).chain(below.into_iter().map(|(i, _)| i)).collect();
            let shared = shared_run(units, &group.iter().map(|i| &planned[*i].job).collect::<Vec<_>>());
            for i in group {
                planned[i].job.shared.clone_from(&shared);
            }
        }
    }
}

/// The whole tool and extension runs in a unit, by rule and part, the units above others first.
fn whole_runs(planned: &[Planned<'_>], indices: &[usize]) -> Vec<Vec<usize>> {
    let mut by_rule: BTreeMap<(&RuleId, Part), Vec<usize>> = BTreeMap::new();
    for &i in indices {
        let job = &planned[i].job;
        if let Work::Run { check, mode: ActionMode::Whole, .. } = job.work
            && matches!(check.whole.action, Action::Tool { .. } | Action::Extension { .. })
            && matches!(job.places, Places::At(_))
        {
            by_rule.entry((&job.rule.id, job.part)).or_default().push(i);
        }
    }
    let mut runs: Vec<Vec<usize>> = by_rule.into_values().collect();
    for jobs in &mut runs {
        jobs.sort_by_key(|i| planned[*i].job.unit.dir.len());
    }
    runs
}

/// Whether the unit at `dir` is another one, under that at `top`.
fn is_below(top: &str, dir: &str) -> bool {
    dir != top && under(top, dir)
}

/// The one run of `jobs`, the first in the unit above the others'; `None` when that is the first's own run.
fn shared_run(units: &[String], jobs: &[&Job<'_>]) -> Option<SharedRun> {
    let (first, below) = jobs.split_first()?;
    let Work::Run { check, .. } = first.work else { return None };
    let top = &first.unit.dir;
    let dirs: Vec<String> = jobs.iter().map(|job| job.unit.dir.clone()).collect();
    let apart: Vec<String> = units.iter().filter(|d| is_below(top, d) && !dirs.contains(d)).cloned().collect();
    if below.is_empty() && apart.is_empty() {
        return None;
    }
    let on_files = !apart.is_empty()
        && matches!(check.whole.action, Action::Tool { .. })
        && check.on_files.is_some()
        && !traits(check.phase).alone;
    let judged: Vec<String> = jobs.iter().flat_map(|job| &job.files).cloned().collect();
    Some(SharedRun {
        dir: top.clone(),
        units: dirs,
        apart,
        leader: with_units(&first.unit, below),
        files: if on_files { judged.clone() } else { Vec::new() },
        judged,
    })
}

/// The unit `top` as a run for it and the units of the jobs `below` it is given it: their dependencies it does not
/// declare, and their files and roles as its own.
fn with_units(top: &Held, below: &[&Job<'_>]) -> Held {
    let mut all = top.clone();
    for unit in below.iter().map(|job| &job.unit) {
        for (ecosystem, theirs) in &unit.dependencies {
            let declared = all.dependencies.entry(ecosystem.clone()).or_default();
            for (name, version) in theirs {
                declared.entry(name.clone()).or_insert_with(|| version.clone());
            }
        }
        let dir = within(&top.dir, &unit.dir).unwrap_or_default();
        let from_top = |files: &[String]| files.iter().filter_map(|f| join(dir, f)).collect::<Vec<_>>();
        for (role, files) in &unit.roles {
            all.roles.entry(role.clone()).or_default().extend(from_top(files));
        }
        all.listing.extend(from_top(&unit.listing));
    }
    all.listing.sort();
    all
}

/// What a whole tool run would run in its job's unit: the resolved tool (its environment with it) and the config
/// location it reads there (06.56); `None` when it cannot be resolved there.
fn runs_as(exec: &Exec<'_>, job: &Job<'_>) -> Option<String> {
    let Work::Run { check, .. } = job.work else { return None };
    let tool_there = |tool: &ToolId| {
        // what the resolution says beside the tool (06.20) changes nothing it runs
        let resolved = ResolvedTool { notes: Vec::new(), ..exec.tools.resolve(&job.unit.dir, tool).ok()? };
        let config = exec.tools.catalog().tool(tool).and_then(|s| location(s, exec.repo, &job.unit.dir));
        Some(format!("{}\0{config:?}", serde_json::to_string(&resolved).ok()?))
    };
    match &check.whole.action {
        Action::Tool { tool, op, args, takes } => Some(format!("{op} {args:?} {takes:?}\0{}", tool_there(tool)?)),
        // an extension: each tool its code entry declares, as it would run here
        Action::Extension { code, with, tools, .. } if !tools.is_empty() => {
            let there: Option<Vec<String>> = tools.iter().map(tool_there).collect();
            Some(format!("{} {with:?}\0{:?}", code.name(), there?))
        }
        _ => None,
    }
}

/// 04.81: a rule's first `lint` run on files takes what the rule's fix reported there, when that is what it would say.
pub(super) fn take_reports(exec: &Exec<'_>, planned: &mut [Planned<'_>], indices: &[usize]) {
    for &i in indices {
        let job = &planned[i].job;
        let Work::Run { check, mode: ActionMode::Files, .. } = job.work else { continue };
        let lint = |e: &Enforcement| e.run().is_some_and(|r| r.phase == Phase::Lint && r.on_files.is_some());
        let first = job.rule.enforce.iter().position(lint).map(Part::Enforcement);
        if check.phase != Phase::Lint || first != Some(job.part) {
            continue;
        }
        let fixed = planned.iter().filter(|p| p.job.part == Part::Fix && p.job.rule.id == job.rule.id);
        let there = fixed.filter(|p| p.unit == planned[i].unit).find_map(|p| p.done.as_ref()?.reports.as_ref());
        let reported = there.filter(|r| r.stands_for(exec.root, &job.files)).map(|r| r.performed.clone());
        planned[i].job.reported = reported;
    }
}
