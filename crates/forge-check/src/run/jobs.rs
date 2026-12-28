//! One enforcement's job in a unit: what its kind runs, on which files, and whether it is already decided.

use std::collections::BTreeSet;

use forge_core::relpath::{deepest, seen_from, within};
use forge_model::{EnforcementHere, Places as _, RuleInUnit, ScopePath};
use forge_packs::ids::RoleName;
use forge_packs::model::file_set::EntryFiles;
use forge_packs::model::files::FilesCheck;
use forge_packs::model::grep::Grep;
use forge_packs::model::items::{Action, AstGrep, BaseRef, Enforcement, Phase, Rule, RunCheck, Runs, ScopeFiles};
use forge_packs::model::settings::Settings;
use forge_packs::model::support::{InEach, RoleMarker};
use forge_packs::model::values::FilePatterns;
use forge_tools::config::FoundConfig;

use super::{Check, Planned};
use crate::change::Coverage;
use crate::exec::files::{Around, Set, Tree, files_via};
use crate::exec::{self, ActionMode, Codes, Done, Exec, Job, Places, ProjectPlace, Voice, Work};
use crate::host::{Held, dependencies};
use crate::outcome::{Part, RuleRun, Skip};
use crate::policy::{Fixes, PhaseMode, Relative, RunPolicy, Step, traits};

impl<'c> Check<'_, '_, 'c> {
    /// A `tool` enforcement runs nothing while a rule the run takes runs its tool in the unit: that rule reports the
    /// tool's diagnostics. Run without one (the rule alone, 04.84), the tool runs the whole action of the first
    /// rule that runs it there (a formatter's run reports layout, not the tool's checks), and the job is the rule's: its
    /// codes switched on here are the candidates, every diagnostic when it names none. Where no active rule runs the
    /// tool, an enforcement that names codes borrows the first rule of the catalog that runs it (04.48).
    ///
    /// Codes switched on on the tool's command line (`select`) are not the project's own run's: the job always runs, as
    /// the rule it borrows runs, which takes every finding of operations that say `select` (06.173).
    fn tool_job(
        &self,
        unit: &UnitJobs<'_, 'c>,
        here: &EnforcementHere<'c>,
        at: &EnforcementAt<'_>,
    ) -> Option<Planned<'c>> {
        let tool = &here.enforcement.tool_check()?.tool;
        if !here.in_effect() || unit.lint_only() {
            return None;
        }
        let spec = self.catalog().tool(tool);
        let selects = spec.is_some_and(|spec| spec.selects());
        let selecting = |a: &Action| match a {
            Action::Tool { tool: of, op, takes, .. } if of == tool && takes.codes.is_none() => {
                spec.and_then(|spec| spec.operations.get(op)).is_some_and(|op| !op.select.is_empty())
            }
            _ => false,
        };
        let runs_it = |r: &&RunCheck| {
            r.phase != Phase::Format
                && if selects { r.actions().all(selecting) } else { r.actions().any(|a| a.is_run_of(tool)) }
        };
        let runs = |pr: &forge_model::PlannedRule<'c>| -> Option<&'c RunCheck> {
            pr.units
                .iter()
                .filter(|ru| ru.unit == unit.ru.unit)
                .flat_map(|ru| &ru.enforcements)
                .filter(|h| h.in_effect())
                .filter_map(|h| h.enforcement.run())
                .find(runs_it)
        };
        if !selects && self.plan.rules().any(|pr| self.selected(pr.rule) && runs(pr).is_some()) {
            return None;
        }
        let codes = here.codes_on().filter(|c| !c.is_empty());
        // No rule runs the tool here (its run is the project's linter elsewhere, such as ruff where the project
        // lints or formats with its own tools): the first rule that runs it lends its action, and only the
        // enforcement's codes count.
        let lent = || {
            codes.as_ref()?;
            self.plan.rules().flat_map(|pr| &pr.rule.enforce).filter_map(Enforcement::run).find(runs_it)
        };
        let Some(r) = self.plan.rules().find_map(runs).or_else(lent) else {
            let why = format!("no rule says how {tool} runs with an operation that takes codes (`select`)");
            let job = || KindJob::decided(Done::skipped(Skip::ByAction(why)));
            return selects.then(|| unit.planned(at.part, Step::Phase(Phase::Lint), job()));
        };
        let mut data = unit.data.clone();
        data.dependencies = dependencies(self.plan, unit.ru.unit);
        let alone = UnitJobs {
            rule: unit.rule,
            ru: unit.ru,
            files: unit.files.clone(),
            deleted: unit.deleted.clone(),
            data,
            codes: codes.map_or(Codes::Every, |c| Codes::Only(c.into_iter().collect())),
            gate: unit.gate.clone(),
        };
        let mut job = self.run_job(&alone, r, at);
        // Its whole action: the tool's report, never a fixer's rewrite of what the rule does not judge.
        if let Work::Run { mode, .. } = &mut job.work
            && !selects
        {
            *mode = ActionMode::Whole;
        }
        Some(alone.planned(at.part, Step::Phase(r.phase), job))
    }

    /// The rule's fix in a unit (04.78, 08.39): run in its rule's earliest step, before what it fixes is judged;
    /// none where fixes are not applied or the rule runs lint-only.
    pub(super) fn fix_job(&self, policy: &RunPolicy, unit: &UnitJobs<'_, 'c>) -> Option<Planned<'c>> {
        let fix = unit.rule.fix.as_ref()?;
        if policy.fixes == Fixes::NotApplied || unit.lint_only() {
            return None;
        }
        let step = unit
            .rule
            .enforce
            .iter()
            .filter_map(Enforcement::step)
            .min_by_key(|st| Step::ORDER.iter().position(|o| o == st))
            .unwrap_or(Step::Phase(Phase::Lint));
        let files = self.without_links(&unit.files);
        let (places, elsewhere) = self.places(unit, &fix.apply, Some((&files, &[])));
        let done = given(&files).or(elsewhere);
        let job = KindJob { places, ..KindJob::of(Work::Fix(fix), files, done) };
        Some(unit.planned(Part::Fix, step, job))
    }

    /// One enforcement's job in a unit; none when it runs nothing here (a `tool` enforcement whose tool another rule
    /// runs, one not in effect, or one a lint-only run leaves out).
    pub(super) fn enforcement_job(
        &self,
        unit: &UnitJobs<'_, 'c>,
        here: &EnforcementHere<'c>,
        at: &EnforcementAt<'_>,
    ) -> Option<Planned<'c>> {
        let e = here.enforcement;
        if let Enforcement::Tool(_) = e {
            return self.tool_job(unit, here, at);
        }
        let step = e.step()?;
        if !here.in_effect() || (unit.lint_only() && !e.runs_phase(Phase::Lint)) {
            return None;
        }
        // 08.28: what compares with a base does not apply where the run has none.
        if e.compares_with_base() && at.exec.policy.relative == Relative::NotApplicable {
            let job = KindJob::decided(Done::of(RuleRun::NotApplicable));
            return Some(unit.planned(at.part, step, job));
        }
        let job = match e {
            Enforcement::Grep(g) => self.grep_job(unit, at.exec, g),
            Enforcement::AstGrep(a) => self.ast_grep_job(unit, at.exec, a),
            Enforcement::Run(r) => self.run_job(unit, r, at),
            Enforcement::Settings(s) => self.settings_job(unit, s, at.exec.coverage),
            Enforcement::Files(f) => self.files_job(unit, f, at),
            Enforcement::Tool(_) => return None, // its own job, above
        };
        Some(unit.planned(at.part, step, job))
    }

    /// The files a pattern of `of` reads: of those in scope the entry's, and the deleted ones too when it counts.
    fn pattern_files(&self, unit: &UnitJobs<'_, 'c>, exec: &Exec<'_>, of: &EntryFiles, counts: bool) -> Vec<String> {
        let deleted = if counts { unit.deleted.as_slice() } else { &[] };
        self.of_entry(unit, exec, of, unit.files.iter().chain(deleted).cloned().collect())
    }

    /// Of `files`, there or deleted, those of the entry.
    fn of_entry(&self, unit: &UnitJobs<'_, 'c>, exec: &Exec<'_>, of: &EntryFiles, files: Vec<String>) -> Vec<String> {
        if of.is_every_file() {
            return files;
        }
        let tree = Tree::new(exec, unit.rule, &unit.data);
        let of_unit = files.iter().map(|f| tree.path_of(f)).collect();
        Set::of_the_scope(&tree, of, &[]).take(of_unit).iter().map(|f| tree.repo(f)).collect()
    }

    /// A `grep`: prose is read only where the entry or the scope names it (04.32).
    fn grep_job(&self, unit: &UnitJobs<'_, 'c>, exec: &Exec<'_>, g: &'c Grep) -> KindJob<'c> {
        let mut files = self.pattern_files(unit, exec, &g.of, g.mode.is_some());
        let scope = match &unit.rule.scope.files {
            ScopeFiles::Matching(files) => Some(files),
            ScopeFiles::All => None,
        };
        let roles = self.facts().roles();
        let prose = |role: &RoleName| roles.get(role).is_some_and(|r| r.markers().contains(&RoleMarker::Prose));
        if !g.of.set.files.iter().chain(scope).flat_map(FilePatterns::included_roles).any(prose) {
            files.retain(|f| !self.facts().is_marked(RoleMarker::Prose, f));
        }
        let done = given(&files);
        KindJob::of(Work::Grep(g), files, done)
    }

    /// An `ast-grep`: its type questions go to its language's service; it is not in effect where a package that gives
    /// the types it asks for is not installed (04.86).
    fn ast_grep_job(&self, unit: &UnitJobs<'_, 'c>, exec: &Exec<'_>, a: &'c AstGrep) -> KindJob<'c> {
        let files = self.pattern_files(unit, exec, &a.of, a.mode.is_some());
        let languages = &self.catalog().ecosystems().languages;
        let types = (a.of.language.as_ref().and_then(|l| languages.get(l)).or(unit.ru.scope.language()))
            .and_then(|l| l.types.as_ref())
            .filter(|tool| self.catalog().tool(tool).is_some_and(|t| t.language_server.is_some()));
        let lacking = || {
            let packages: Vec<String> =
                self.tools.lacking(&unit.data.dir, &a.typed_by).iter().map(|n| n.name.clone()).collect();
            (!packages.is_empty()).then(|| Done::skipped(Skip::Lacks(packages)))
        };
        let done = given(&files).or_else(lacking);
        KindJob::of(Work::AstGrep(a, types), files, done)
    }

    /// What an `ast-grep` writes in place of its matches (`fix`), before anything is judged (04.135); none where fixes are not applied
    /// or the rule runs lint-only.
    pub(super) fn rewrite_job(
        &self,
        unit: &UnitJobs<'_, 'c>,
        exec: &Exec<'_>,
        here: &EnforcementHere<'c>,
    ) -> Option<Planned<'c>> {
        let a = here.enforcement.ast_grep().filter(|a| a.fixes && here.in_effect())?;
        if exec.policy.fixes == Fixes::NotApplied || unit.lint_only() {
            return None;
        }
        let KindJob { files, done, work: Work::AstGrep(_, types), .. } = self.ast_grep_job(unit, exec, a) else {
            return None;
        };
        let job = KindJob::of(Work::Rewrite(a, types), self.without_links(&files), done);
        Some(unit.planned(Part::Fix, Step::ORDER[0], job))
    }

    /// A `run`: its action, voice and files by the run policy (08.22–08.24), and what a changed file stands for
    /// (`files_via`, 04.129).
    fn run_job(&self, unit: &UnitJobs<'_, 'c>, r: &'c RunCheck, at: &EnforcementAt<'_>) -> KindJob<'c> {
        let (exec, change) = (at.exec, at.exec.coverage.change());
        let in_edit = exec.policy.phase_mode == PhaseMode::AfterEdit;
        let mut files = self.without_links(&self.of_entry(unit, exec, &r.of, unit.files.clone()));
        let deleted = self.of_entry(unit, exec, &r.of, unit.deleted.clone());
        let mut touched: Vec<String> = files.iter().chain(&deleted).cloned().collect();
        // what it watches says something of every file: what reads files reads them all at the end of the turn (04.76)
        let waits = in_edit && (r.on_files.is_some() || r.whole.takes_the_rules_files(self.catalog()));
        let watched = if waits { Vec::new() } else { self.watched(unit, exec, r, in_edit) };
        let by_watch = !watched.is_empty();
        let mode =
            if change.is_some() && r.on_files.is_some() && !by_watch { ActionMode::Files } else { ActionMode::Whole };
        let runs = mode.runs(r);
        touched.extend(watched);
        if by_watch {
            files = self.without_links(&self.of_entry(unit, exec, &r.of, self.every_file(unit.ru)));
        }
        // what the change holds of what makes it due; after one edit, what else it holds is not known
        let there: Vec<&String> = match change {
            Some(c) if !in_edit => touched.iter().filter(|f| c.existing.contains(*f)).collect(),
            _ => Vec::new(),
        };
        let touched_there = change.map(|_| (touched.as_slice(), there.as_slice()));
        let (places, elsewhere) = self.places(unit, runs, touched_there);
        let mut done = due(exec.coverage, !touched.is_empty()).or(elsewhere);
        if mode == ActionMode::Files {
            if let Some((_, rules)) = &r.files_via {
                let around = Around { root: self.git.root(), unit: &unit.data, files: &unit.data.listing };
                files = files_via(&around, rules, &files);
            }
            done = done.or_else(|| given(&files));
        } else if by_watch && runs.takes_the_rules_files(self.catalog()) {
            done = done.or_else(|| given(&files));
        }
        let wanted = !there.is_empty();
        let voice = if change.is_some() && in_edit && traits(r.phase).alone { Voice::Silent } else { Voice::Reported };
        KindJob { places, wanted, ..KindJob::of(Work::Run { check: r, mode, voice }, files, done) }
    }

    /// The changed files whose change makes a run due, whole (`when_changed`, 04.76): below its
    /// unit, or but after an edit the configuration its tool reads for it, wherever that is; of a file the tool shares,
    /// only a change that is of it.
    fn watched(&self, unit: &UnitJobs<'_, 'c>, exec: &Exec<'_>, r: &RunCheck, in_edit: bool) -> Vec<String> {
        let Some(change) = exec.coverage.change().filter(|_| !r.when_changed.is_empty()) else { return Vec::new() };
        let (facts, dir) = (self.facts(), unit.data.dir.as_str());
        let tool = match &r.whole.action {
            Action::Tool { tool, .. } => self.catalog().tool(tool),
            _ => None,
        };
        let at = (self.git.root(), exec.coverage);
        let configs: Vec<FoundConfig> =
            tool.filter(|_| !in_edit).into_iter().flat_map(|tool| exec::settings::configs(tool, at, dir)).collect();
        let watches = |dir: &str, p: &String| facts.holds(&r.when_changed, dir, ScopePath::of(p));
        let meant = |p: &&String| watches(dir, p) || configs.iter().any(|c| c.file == **p && watches(&c.dir, p));
        let changed = change.changed.iter().filter(meant);
        changed.filter(|p| tool.is_none_or(|tool| exec::settings::is_of(tool, at, p))).cloned().collect()
    }

    /// Where something runs for a unit (08.72): what runs in each project, in those the unit holds, or the one it is in; on
    /// a change, only in those of the files that make it due (`touched`: all of them, and those it says when none has a
    /// project). With none it is not due there.
    fn places(
        &self,
        unit: &UnitJobs<'_, 'c>,
        runs: &Runs,
        touched: Option<(&[String], &[&String])>,
    ) -> (Places, Option<Done>) {
        let Some(InEach::Holding(manifest)) = runs.in_each(self.catalog()) else {
            return (Places::unit(), None);
        };
        let units = self.facts().units();
        let all = self.facts().projects(manifest);
        let of = |path: &str| deepest(&all, path);
        let own = of(&unit.data.dir);
        let here = |p: &&String| units.of_path(p) == unit.ru.unit || Some(*p) == own;
        let dirs: BTreeSet<&String> = match touched {
            Some((files, _)) => files.iter().filter_map(|f| of(f)).filter(here).collect(),
            None => all.iter().filter(here).collect(),
        };
        let place = |p: &&String| {
            let holds = units.of_path(p);
            let mut data = if holds == unit.ru.unit {
                unit.data.clone()
            } else {
                // the project the unit is in: what the rule reads is still of the unit
                let dir = units.get(holds).dir();
                let seen =
                    |files: &Vec<String>| files.iter().map(|f| seen_from(dir, &unit.data.repo_path(f))).collect();
                let roles = unit.data.roles.iter().map(|(role, files)| (role.clone(), seen(files))).collect();
                Held { facts: unit.data.facts.clone(), roles, ..Held::at(dir) }
            };
            data.dependencies = dependencies(self.plan, holds);
            let sub = within(&data.dir, p).unwrap_or_default().to_owned();
            ProjectPlace { unit: data, sub }
        };
        let places: Vec<ProjectPlace> = dirs.iter().map(place).collect();
        let homeless = touched.and_then(|(_, there)| there.iter().find(|f| of(f).is_none()));
        let done = places.is_empty().then(|| match homeless {
            Some(file) => Done::skipped(Skip::NothingToRead(format!("no {manifest} is above {file}"))),
            None => Done::of(RuleRun::NotDue),
        });
        (Places::Projects(places), done)
    }

    /// A `settings` check: the files in scope; due when one changed or was deleted, or when the change touches the config
    /// the unit reads (04.50).
    fn settings_job(&self, unit: &UnitJobs<'_, 'c>, s: &'c Settings, coverage: &Coverage) -> KindJob<'c> {
        let config = || exec::settings::config_changed(s, self.tools, self.git.root(), coverage, &unit.data.dir);
        let touched = !unit.files.is_empty() || !unit.deleted.is_empty() || config();
        KindJob::of(Work::Settings(s), unit.files.clone(), due(coverage, touched))
    }

    /// A `files` check: the files in scope and the deleted ones; with `base: branch` in a run comparing with
    /// branch-start, the branch's (08.15).
    fn files_job(&self, unit: &UnitJobs<'_, 'c>, f: &'c FilesCheck, at: &EnforcementAt<'_>) -> KindJob<'c> {
        let mut files = unit.files.clone();
        files.extend(unit.deleted.iter().cloned());
        // one edit says nothing yet of what is judged across files
        let one_edit = at.exec.policy.phase_mode == PhaseMode::AfterEdit && f.across_files();
        let done = due(at.exec.coverage, (!files.is_empty() || f.looks_elsewhere()) && !one_edit);
        let mut on_branch = false;
        if let (Some(bc), BaseRef::Branch) = (at.branch, f.base) {
            files = self.files_in_scope(unit.ru, bc);
            files.extend(self.deleted_in_scope(unit.ru, at.exec.root, bc));
            on_branch = true;
        }
        KindJob { on_branch, ..KindJob::of(Work::Files(f), files, done) }
    }

    /// Symbolic links are left out of what a program is given: it would read what they point to, judged at its own path
    /// (08.70).
    fn without_links(&self, files: &[String]) -> Vec<String> {
        files.iter().filter(|f| !self.facts().files().is_link(f)).cloned().collect()
    }
}

/// Whether what judges a place (a whole action, a `settings` or `files` check) is due (08.22), as the job it is decided
/// to be when it is not: always in the full report; in a change, when the change touched what it judges or watches.
fn due(coverage: &Coverage, touched: bool) -> Option<Done> {
    (coverage.change().is_some() && !touched).then(|| Done::of(RuleRun::NotDue))
}

/// The same of what reads only the files it is given (a pattern, a fix, a files action): due when there is one.
fn given(files: &[String]) -> Option<Done> {
    files.is_empty().then(|| Done::of(RuleRun::NotDue))
}

/// A rule in one unit, as its jobs are prepared.
pub(super) struct UnitJobs<'a, 'c> {
    pub(super) rule: &'c Rule,
    pub(super) ru: &'a RuleInUnit<'c>,
    /// The files of the coverage in its scope.
    pub(super) files: Vec<String>,
    /// The change's deleted files in its scope.
    pub(super) deleted: Vec<String>,
    pub(super) data: Held,
    pub(super) codes: Codes,
    /// Why every job here is skipped, if it is.
    pub(super) gate: Option<Skip>,
}

impl<'c> UnitJobs<'_, 'c> {
    /// Whether the rule runs only its `lint` runs (a scratch run, 08.26).
    fn lint_only(&self) -> bool {
        self.codes != Codes::Every
    }

    /// A job of the rule here; skipped by the gate unless already decided.
    fn planned(&self, part: Part, step: Step, job: KindJob<'c>) -> Planned<'c> {
        let done = job.done.or_else(|| self.gate.clone().map(Done::skipped));
        let work = job.work;
        Planned {
            job: Job {
                rule: self.rule,
                unit: self.data.clone(),
                part,
                step,
                work,
                files: job.files,
                codes: self.codes.clone(),
                reported: None,
                shared: None,
                places: job.places,
                wanted: job.wanted,
            },
            done,
            unit: self.ru.unit,
            on_branch: job.on_branch,
        }
    }
}

/// What an enforcement's job is prepared with.
pub(super) struct EnforcementAt<'a> {
    /// The run over its change.
    pub(super) exec: &'a Exec<'a>,
    /// The branch's change, when `base: branch` enforcements judge it (08.15).
    pub(super) branch: Option<&'a Coverage>,
    pub(super) part: Part,
}

/// What an enforcement's kind runs: its work, its files, whether it is already decided, and whether it judges
/// the branch's change.
struct KindJob<'c> {
    work: Work<'c>,
    files: Vec<String>,
    done: Option<Done>,
    on_branch: bool,
    places: Places,
    wanted: bool,
}

impl<'c> KindJob<'c> {
    /// Decided without running.
    fn decided(done: Done) -> KindJob<'c> {
        KindJob::of(Work::Decided, Vec::new(), Some(done))
    }

    fn of(work: Work<'c>, files: Vec<String>, done: Option<Done>) -> KindJob<'c> {
        KindJob { work, files, done, on_branch: false, places: Places::unit(), wanted: false }
    }
}
