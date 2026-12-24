//! One enforcement's job in a unit: what its kind runs, on which files, and whether it is already decided.

use forge_model::{EnforcementHere, Judge, Places as _, ProjectFacts, RuleInUnit};
use forge_packs::model::files::FilesCheck;
use forge_packs::model::grep::Grep;
use forge_packs::model::items::{
    Action, AstGrep, BaseRef, Enforcement, FilesVia, PatternMode, Phase, Rule, RunCheck, ScopeFiles,
};
use forge_packs::model::keys::Keys;
use forge_packs::model::support::RoleMarker;
use forge_packs::model::values::{Anchor, FilePattern, FilePatterns};

use super::{Check, Planned};
use crate::change::Coverage;
use crate::exec::{self, ActionMode, Codes, Done, Job, Reads, UnitData, Voice, Work};
use crate::outcome::{Part, RuleRun, Skip};
use crate::policy::{Fixes, InEdit, PhaseMode, Relative, RunPolicy, Step, traits};

impl<'c> Check<'_, '_, 'c> {
    /// A `tool` enforcement runs nothing while a rule the run takes runs its tool in the unit: that rule reports the
    /// tool's diagnostics. Run without one (the rule alone, 04.84), the tool runs the `whole` action of the first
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
        // Its `whole` action: the tool's report, never a fixer's rewrite of what the rule does not judge.
        if let Work::Run { mode, .. } = &mut job.work {
            *mode = ActionMode::Whole;
        }
        Some(alone.planned(at.part, Step::Phase(r.phase), job))
    }

    /// The rule's fix in a unit (04.78, 08.39): run in its rule's earliest step, before what it fixes is judged;
    /// none where fixes are not applied or the rule runs lint-only.
    pub(super) fn fix_job(
        &self,
        policy: &RunPolicy,
        coverage: &Coverage,
        unit: &UnitJobs<'_, 'c>,
    ) -> Option<Planned<'c>> {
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
        let job = KindJob { work: Work::Fix(fix), done: due(coverage, !files.is_empty()), files, on_branch: false };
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
            let work = work_of(e, ActionMode::Whole, Voice::Reported);
            let job =
                KindJob { work, files: Vec::new(), done: Some(Done::of(RuleRun::NotApplicable)), on_branch: false };
            return Some(unit.planned(at.part, step, job));
        }
        let job = match e {
            Enforcement::Grep(g) => self.grep_job(unit, g, at.coverage),
            Enforcement::AstGrep(a) => self.ast_grep_job(unit, a, at.coverage),
            Enforcement::Run(r) => self.run_job(unit, r, at),
            Enforcement::Keys(k) => self.keys_job(unit, k, at.coverage),
            Enforcement::Files(f) => self.files_job(unit, f, at),
            Enforcement::Tool(_) => return None, // its own job, above
        };
        Some(unit.planned(at.part, step, job))
    }

    /// A `grep`: the files in scope (prose only when it reads prose), deleted ones too when it counts.
    fn grep_job(&self, unit: &UnitJobs<'_, 'c>, g: &'c Grep, coverage: &Coverage) -> KindJob<'c> {
        let mut files = self.without_prose(&unit.files, g.prose);
        if g.mode != PatternMode::Forbid {
            files.extend(unit.deleted.iter().cloned());
        }
        KindJob { work: Work::Grep(g), done: due(coverage, !files.is_empty()), files, on_branch: false }
    }

    /// An `ast-grep`: its type questions go to the language's service; it is not in effect where a package they need is
    /// not installed (04.86).
    fn ast_grep_job(&self, unit: &UnitJobs<'_, 'c>, a: &'c AstGrep, coverage: &Coverage) -> KindJob<'c> {
        let mut files = unit.files.clone();
        if a.mode != PatternMode::Forbid {
            files.extend(unit.deleted.iter().cloned());
        }
        let types = (unit.ru.scope.language())
            .and_then(|l| l.types.as_ref())
            .and_then(|tool| self.catalog().tool(tool))
            .and_then(|t| Some(t.serve.as_ref()?.types.as_ref()?.language.as_str()));
        let lacking = || {
            let packages: Vec<String> =
                self.tools.lacking(&unit.data.dir, &a.needs).iter().map(|n| n.name.clone()).collect();
            (!packages.is_empty()).then(|| Done::skipped(Skip::Lacks(packages)))
        };
        let done = due(coverage, !files.is_empty()).or_else(lacking);
        KindJob { work: Work::AstGrep(a, types), files, done, on_branch: false }
    }

    /// A `run`: skipped where its own `when` (04.76, 11.27) or its reader's (06.71) does not hold; its action, voice
    /// and files by the run policy (08.22–08.24) and its `files` mapping (04.129).
    fn run_job(&self, unit: &UnitJobs<'_, 'c>, r: &'c RunCheck, at: &EnforcementAt<'_, '_, 'c>) -> KindJob<'c> {
        if !at.judge.eval(&r.when, unit.ru.unit).holds() {
            return KindJob::skipped(Skip::Unmet(None));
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
        let mut done = due(at.coverage, touched);
        if mode == ActionMode::Files {
            if let FilesVia::Data(_, rules) = &r.files_via {
                files = exec::files::files_via(self.git.root(), rules, &unit.data, &files);
            }
            // a `files` action given no file that is there does not run
            if files.is_empty() {
                done = Some(Done::of(RuleRun::NotDue));
            }
            if matches!(r.files_via, FilesVia::Tool) {
                files.clear();
            }
        }
        if let Action::Tool { tool, op, .. } = mode.action(r)
            && let Some(reader) = self.catalog().tool(tool).and_then(|t| t.readers.get(op.as_str()))
            && !at.judge.eval(&reader.when, unit.ru.unit).holds()
        {
            return KindJob::skipped(Skip::Unmet(None));
        }
        KindJob { work: Work::Run { check: r, mode, voice }, files, done, on_branch: false }
    }

    /// A `keys` check: the files in scope; due too when the change touches the config the unit reads (04.50).
    fn keys_job(&self, unit: &UnitJobs<'_, 'c>, k: &'c Keys, coverage: &Coverage) -> KindJob<'c> {
        let config = || exec::keys::config_changed(k, self.tools, self.git.root(), coverage, &unit.data.dir);
        let touched = !unit.files.is_empty() || config();
        KindJob { work: Work::Keys(k), files: unit.files.clone(), done: due(coverage, touched), on_branch: false }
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
        KindJob { work: Work::Files(f), files, done, on_branch }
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

    /// Which action a due `run` enforcement runs, how its output is taken, its files, and whether the change touches what
    /// makes it due (08.22, 08.23, 08.24); `files` and `deleted`: the changed files in its scope, there and deleted.
    fn run_mode(
        &self,
        policy: &RunPolicy,
        coverage: &Coverage,
        r: &RunCheck,
        (unit_dir, files, deleted): (&str, &[String], &[String]),
    ) -> (ActionMode, Voice, Vec<String>, bool) {
        let facts = self.facts();
        let Some(change) = coverage.change() else {
            return (ActionMode::Whole, Voice::Reported, files.to_vec(), true);
        };
        let in_unit = |p: &&String| facts.units().of_path(p) == facts.units().of_path(unit_dir);
        let configs: Vec<String> = change
            .existing
            .iter()
            .filter(in_unit)
            .filter(|p| !r.config_files.is_empty() && matches_patterns(facts, &r.config_files, unit_dir, p))
            .cloned()
            .collect();
        let triggered = !r.when_changed.is_empty()
            && change.changed.iter().any(|p| matches_patterns(facts, &r.when_changed, unit_dir, p));
        let touched = !files.is_empty() || !deleted.is_empty() || triggered || !configs.is_empty();
        let in_edit = policy.phase_mode == PhaseMode::AfterEdit;
        let voice =
            if in_edit && traits(r.phase).in_edit == InEdit::Silently { Voice::Silent } else { Voice::Reported };
        match &r.files {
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

/// Whether an enforcement or a fix is due (08.22), as the job it is decided to be when it is not: in the full report every
/// one is; in a change, one when the change touched what it judges or watches (`touched`).
fn due(coverage: &Coverage, touched: bool) -> Option<Done> {
    (coverage.change().is_some() && !touched).then(|| Done::of(RuleRun::NotDue))
}

/// Whether `path` matches a `when_changed` or `config_files` list in `unit` (the one match rule, 04.7): a unit glob
/// meets a repository path within the unit (never one of another unit's directory above it) and a path outside the
/// repository by its absolute path (04.8), a `/` glob the repository path, a role its files.
fn matches_patterns(facts: &ProjectFacts<'_>, patterns: &FilePatterns, unit_dir: &str, path: &str) -> bool {
    let rel = if path.starts_with('/') { Some(path) } else { forge_core::relpath::within(unit_dir, path) };
    patterns.is_match(|e| match e {
        FilePattern::Glob { anchor: Anchor::Repository, glob, .. } => glob.is_match(path),
        FilePattern::Glob { anchor: Anchor::Unit, glob, .. } => rel.is_some_and(|r| glob.is_match(r)),
        FilePattern::Role { role, .. } => facts.has_role(path, role),
    })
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
                reads: Reads::First,
                reported: None,
                shared: None,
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
}

impl<'c> KindJob<'c> {
    /// Skipped, for this reason.
    fn skipped(skip: Skip) -> KindJob<'c> {
        KindJob { work: Work::Decided, files: Vec::new(), done: Some(Done::skipped(skip)), on_branch: false }
    }
}

/// The work of an enforcement.
fn work_of(e: &Enforcement, mode: ActionMode, voice: Voice) -> Work<'_> {
    match e {
        Enforcement::Grep(g) => Work::Grep(g),
        Enforcement::AstGrep(_) | Enforcement::Tool(_) => Work::Decided,
        Enforcement::Run(r) => Work::Run { check: r, mode, voice },
        Enforcement::Keys(k) => Work::Keys(k),
        Enforcement::Files(f) => Work::Files(f),
    }
}
