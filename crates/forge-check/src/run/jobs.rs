//! One enforcement's job in a unit: what its kind runs, on which files, and whether it is already decided.

use std::collections::BTreeSet;

use forge_core::relpath::{deepest, within};
use forge_model::{EnforcementHere, Judge, Places as _, ProjectFacts, RuleInUnit, ScopePath, UnitId};
use forge_packs::model::files::FilesCheck;
use forge_packs::model::grep::Grep;
use forge_packs::model::items::{
    Action, AstGrep, BaseRef, Enforcement, FilesVia, PatternMode, Phase, Rule, RunCheck, ScopeFiles,
};
use forge_packs::model::settings::Settings;
use forge_packs::model::support::RoleMarker;
use forge_packs::model::values::FilePatterns;

use super::{Check, Planned};
use crate::change::Coverage;
use crate::exec::{self, ActionMode, Codes, Done, Job, Places, ProjectPlace, UnitData, Voice, Work};
use crate::outcome::{Part, RuleRun, Skip};
use crate::policy::{Fixes, PhaseMode, Relative, RunPolicy, Step, traits};

impl<'c> Check<'_, '_, 'c> {
    /// A `tool` enforcement runs nothing while a rule the run takes runs its tool in the unit: that rule reports the
    /// tool's diagnostics. Run without one (the rule alone, 04.84), the tool runs the whole action of the first
    /// rule that runs it there (a formatter's run reports layout, not the tool's checks), and the job is the rule's: its
    /// codes switched on here are the candidates, every diagnostic when it names none. Where no active rule runs the
    /// tool, an enforcement that names codes borrows the first rule of the catalog that runs it (04.48).
    fn tool_job(
        &self,
        unit: &UnitJobs<'_, 'c>,
        here: &EnforcementHere<'c>,
        at: &EnforcementAt<'_, '_, 'c>,
    ) -> Option<Planned<'c>> {
        let tool = &here.enforcement.tool_check()?.tool;
        if !here.in_effect() || unit.lint_only() {
            return None;
        }
        let runs = |pr: &forge_model::PlannedRule<'c>| -> Option<&'c RunCheck> {
            pr.units
                .iter()
                .filter(|ru| ru.unit == unit.ru.unit)
                .flat_map(|ru| &ru.enforcements)
                .filter(|h| h.in_effect())
                .filter_map(|h| h.enforcement.run())
                .find(|r| r.phase != Phase::Format && r.actions().any(|a| a.is_run_of(tool)))
        };
        if self.plan.rules().any(|pr| self.selected(pr.rule) && runs(pr).is_some()) {
            return None;
        }
        let codes = here.codes_on().filter(|c| !c.is_empty());
        // No rule runs the tool here (its run is the project's linter elsewhere, such as ruff where the project
        // lints or formats with its own tools): the first rule that runs it lends its action, and only the
        // enforcement's codes count.
        let lent = || {
            codes.as_ref()?;
            self.plan
                .rules()
                .flat_map(|pr| &pr.rule.enforce)
                .filter_map(Enforcement::run)
                .find(|r| r.phase != Phase::Format && r.actions().any(|a| a.is_run_of(tool)))
        };
        let r = self.plan.rules().find_map(runs).or_else(lent)?;
        let mut data = unit.data.clone();
        data.held.dependencies = crate::host::dependencies(self.plan, unit.ru.unit);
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
        if let Work::Run { mode, .. } = &mut job.work {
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
        let (places, elsewhere) = self.places(unit.ru.unit, &fix.apply, Some((&files, &[])));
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
        at: &EnforcementAt<'_, '_, 'c>,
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
        if e.compares_with_base() && at.policy.relative == Relative::NotApplicable {
            let job = KindJob::decided(Done::of(RuleRun::NotApplicable));
            return Some(unit.planned(at.part, step, job));
        }
        let job = match e {
            Enforcement::Grep(g) => self.grep_job(unit, g),
            Enforcement::AstGrep(a) => self.ast_grep_job(unit, a),
            Enforcement::Run(r) => self.run_job(unit, r, at),
            Enforcement::Settings(s) => self.settings_job(unit, s, at.coverage),
            Enforcement::Files(f) => self.files_job(unit, f, at),
            Enforcement::Tool(_) => return None, // its own job, above
        };
        Some(unit.planned(at.part, step, job))
    }

    /// A `grep`: the files in scope (prose only when it reads prose), deleted ones too when it counts.
    fn grep_job(&self, unit: &UnitJobs<'_, 'c>, g: &'c Grep) -> KindJob<'c> {
        let mut files = self.without_prose(&unit.files, g.prose);
        if g.mode != PatternMode::Forbid {
            files.extend(unit.deleted.iter().cloned());
        }
        let done = given(&files);
        KindJob::of(Work::Grep(g), files, done)
    }

    /// An `ast-grep`: its type questions go to the language's service; it is not in effect where a package they need is
    /// not installed (04.86).
    fn ast_grep_job(&self, unit: &UnitJobs<'_, 'c>, a: &'c AstGrep) -> KindJob<'c> {
        let mut files = unit.files.clone();
        if a.mode != PatternMode::Forbid {
            files.extend(unit.deleted.iter().cloned());
        }
        let types = (unit.ru.scope.language())
            .and_then(|l| l.types.as_ref())
            .and_then(|tool| self.catalog().tool(tool))
            .and_then(|t| Some(t.language_server.as_ref()?.language.as_str()));
        let lacking = || {
            let packages: Vec<String> =
                self.tools.lacking(&unit.data.dir, &a.needs).iter().map(|n| n.name.clone()).collect();
            (!packages.is_empty()).then(|| Done::skipped(Skip::Lacks(packages)))
        };
        let done = given(&files).or_else(lacking);
        KindJob::of(Work::AstGrep(a, types), files, done)
    }

    /// A `run`: skipped where its own `when` (04.76, 11.27) does not hold; its action, voice
    /// and files by the run policy (08.22–08.24) and its `files` mapping (04.129).
    fn run_job(&self, unit: &UnitJobs<'_, 'c>, r: &'c RunCheck, at: &EnforcementAt<'_, '_, 'c>) -> KindJob<'c> {
        if !at.judge.eval(&r.when, unit.ru.unit).holds() {
            return KindJob::decided(Done::skipped(Skip::Unmet(None)));
        }
        // a rule with no scope and a `when_changed` judges only those files: it is due when one changes (04.76)
        let unscoped = unit.rule.scope.language.is_none() && matches!(unit.rule.scope.files, ScopeFiles::All);
        let dir = unit.data.dir.as_str();
        let watched = |fs: &[String]| -> Vec<String> {
            fs.iter().filter(|p| matches_patterns(self.facts(), &r.when_changed, dir, p)).cloned().collect()
        };
        let (files, deleted) = if unscoped && !r.when_changed.is_empty() {
            (watched(&self.without_links(&unit.files)), watched(&unit.deleted))
        } else {
            (self.without_links(&unit.files), unit.deleted.clone())
        };
        let in_scope = (dir, files.as_slice(), deleted.as_slice());
        let (mode, voice, mut files, touched) = self.run_mode(at.policy, at.coverage, r, in_scope);
        // whole because its configuration changed, which says something of every file (08.23)
        let by_config = mode == ActionMode::Whole && r.on_files.is_some() && at.coverage.change().is_some();
        if by_config {
            files = self.without_links(&self.every_file(unit.ru));
        }
        // what the change holds of what makes it due; after one edit, what else it holds is not known
        let there: Vec<&String> = match at.coverage.change() {
            Some(c) if at.policy.phase_mode != PhaseMode::AfterEdit => {
                touched.iter().filter(|f| c.existing.contains(*f)).collect()
            }
            _ => Vec::new(),
        };
        let touched_there = at.coverage.change().map(|_| (touched.as_slice(), there.as_slice()));
        let (places, elsewhere) = self.places(unit.ru.unit, mode.action(r), touched_there);
        let mut done = due(at.coverage, !touched.is_empty()).or(elsewhere);
        if mode == ActionMode::Files {
            if let FilesVia::Data(_, rules) = &r.files_via {
                files = exec::files::files_via(self.git.root(), rules, &unit.data, &files);
            }
            done = done.or_else(|| given(&files));
            if matches!(r.files_via, FilesVia::Tool) {
                files.clear();
            }
        }
        if by_config && self.reads_the_rules_files(&r.whole) {
            done = done.or_else(|| given(&files));
        }
        let wanted = !there.is_empty();
        KindJob { places, wanted, ..KindJob::of(Work::Run { check: r, mode, voice }, files, done) }
    }

    /// Whether `action` is an operation that is given the rule's files (06.71).
    fn reads_the_rules_files(&self, action: &Action) -> bool {
        let Action::Tool { tool, op, args, .. } = action else { return false };
        let op = self.catalog().tool(tool).and_then(|t| t.operations.get(op));
        op.is_some_and(|op| op.reads_the_rules_files(args))
    }

    /// Where `action` runs for a unit (08.72): an operation run in each project, in those the unit holds, or the one it
    /// is in; on a change, only in those of the files that make it due (`touched`: all of them, and those it says when none
    /// has a project). With none it is not due there.
    fn places(
        &self,
        unit: UnitId,
        action: &Action,
        touched: Option<(&[String], &[&String])>,
    ) -> (Places, Option<Done>) {
        let manifest = match action {
            Action::Tool { tool, op, .. } => self.catalog().tool(tool).and_then(|t| t.operations.get(op)),
            _ => None,
        };
        let Some(manifest) = manifest.and_then(|op| op.in_each_project.as_deref()) else {
            return (Places::unit(), None);
        };
        let units = self.facts().units();
        let all = self.facts().projects(manifest);
        let of = |path: &str| deepest(&all, path);
        let dir = units.get(unit).dir();
        let own = of(dir);
        let here = |p: &&String| units.of_path(p) == unit || Some(*p) == own;
        let dirs: BTreeSet<&String> = match touched {
            Some((files, _)) => files.iter().filter_map(|f| of(f)).filter(here).collect(),
            None => all.iter().filter(here).collect(),
        };
        let place = |p: &&String| {
            let holds = units.of_path(p);
            let mut data = UnitData::at(units.get(holds).dir());
            data.held.dependencies = crate::host::dependencies(self.plan, holds);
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
    fn files_job(&self, unit: &UnitJobs<'_, 'c>, f: &'c FilesCheck, at: &EnforcementAt<'_, '_, 'c>) -> KindJob<'c> {
        let mut files = unit.files.clone();
        files.extend(unit.deleted.iter().cloned());
        // one edit says nothing yet of what is judged across files
        let one_edit = at.policy.phase_mode == PhaseMode::AfterEdit && f.form.across_files();
        let done = due(at.coverage, !files.is_empty() && !one_edit);
        let mut on_branch = false;
        if let (Some(bc), BaseRef::Branch) = (at.branch, f.base) {
            files = self.files_in_scope(unit.ru, bc);
            files.extend(self.deleted_in_scope(unit.ru, bc));
            on_branch = true;
        }
        KindJob { on_branch, ..KindJob::of(Work::Files(f), files, done) }
    }

    /// Symbolic links are left out of what a program is given: it would read what they point to, judged at its own path
    /// (08.70).
    fn without_links(&self, files: &[String]) -> Vec<String> {
        files.iter().filter(|f| !self.facts().files().is_link(f)).cloned().collect()
    }

    /// Files of roles marked `prose` are left out unless the grep reads prose (04.32).
    fn without_prose(&self, files: &[String], prose: bool) -> Vec<String> {
        if prose {
            return files.to_vec();
        }
        files.iter().filter(|f| !self.facts().is_marked(RoleMarker::Prose, f)).cloned().collect()
    }

    /// Which action a due `run` enforcement runs, how its output is taken, its files, and what the change touches of what
    /// makes it due (08.22, 08.23, 08.24); `files` and `deleted`: the changed files in its scope, there and deleted.
    fn run_mode(
        &self,
        policy: &RunPolicy,
        coverage: &Coverage,
        r: &RunCheck,
        (unit_dir, files, deleted): (&str, &[String], &[String]),
    ) -> (ActionMode, Voice, Vec<String>, Vec<String>) {
        let facts = self.facts();
        let Some(change) = coverage.change() else {
            return (ActionMode::Whole, Voice::Reported, files.to_vec(), Vec::new());
        };
        let in_unit = |p: &&String| facts.units().of_path(p) == facts.units().of_path(unit_dir);
        let configs: Vec<String> = change
            .existing
            .iter()
            .filter(in_unit)
            .filter(|p| !r.config_files.is_empty() && matches_patterns(facts, &r.config_files, unit_dir, p))
            .cloned()
            .collect();
        let watched = |p: &&String| !r.when_changed.is_empty() && matches_patterns(facts, &r.when_changed, unit_dir, p);
        let triggers = change.changed.iter().filter(watched);
        let touched = files.iter().chain(deleted).chain(triggers).chain(&configs).cloned().collect();
        let in_edit = policy.phase_mode == PhaseMode::AfterEdit;
        let voice = if in_edit && traits(r.phase).alone { Voice::Silent } else { Voice::Reported };
        match &r.on_files {
            Some(_) if configs.is_empty() || in_edit => {
                let mut fs = files.to_vec();
                fs.extend(configs);
                fs.sort();
                fs.dedup();
                (ActionMode::Files, voice, fs, touched)
            }
            _ => (ActionMode::Whole, voice, files.to_vec(), touched),
        }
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

/// Whether `path` matches a `when_changed` or `config_files` list in the unit at `unit_dir`, or in a unit below it (a
/// workspace's manifests, for its lock).
fn matches_patterns(facts: &ProjectFacts<'_>, patterns: &FilePatterns, unit_dir: &str, path: &str) -> bool {
    patterns.is_match(|e| facts.takes(e, unit_dir, ScopePath::of(path)))
}

/// A rule in one unit, as its jobs are prepared.
pub(super) struct UnitJobs<'a, 'c> {
    pub(super) rule: &'c Rule,
    pub(super) ru: &'a RuleInUnit<'c>,
    /// The files of the coverage in its scope.
    pub(super) files: Vec<String>,
    /// The change's deleted files in its scope.
    pub(super) deleted: Vec<String>,
    pub(super) data: UnitData,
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
pub(super) struct EnforcementAt<'a, 'j, 'c> {
    pub(super) policy: &'a RunPolicy,
    pub(super) coverage: &'a Coverage,
    /// The branch's change, when `base: branch` enforcements judge it (08.15).
    pub(super) branch: Option<&'a Coverage>,
    pub(super) judge: &'a Judge<'j, 'c>,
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
