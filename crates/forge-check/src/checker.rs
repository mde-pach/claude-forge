//! The checker: runs the active rules on a change (`.forge/check.sh`, `post-edit.sh`).
//!
//! At Stop and for `forge check`, in order, stopping after the first failing step:
//! 1. tests and counts: deleted test files; `no-increase` / `no-decrease` counts against the base;
//! 2. forbid rules (ast-grep, grep) on every line of the changed files (of every file with
//!    `--all`);
//! 3. the `check` stages: format, lint, codegen, typecheck, migration, test.
//!
//! With `--all` (the whole project's audit) every step runs and nothing is capped. Advice never
//! stops the steps after it. After an edit: the edited files are formatted
//! (silently), the lint checks' safe fixes applied, the files linted, and the forbid and advise
//! rules run on their added lines.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ast_grep_language::SupportLang;
use forge_core::builtin::{
    ENV_ACCEPTED, ENV_BASE, ENV_CHANGED, ENV_NOTES, ENV_ROOT, ENV_RULE, ENV_SCOPE, Scope,
};
use forge_core::{Finding, Note, NoteKind, Report, Severity};
use forge_packs::model::{Accept, CheckTarget, Mode as RuleMode, Rule, Stage, Target};

use crate::astgrep::{self, AstMatch, Compiled, TypeOracle};
use crate::builtins::{self, CheckRule};
use crate::change::{Added, ChangeSet, Mode, added_lines};
use crate::diagnostics::{self, Attribution, Target as DiagTarget};
use crate::grep::{self, GrepRule};
use crate::scope::{Excluded, GlobList, PROSE, Roles, RuleScope};
use crate::shell::{self, Exit, Spec};
use crate::tools::{self, ToolResolver};

/// A rule the project selected, and the workspace packages its pack was detected in.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ActiveRule {
    pub rule: Rule,
    /// Where it applies: workspace package directories, or `None` for the whole repository.
    pub dirs: Option<Vec<String>>,
    /// Where each check target runs, by its index in `rule.enforce`: in workspace packages, or
    /// at the root (`None`). A check missing here runs in `dirs`.
    pub check_dirs: BTreeMap<usize, Option<Vec<String>>>,
}

impl ActiveRule {
    pub fn new(rule: Rule) -> ActiveRule {
        ActiveRule {
            rule,
            dirs: None,
            check_dirs: BTreeMap::new(),
        }
    }
}

/// The active rules' tool targets.
pub fn tool_targets(rules: &[ActiveRule]) -> impl Iterator<Item = &forge_packs::model::ToolTarget> {
    rules
        .iter()
        .flat_map(|a| a.rule.enforce.iter())
        .filter_map(|t| match t {
            Target::Tool(t) => Some(t),
            _ => None,
        })
}

/// What Forge's own runs of the tools a check runs take where the project does not configure
/// them (§11.2: their adapters' `own_config`), as the variables `forge_do` reads: the active
/// rules' settings, for each tool that has some.
pub fn own_configs(
    root: &std::path::Path,
    tools: &[String],
    rules: &[ActiveRule],
) -> Vec<(String, String)> {
    let adapters = crate::adapters::Adapters::of(root);
    adapters
        .entries()
        .into_iter()
        .filter(|e| e.own_config && tools.contains(&e.tool))
        .filter_map(|e| adapters.get(&e.tool))
        .filter_map(|a| {
            let lines = crate::adapters::own_config_lines(&a, tool_targets(rules));
            (!lines.is_empty())
                .then(|| (crate::adapters::own_config_env(&a.tool), lines.join("\n")))
        })
        .collect()
}

/// When the checker runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// After an edit (PostToolUse): format, safe fixes, lint, forbid and advise on added lines.
    PostEdit,
    /// When the agent stops, and `forge check`: every step.
    Stop,
}

/// How a run went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    Pass,
    Fail,
    /// Advice was the only failure.
    AdviceOnly,
}

impl Status {
    /// `check.sh`'s exit status: 0, 1, 4.
    pub fn exit_code(self) -> i32 {
        match self {
            Status::Pass => 0,
            Status::Fail => 1,
            Status::AdviceOnly => 4,
        }
    }
}

/// Where the time went.
#[derive(Debug, Clone, Copy, Default, serde::Serialize)]
pub struct Timings {
    /// Forge's own work (git, ast-grep, grep, bookkeeping).
    pub forge: Duration,
    /// The project's checks and tools.
    pub tools: Duration,
}

#[derive(Debug, Clone)]
pub struct Outcome {
    pub report: Report,
    pub status: Status,
    /// The exit status: the status's (§10.1), except that advice alone passes a commit
    /// (`--changed`, the commit-time check): it is shown, and never refuses the commit.
    pub exit: i32,
    pub timings: Timings,
    /// The rules whose checks ran (a tool missing, a fact that does not hold: not run), for the
    /// whole project's audit to say what it covered.
    pub checked: Vec<String>,
}

/// What a run may spend and with which executable builtins run.
#[derive(Debug, Clone)]
pub struct Options {
    pub phase: Phase,
    /// The Forge executable the builtins' shell functions call.
    pub exe: PathBuf,
    /// The cap on the project's checks (their own time, not Forge's).
    pub budget: Duration,
    /// `Mode::Changed` is what the commit holds: the staged paths, not every uncommitted one
    /// (the commit check, whose caller has put the working tree as the index has it).
    pub staged: bool,
    /// The whole project's audit (`forge check --all`): every step runs whatever failed before
    /// it, no check's findings are capped, and advice is reported.
    pub audit: bool,
}

impl Options {
    /// Stop and `forge check`: project checks capped at 5 minutes.
    pub fn stop(exe: PathBuf) -> Options {
        Options {
            phase: Phase::Stop,
            exe,
            budget: Duration::from_secs(300),
            staged: false,
            audit: false,
        }
    }

    /// `forge check --all`, the whole project's audit: as [`Options::stop`], every step run,
    /// nothing capped, and 30 minutes for the project's checks (a full test suite, a whole
    /// type check).
    pub fn audit(exe: PathBuf) -> Options {
        Options {
            budget: Duration::from_secs(1800),
            audit: true,
            ..Options::stop(exe)
        }
    }

    /// How many of a check's findings are listed: `n`, or all of them in an audit.
    fn cap(&self, n: usize) -> usize {
        if self.audit { usize::MAX } else { n }
    }

    /// The commit check (`forge check --changed`): as [`Options::stop`], on the staged paths.
    pub fn commit(exe: PathBuf) -> Options {
        Options {
            staged: true,
            ..Options::stop(exe)
        }
    }

    /// After an edit: the tools get 45 seconds in all.
    pub fn post_edit(exe: PathBuf) -> Options {
        Options {
            phase: Phase::PostEdit,
            exe,
            budget: Duration::from_secs(45),
            staged: false,
            audit: false,
        }
    }
}

/// The checker for one repository's active rules.
pub struct Checker {
    pub root: PathBuf,
    pub rules: Vec<ActiveRule>,
    pub roles: Roles,
    /// forge.yaml `accept:` entries.
    pub accept: Vec<Accept>,
    pub tools: Arc<dyn ToolResolver>,
    pub types: Option<Arc<dyn TypeOracle>>,
    /// The facts the rules' `when.facts` name, computed as they run (§6.1).
    pub facts: Arc<crate::facts::Facts>,
}

/// A check target of an active rule.
struct Check<'a> {
    active: &'a ActiveRule,
    target: std::borrow::Cow<'a, CheckTarget>,
    scope: RuleScope,
    tools: Vec<String>,
    /// The workspace packages it runs in; `None`: the root.
    run_dirs: Option<Vec<String>>,
    /// The workspace packages its files are in; `None`: the whole repository.
    scope_dirs: Option<Vec<String>>,
}

impl Check<'_> {
    fn id(&self) -> &str {
        &self.active.rule.id
    }
}

/// One check's result.
enum CheckResult {
    Pass,
    Fail(Vec<Finding>),
    Advice(Vec<Finding>),
}

/// The per-run files builtins read.
struct RunFiles {
    dir: tempfile::TempDir,
}

impl RunFiles {
    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }
}

struct Run<'a> {
    change: &'a mut ChangeSet,
    opts: &'a Options,
    files: RunFiles,
    deadline: Instant,
    tool_time: Duration,
    report: Report,
    advice: Vec<Finding>,
    /// The branch's change, for `base: branch` checks: computed on first use; Err: why there is
    /// none (the run's own change is used).
    branch: Option<Result<ChangeSet, String>>,
    /// The rules whose checks ran.
    checked: BTreeSet<String>,
}

/// What a check reads of the run, and where it leaves its notes and its tools' time: shared by the
/// checks of a stage, which run at the same time ([`Checker::run_stage`]).
struct Ctx<'a> {
    change: &'a ChangeSet,
    opts: &'a Options,
    files: &'a RunFiles,
    deadline: Instant,
    branch: Option<&'a Result<ChangeSet, String>>,
    notes: std::sync::Mutex<Vec<Note>>,
    took: std::sync::Mutex<Duration>,
    /// The rules whose checks ran.
    ran: std::sync::Mutex<BTreeSet<String>>,
    /// In a commit and in CI: a check that may write its files runs alone, and puts them back
    /// before another check reads the tree.
    tree: std::sync::RwLock<()>,
}

impl<'a> Ctx<'a> {
    fn of(run: &'a Run<'_>) -> Ctx<'a> {
        Ctx {
            change: &*run.change,
            opts: run.opts,
            files: &run.files,
            deadline: run.deadline,
            branch: run.branch.as_ref(),
            notes: std::sync::Mutex::new(Vec::new()),
            took: std::sync::Mutex::new(Duration::ZERO),
            ran: std::sync::Mutex::new(BTreeSet::new()),
            tree: std::sync::RwLock::new(()),
        }
    }

    fn ran(&self, id: &str) {
        self.ran
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id.to_string());
    }

    fn note(&self, n: Note) {
        self.notes.lock().unwrap_or_else(|e| e.into_inner()).push(n);
    }

    fn notes(&self, ns: impl IntoIterator<Item = Note>) {
        self.notes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .extend(ns);
    }

    fn add_time(&self, d: Duration) {
        *self.took.lock().unwrap_or_else(|e| e.into_inner()) += d;
    }

    /// Its notes, time and the rules whose checks ran, for the run.
    fn finish(self) -> (Vec<Note>, Duration, BTreeSet<String>) {
        (
            self.notes.into_inner().unwrap_or_else(|e| e.into_inner()),
            self.took.into_inner().unwrap_or_else(|e| e.into_inner()),
            self.ran.into_inner().unwrap_or_else(|e| e.into_inner()),
        )
    }
}

/// The file role whose files' deletion fails the check (`forge/deleted-test`).
pub const TEST_FILES: &str = "test-files";

/// The finding of a file a check's command rewrote in a commit or in CI (§10.3).
fn rewritten_message(fix: Option<&str>) -> String {
    match fix {
        Some(cmd) => format!(
            "This file is not as its formatter or fixer writes it: run `{cmd}`, then add it and commit again."
        ),
        None => "This file is not as its formatter or fixer writes it: run them on it, then add it and commit again.".to_string(),
    }
}

fn stage_header(stage: Stage) -> &'static str {
    match stage {
        Stage::Format => "The formatting check failed:",
        Stage::Lint => "The lint check failed:",
        Stage::Codegen => "The generated code is not up to date:",
        Stage::Typecheck => "The type check failed:",
        Stage::Migration => "The migration check failed:",
        Stage::Test => "Tests failed:",
    }
}

fn note(kind: NoteKind, rule: &str, text: impl Into<String>) -> Note {
    Note::new(kind, text).for_rule(rule.to_string())
}

impl Checker {
    /// The forms of the lines the repository's adapters' tools print (§16.5 `diagnostics`).
    fn formats(&self) -> Arc<diagnostics::Formats> {
        diagnostics::Formats::of(&self.root)
    }

    pub fn new(root: PathBuf, rules: Vec<ActiveRule>) -> Checker {
        Checker {
            rules,
            roles: Roles::defaults(),
            accept: Vec::new(),
            tools: Arc::new(tools::LocalTools::default()),
            types: None,
            facts: Arc::new(crate::facts::Facts::new(&root)),
            root,
        }
    }

    /// Whether the rule's `when.facts` leave it out here (§6.1).
    fn gated(&self, a: &ActiveRule) -> Option<crate::facts::Unmet> {
        self.facts.unmet(&a.rule, a.dirs.as_deref())
    }

    fn checks(&self) -> Vec<Check<'_>> {
        self.checks_where(|_| true)
    }

    /// The check targets `keep` selects (building a check's scope costs: only those needed).
    fn checks_where(&self, keep: impl Fn(&CheckTarget) -> bool) -> Vec<Check<'_>> {
        let mut out = Vec::new();
        for a in &self.rules {
            // a rule's keys targets run as one check, and its file targets as another, each at
            // the first one's index (§10.5)
            let synth = forge_packs::model::synthesized_checks(&a.rule);
            for (i, t) in a.rule.enforce.iter().enumerate() {
                let c: std::borrow::Cow<'_, CheckTarget> = match t {
                    Target::Check(c) => std::borrow::Cow::Borrowed(c),
                    t if t.synthesized() => match forge_packs::model::synthesized_at(&synth, i) {
                        Some(c) => std::borrow::Cow::Owned(c.clone()),
                        None => continue,
                    },
                    _ => continue,
                };
                if keep(&c) {
                    let run_dirs = a.check_dirs.get(&i).cloned().unwrap_or(a.dirs.clone());
                    let scope_dirs = run_dirs.clone().or(a.dirs.clone());
                    let scope = RuleScope::new(
                        &a.rule,
                        &self.roles,
                        scope_dirs.as_deref(),
                        c.config_files.as_deref(),
                    );
                    let tools = tools::check_tools(&self.root, &c.commands().collect::<Vec<_>>());
                    out.push(Check {
                        active: a,
                        target: c,
                        scope,
                        tools,
                        run_dirs,
                        scope_dirs,
                    });
                }
            }
        }
        out
    }

    /// The ast-grep targets of the given languages, compiled; a rule that does not compile is a
    /// note.
    fn ast_rules(
        &self,
        langs: &BTreeSet<&'static str>,
        only: Option<&[String]>,
        notes: &mut Vec<Note>,
    ) -> Vec<Compiled> {
        let candidates: Vec<&ActiveRule> = self
            .rules
            .iter()
            .filter(|a| {
                astgrep::target_of(&a.rule).is_some()
                    && astgrep::language(&a.rule.scope.language)
                        .is_some_and(|l| langs.contains(lang_key(l)))
            })
            .collect();
        // compiling a rule parses its patterns: in parallel, a rule's scope first
        let workers = std::thread::available_parallelism()
            .map_or(4, |n| n.get())
            .min(8);
        let chunk = candidates.len().div_ceil(workers).max(1);
        let results: Vec<Option<Result<Compiled, (String, String)>>> = std::thread::scope(|s| {
            let handles: Vec<_> = candidates
                .chunks(chunk)
                .map(|part| {
                    s.spawn(move || {
                        part.iter()
                            .map(|a| {
                                let lang = astgrep::language(&a.rule.scope.language)?;
                                if let Some(files) = only {
                                    let scope = RuleScope::new(
                                        &a.rule,
                                        &self.roles,
                                        a.dirs.as_deref(),
                                        None,
                                    );
                                    if !files.iter().any(|f| {
                                        astgrep::file_language(f) == Some(lang)
                                            && scope.files_match(f)
                                    }) {
                                        return None;
                                    }
                                }
                                let t = astgrep::target_of(&a.rule)?;
                                if self.gated(a).is_some() {
                                    return None;
                                }
                                Some(
                                    astgrep::compile(&a.rule, t, &self.roles, a.dirs.as_deref())
                                        .map_err(|e| (a.rule.id.clone(), e)),
                                )
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            handles
                .into_iter()
                .flat_map(|h| h.join().unwrap_or_default())
                .collect()
        });
        let mut out = Vec::new();
        for r in results.into_iter().flatten() {
            match r {
                Ok(c) => out.push(c),
                Err((id, e)) => notes.push(note(
                    NoteKind::ForgeFailure,
                    &id,
                    format!("not enforced: the rule does not compile ({e})"),
                )),
            }
        }
        out
    }

    fn grep_rules(&self, notes: &mut Vec<Note>) -> Vec<GrepRule> {
        let mut out = Vec::new();
        for a in &self.rules {
            let Some(t) = grep::target_of(&a.rule) else {
                continue;
            };
            if self.gated(a).is_some() {
                continue;
            }
            match grep::compile(&a.rule, t, &self.roles, a.dirs.as_deref(), Some(&self.root)) {
                Ok(g) => out.push(g),
                Err(e) => notes.push(note(
                    NoteKind::ForgeFailure,
                    &a.rule.id,
                    format!("not enforced: {e}"),
                )),
            }
        }
        out
    }

    /// Computes the change for `mode` and checks it.
    pub fn check(&self, mode: Mode, opts: &Options) -> Result<Outcome, crate::change::ChangeError> {
        let started = Instant::now();
        let excluded = Excluded::of(&self.roles);
        let mut change = if opts.staged {
            ChangeSet::compute_staged(&self.root, mode, &excluded)?
        } else {
            ChangeSet::compute_excluding(&self.root, mode, &excluded)?
        };
        let mut o = self.check_change(&mut change, opts);
        o.timings.forge = started.elapsed().saturating_sub(o.timings.tools);
        Ok(o)
    }

    /// Checks the change made to `files` after an edit (against the turn snapshot when there
    /// is one, else HEAD).
    pub fn check_files(
        &self,
        files: &[String],
        snapshot: Option<&Path>,
        opts: &Options,
    ) -> Result<Outcome, crate::change::ChangeError> {
        let started = Instant::now();
        let mut change = ChangeSet::for_files_excluding(
            &self.root,
            files,
            snapshot,
            &Excluded::of(&self.roles),
        )?;
        let mut o = self.check_change(&mut change, opts);
        o.timings.forge = started.elapsed().saturating_sub(o.timings.tools);
        Ok(o)
    }

    /// Checks a computed change.
    pub fn check_change(&self, change: &mut ChangeSet, opts: &Options) -> Outcome {
        let files = RunFiles {
            dir: tempfile::Builder::new()
                .prefix("forge-check.")
                .tempdir()
                .expect("temporary directory"),
        };
        let mut run = Run {
            change,
            opts,
            files,
            deadline: Instant::now() + opts.budget,
            tool_time: Duration::ZERO,
            report: Report::default(),
            advice: Vec::new(),
            branch: None,
            checked: BTreeSet::new(),
        };
        // shared files the builtins read
        let roles: BTreeMap<String, Vec<String>> = self.roles.map().clone();
        let _ = std::fs::write(
            run.files.path("roles.json"),
            serde_json::to_string(&roles).unwrap_or_default(),
        );
        let ids: Vec<&str> = self
            .rules
            .iter()
            .flat_map(|a| {
                a.rule
                    .enforce
                    .iter()
                    .enumerate()
                    .filter(|(i, t)| {
                        matches!(t, Target::Check(_))
                            || forge_packs::model::synthesized_at(
                                &forge_packs::model::synthesized_checks(&a.rule),
                                *i,
                            )
                            .is_some()
                    })
                    .map(|_| a.rule.id.as_str())
            })
            .collect();
        let _ = std::fs::write(run.files.path("checks"), ids.join("\n"));
        let status = match opts.phase {
            Phase::Stop => self.stop_steps(&mut run),
            Phase::PostEdit => self.edit_steps(&mut run),
        };
        let mut report = std::mem::take(&mut run.report);
        report.findings.append(&mut run.advice);
        // what each step reported is already less the accepted findings; this covers the rest
        // (after an edit)
        let before = report.findings.len();
        report
            .findings
            .retain(|f| !self.accepted(f) && self.within_paths(f));
        let status = if status == Status::Fail
            && report.findings.len() < before
            && !report
                .findings
                .iter()
                .any(|f| f.severity == Severity::Error)
        {
            if report.findings.is_empty() {
                Status::Pass
            } else {
                Status::AdviceOnly
            }
        } else {
            status
        };
        dedupe_notes(&mut report.notes);
        let exit =
            if status == Status::AdviceOnly && (run.change.mode == Mode::Changed || opts.audit) {
                0
            } else {
                status.exit_code()
            };
        Outcome {
            report,
            status,
            exit,
            timings: Timings {
                forge: Duration::ZERO,
                tools: run.tool_time,
            },
            checked: std::mem::take(&mut run.checked).into_iter().collect(),
        }
    }

    fn stop_steps(&self, run: &mut Run<'_>) -> Status {
        self.format_added_lines(run);
        self.write_change_files(run);
        // an audit runs every step: it reports all there is, not the first failure
        let every = run.opts.audit;
        let mut failed = false;
        failed |= self.step_counts(run);
        if !failed || every {
            failed |= self.step_forbid(run, false);
        }
        if !failed || every {
            for stage in Stage::ALL {
                if self.run_stage(run, *stage) {
                    failed = true;
                    if !every {
                        break;
                    }
                }
            }
        }
        if every {
            self.not_applicable(run);
            // a rule that only judges a change did not check the project: not counted as run
            let inapplicable: Vec<String> = run
                .report
                .notes
                .iter()
                .filter(|n| n.kind == NoteKind::NotApplicable)
                .filter_map(|n| n.rule.clone())
                .collect();
            run.checked.retain(|r| !inapplicable.contains(r));
        }
        if failed {
            Status::Fail
        } else if !run.advice.is_empty() {
            Status::AdviceOnly
        } else {
            Status::Pass
        }
    }

    /// An audit's note for each rule that only holds what a change does: every check it has
    /// compares with a base (a ratchet, a `no-decrease` count, a pair or an immutable file) or
    /// gives advice in the agent's turn only, so the whole project tells it nothing.
    fn not_applicable(&self, run: &mut Run<'_>) {
        for a in &self.rules {
            let mut checks = 0;
            let mut relative = 0;
            for t in &a.rule.enforce {
                let r = match t {
                    Target::AstGrep(x) => Some(x.mode == RuleMode::NoDecrease),
                    Target::Grep(x) => Some(x.mode == RuleMode::NoDecrease),
                    Target::Keys(k) => Some(k.advise || k.assert.iter().all(|x| x.op.compares())),
                    Target::Check(c) => Some(c.commands().all(|cmd| cmd.contains("forge_advise"))),
                    Target::Pair(_) | Target::Immutable(_) => Some(true),
                    Target::Forbidden(_) | Target::Related(_) => Some(false),
                    _ => None,
                };
                if let Some(r) = r {
                    checks += 1;
                    relative += usize::from(r);
                }
            }
            if checks > 0 && relative == checks {
                run.report.notes.push(note(
                    NoteKind::NotApplicable,
                    &a.rule.id,
                    "not applicable to the whole project: it holds what a change does, against what was there before",
                ));
            }
        }
    }

    fn edit_steps(&self, run: &mut Run<'_>) -> Status {
        self.write_change_files(run);
        // after an edit: formatters and linters only
        let checks = self.checks_where(|t| matches!(t.stage, Stage::Format | Stage::Lint));
        let existing: Vec<String> = run.change.existing.clone();
        // format (silently): the {files} form of each format check
        for c in checks.iter().filter(|c| c.target.stage == Stage::Format) {
            let files: Vec<String> = existing
                .iter()
                .filter(|f| c.scope.matches(f))
                .cloned()
                .collect();
            if files.is_empty()
                || c.target
                    .changed_run
                    .as_deref()
                    .is_none_or(|r| !r.contains("{files}"))
            {
                continue;
            }
            if self.missing_tool(c).is_some() {
                continue;
            }
            let cmd = c.target.changed_run.clone().unwrap_or_default();
            let _ = self.exec_run(run, c, &cmd, &files);
        }
        // safe fixes, then lint; copies first, to tell what the fixes changed
        let pre = tempfile::tempdir().ok();
        if let Some(pre) = &pre {
            for f in &existing {
                let to = pre.path().join(f);
                if let Some(d) = to.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                let _ = std::fs::copy(self.root.join(f), to);
            }
        }
        let mut fix_linted: BTreeMap<String, (Exit, String, Vec<String>)> = BTreeMap::new();
        let mut fixed_codes: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for c in checks
            .iter()
            .filter(|c| c.target.stage == Stage::Lint && c.target.fix_run.is_some())
        {
            let files: Vec<String> = existing
                .iter()
                .filter(|f| c.scope.matches(f))
                .cloned()
                .collect();
            if files.is_empty() || self.missing_tool(c).is_some() {
                continue;
            }
            let cmd = c.target.fix_run.clone().unwrap_or_default();
            let (exit, out) = self.exec_run(run, c, &cmd, &files);
            for (f, code) in self.formats().fixed(&out) {
                fixed_codes.entry(f).or_default().insert(code);
            }
            if c.target.fix_lints == Some(true) {
                fix_linted.insert(c.id().to_string(), (exit, out, files));
            }
        }
        let mut noted = BTreeSet::new();
        if let Some(pre) = &pre {
            for f in &existing {
                let before = std::fs::read(pre.path().join(f)).unwrap_or_default();
                let now = std::fs::read(self.root.join(f)).unwrap_or_default();
                if before != now && fix_linted_or_fixed(&checks, f) {
                    let codes = fixed_codes
                        .get(f)
                        .map(|c| c.iter().cloned().collect::<Vec<_>>().join(", "));
                    run.advice.push(auto_fixed(f, codes.as_deref()));
                    noted.insert(f.clone());
                }
            }
        }
        // lint: the {files} form on the edited files
        let mut lint_runs: Vec<(String, Stage, bool, Exit, String)> = Vec::new();
        let mut lint_ran = false;
        for c in checks.iter().filter(|c| c.target.stage == Stage::Lint) {
            if let Some((exit, out, _)) = fix_linted.remove(c.id()) {
                lint_runs.push((
                    c.id().to_string(),
                    c.target.stage,
                    c.target.fail_on_warnings == Some(true),
                    exit,
                    out,
                ));
                continue;
            }
            let Some(cmd) = c
                .target
                .changed_run
                .clone()
                .filter(|r| r.contains("{files}"))
            else {
                continue;
            };
            let files: Vec<String> = existing
                .iter()
                .filter(|f| c.scope.matches(f))
                .cloned()
                .collect();
            if files.is_empty() || self.missing_tool(c).is_some() {
                continue;
            }
            lint_ran = true;
            let (exit, out) = self.exec_run(run, c, &cmd, &files);
            lint_runs.push((
                c.id().to_string(),
                c.target.stage,
                c.target.fail_on_warnings == Some(true),
                exit,
                out,
            ));
        }
        // a lint run that writes (Biome's check --write) applies fixes too
        if lint_ran && let Some(pre) = &pre {
            for f in &existing {
                if noted.contains(f) {
                    continue;
                }
                let before = std::fs::read(pre.path().join(f)).unwrap_or_default();
                let now = std::fs::read(self.root.join(f)).unwrap_or_default();
                if before == now {
                    continue;
                }
                if let Some(formatted) = self.format_copy(run, f, &before)
                    && formatted == now
                {
                    continue;
                }
                run.advice.push(auto_fixed(f, None));
            }
        }
        // the added lines, on the files as the checks left them
        run.change.refresh_added();
        self.format_added_lines(run);
        self.write_change_files(run);
        for (id, stage, warn, exit, out) in lint_runs {
            if exit.ok() {
                continue;
            }
            let target = DiagTarget::of(run.change);
            let (what, lines) = if diagnostics::attributed(stage, false) {
                diagnostics::attribute(&out, &self.root, &target, warn, &self.formats())
            } else {
                (Attribution::None, Vec::new())
            };
            match what {
                Attribution::Other | Attribution::Warnings | Attribution::Forge => {}
                Attribution::Changed => run.report.findings.extend(cap(
                    diagnostics::findings_of(&lines.join("\n"), &id, &self.root, &self.formats()),
                    15,
                    |x| self.accepted(x),
                )),
                Attribution::None => run
                    .report
                    .findings
                    .extend(self.failure_findings(&id, stage, &out, 15, 15)),
            }
        }
        // forbid and advise rules on the edited files
        self.step_forbid(run, true);
        if run.report.fails() {
            Status::Fail
        } else if !run.advice.is_empty() {
            Status::AdviceOnly
        } else {
            Status::Pass
        }
    }

    /// The change's files for builtins: changed paths and added lines.
    /// The change's files, as the engine laid them out in `$FORGE_TMP` (which multi-line check
    /// commands still read): `changed`, `existing`, `deleted`, `inbase`, `added`, `base/`.
    fn write_change_files(&self, run: &mut Run<'_>) {
        let lines = |v: &[String]| {
            let mut s = v.join("\n");
            if !s.is_empty() {
                s.push('\n');
            }
            s
        };
        let _ = std::fs::write(run.files.path("changed"), lines(&run.change.changed));
        let _ = std::fs::write(run.files.path("existing"), lines(&run.change.existing));
        let _ = std::fs::write(run.files.path("deleted"), lines(&run.change.deleted));
        let _ = std::fs::write(run.files.path("inbase"), lines(&run.change.inbase));
        let _ = std::fs::write(
            run.files.path("added"),
            builtins::render_added(&run.change.added),
        );
        let base = run.files.path("base");
        let _ = std::fs::remove_file(&base);
        let _ = std::os::unix::fs::symlink(run.change.base_dir(), &base);
    }

    // ---------------------------------------------------------------- step 1: tests and counts

    fn step_counts(&self, run: &mut Run<'_>) -> bool {
        let change = &*run.change;
        let mut failed = false;
        for f in &change.deleted {
            if self.roles.matches(TEST_FILES, f) {
                run.report.findings.push(
                    Finding::error("forge/deleted-test", "This test file was deleted: restore it (removing tests is the user's decision: ask them).").at(f.clone(), None),
                );
                failed = true;
            }
        }
        if change.existing.is_empty() && change.inbase.is_empty() {
            return failed;
        }
        let counted = |m: RuleMode| m == RuleMode::NoIncrease || m == RuleMode::NoDecrease;
        let mut notes = Vec::new();
        let touched: Vec<String> = change
            .existing
            .iter()
            .chain(change.inbase.iter())
            .cloned()
            .collect();
        let langs: BTreeSet<&'static str> = touched
            .iter()
            .filter_map(|f| astgrep::file_language(f))
            .map(lang_key)
            .collect();
        let ast: Vec<Compiled> = self
            .ast_rules(&langs, Some(&touched), &mut notes)
            .into_iter()
            .filter(|c| counted(c.mode()))
            .collect();
        let prose = self.prose();
        let is_prose = |f: &str| prose.any(f);
        let greps: Vec<GrepRule> = self
            .grep_rules(&mut notes)
            .into_iter()
            .filter(|g| counted(g.target.mode))
            .collect();
        run.report.notes.extend(notes);
        // deleted files count at the base: moving a match to another file, or deleting the file
        // that held it, is judged on the totals
        let athead: Vec<String> = change.inbase.clone();
        let count = |dir: &Path, files: &[String]| -> BTreeMap<(String, String), usize> {
            let mut out = BTreeMap::new();
            let refs: Vec<&Compiled> = ast.iter().collect();
            for m in astgrep::scan_files(&refs, dir, files) {
                *out.entry((m.rule, m.path)).or_insert(0) += 1;
            }
            for g in &greps {
                for f in files {
                    if !g.scope.matches(f) || is_prose(f) && !g.target.prose {
                        continue;
                    }
                    let Ok(text) = std::fs::read(dir.join(f)) else {
                        continue;
                    };
                    // a binary file (an image, an executable) holds no line a rule reads
                    if text.contains(&0) {
                        continue;
                    }
                    let n = g.count(&String::from_utf8_lossy(&text));
                    out.insert((g.rule.id.clone(), f.clone()), n);
                }
            }
            out
        };
        let now = count(&self.root, &change.existing);
        let then = count(change.base_dir(), &athead);
        // per rule: the totals over the changed files, and the files whose count moved
        let mut totals: BTreeMap<&str, (usize, usize, Vec<String>)> = BTreeMap::new();
        let keys: BTreeSet<&(String, String)> = now.keys().chain(then.keys()).collect();
        for k in keys {
            let (t, w) = (
                then.get(k).copied().unwrap_or(0),
                now.get(k).copied().unwrap_or(0),
            );
            let e = totals.entry(k.0.as_str()).or_default();
            e.0 += t;
            e.1 += w;
            if t != w {
                e.2.push(k.1.clone());
            }
        }
        for (id, (t, w, moved)) in totals {
            let Some(a) = self.rules.iter().find(|a| a.rule.id == id) else {
                continue;
            };
            let mode = a.rule.enforce.iter().find_map(|t| match t {
                Target::AstGrep(x) => Some(x.mode),
                Target::Grep(x) => Some(x.mode),
                _ => None,
            });
            let bad = match mode {
                Some(RuleMode::NoIncrease) => w > t,
                Some(RuleMode::NoDecrease) => w < t,
                _ => false,
            };
            if bad {
                let mut f = Finding::error(id, format!("{} ({t} -> {w})", a.rule.description));
                if let [one] = moved.as_slice() {
                    f = f.at(one.clone(), None);
                } else {
                    f.message.push_str(&format!(" in {}", moved.join(", ")));
                }
                let paths: Vec<&str> = moved.iter().map(String::as_str).collect();
                if self.accepts(id, &paths, &f) {
                    continue;
                }
                run.report.findings.push(f);
                failed = true;
            }
        }
        failed
    }

    // ---------------------------------------------------------------- step 2: forbid

    /// Forbid rules (and, after an edit, advise rules) on the changed files. An audit also lists
    /// the advise rules' matches and each match of a `no-increase` rule, as advice: what there
    /// is to improve.
    fn step_forbid(&self, run: &mut Run<'_>, edit: bool) -> bool {
        let audit = run.opts.audit;
        let change = &*run.change;
        let scope: Vec<String> = change.scope_files().to_vec();
        if scope.is_empty() {
            return false;
        }
        let mut notes = Vec::new();
        let mut ran: BTreeSet<String> = BTreeSet::new();
        let wanted = |m: RuleMode| {
            m == RuleMode::Forbid
                || ((edit || audit) && m == RuleMode::Advise)
                || (audit && m == RuleMode::NoIncrease)
        };
        let mut findings = Vec::new();
        let prose = self.prose();
        let is_prose = |f: &str| prose.any(f);
        for g in self
            .grep_rules(&mut notes)
            .into_iter()
            .filter(|g| wanted(g.target.mode))
        {
            ran.insert(g.rule.id.clone());
            for f in scope
                .iter()
                .filter(|f| g.scope.matches(f) && (g.target.prose || !is_prose(f)))
            {
                let Ok(text) = std::fs::read(self.root.join(f)) else {
                    continue;
                };
                // a binary file (an image, an executable) holds no line a rule reads
                if text.contains(&0) {
                    continue;
                }
                for (n, says) in g.findings(&String::from_utf8_lossy(&text)) {
                    let mut finding = rule_finding(&g.rule, g.target.mode, f, n);
                    if let Some(says) = says {
                        finding.message = says;
                    }
                    findings.push(finding);
                }
            }
        }
        let langs: BTreeSet<&'static str> = scope
            .iter()
            .filter_map(|f| astgrep::file_language(f))
            .map(lang_key)
            .collect();
        let ast: Vec<Compiled> = self
            .ast_rules(&langs, Some(&scope), &mut notes)
            .into_iter()
            .filter(|c| wanted(c.mode()))
            .collect();
        ran.extend(
            ast.iter()
                .filter(|c| !c.typed() || self.types.is_some())
                .map(|c| c.id().to_string()),
        );
        let refs: Vec<&Compiled> = ast.iter().collect();
        let matches: Vec<AstMatch> = astgrep::scan_files(&refs, &self.root, &scope)
            .into_iter()
            .filter(|m| change.is_changed(&m.path))
            .collect();
        let mut by_rule: BTreeMap<String, Vec<AstMatch>> = BTreeMap::new();
        for m in matches {
            by_rule.entry(m.rule.clone()).or_default().push(m);
        }
        for (id, ms) in by_rule {
            let Some(c) = ast.iter().find(|c| c.id() == id) else {
                continue;
            };
            let keep: Vec<AstMatch> = if c.typed() {
                match &self.types {
                    Some(t) => {
                        let (k, n) = t.confirm(&self.root, c, &ms);
                        notes.extend(n);
                        ms.into_iter()
                            .zip(k)
                            .filter(|(_, k)| *k)
                            .map(|(m, _)| m)
                            .collect()
                    }
                    None => {
                        notes.push(note(NoteKind::NotEnforced, &id, "not enforced: its matches need the types engine, which is not available"));
                        Vec::new()
                    }
                }
            } else {
                ms
            };
            for m in keep {
                findings.push(rule_finding(&c.rule, c.mode(), &m.path, m.line));
            }
        }
        run.report.notes.extend(notes);
        run.checked.extend(ran);
        findings.retain(|f| !self.accepted(f));
        let failed = findings.iter().any(|f| f.severity == Severity::Error);
        for f in findings {
            if f.severity == Severity::Advice {
                run.advice.push(f);
            } else {
                run.report.findings.push(f);
            }
        }
        failed
    }

    // ---------------------------------------------------------------- step 3: check stages

    /// Runs the checks of a stage; whether one failed. The checks run at the same time (they read
    /// the repository and write only their own files), at most one per core; their results are
    /// taken in the rules' order, so the report is the same as one after the other.
    fn run_stage(&self, run: &mut Run<'_>, stage: Stage) -> bool {
        let all = self.checks();
        let checks: Vec<&Check<'_>> = all.iter().filter(|c| c.target.stage == stage).collect();
        if checks.is_empty() {
            return false;
        }
        // a branch check's change is computed once, before they start
        let branch: Vec<bool> = checks.iter().map(|c| self.branch_change(run, c)).collect();
        let timings = std::env::var_os("FORGE_TIMINGS").is_some_and(|v| !v.is_empty());
        let cx = Ctx::of(run);
        let workers = std::thread::available_parallelism()
            .map_or(1, std::num::NonZeroUsize::get)
            .min(checks.len());
        let next = std::sync::atomic::AtomicUsize::new(0);
        let slots: Vec<std::sync::Mutex<Option<(CheckResult, Duration)>>> =
            checks.iter().map(|_| std::sync::Mutex::new(None)).collect();
        std::thread::scope(|s| {
            for _ in 0..workers {
                s.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(c) = checks.get(i) else { break };
                        let started = Instant::now();
                        let r = self.run_check(&cx, c, branch[i]);
                        *slots[i].lock().unwrap_or_else(|e| e.into_inner()) =
                            Some((r, started.elapsed()));
                    }
                });
            }
        });
        let (notes, took, ran) = cx.finish();
        run.report.notes.extend(notes);
        run.tool_time += took;
        run.checked.extend(ran);
        let mut failed = false;
        for (c, slot) in checks.iter().zip(slots) {
            let Some((result, elapsed)) = slot.into_inner().unwrap_or_else(|e| e.into_inner())
            else {
                continue;
            };
            if timings {
                eprintln!("{:>6} ms  {}", elapsed.as_millis(), c.id());
            }
            match self.drop_accepted(result) {
                CheckResult::Pass => {}
                CheckResult::Fail(f) => {
                    run.report.findings.extend(f);
                    failed = true;
                }
                CheckResult::Advice(f) => run.advice.extend(f),
            }
        }
        failed
    }

    /// Whether a forge.yaml `accept:` entry holds for the finding (§10.5).
    /// Whether the finding is where its rule applies (`scope.paths`, §6.1): one about a file the
    /// rule's paths do not admit is not the rule's.
    fn within_paths(&self, f: &Finding) -> bool {
        let Some(path) = f.path.as_deref() else {
            return true;
        };
        self.rules
            .iter()
            .find(|a| a.rule.id == f.rule)
            .is_none_or(|a| crate::scope::Paths::new(a.rule.scope.paths.as_deref()).admits(path))
    }

    fn accepted(&self, f: &Finding) -> bool {
        let paths: Vec<&str> = f.path.as_deref().into_iter().collect();
        self.accepts(&f.rule, &paths, f)
    }

    /// [`Self::accepted`], for a finding about `paths` (a count over several files).
    fn accepts(&self, rule: &str, paths: &[&str], f: &Finding) -> bool {
        let text = f.agent_text();
        self.accept
            .iter()
            .any(|a| a.holds(rule, paths, &text, &f.message))
    }

    /// A check's result less its accepted findings: a failure left with none passes.
    fn drop_accepted(&self, r: CheckResult) -> CheckResult {
        match r {
            CheckResult::Fail(mut f) => {
                f.retain(|x| !self.accepted(x));
                if f.is_empty() {
                    CheckResult::Pass
                } else {
                    CheckResult::Fail(f)
                }
            }
            CheckResult::Advice(mut f) => {
                f.retain(|x| !self.accepted(x));
                CheckResult::Advice(f)
            }
            other => other,
        }
    }

    fn missing_tool(&self, c: &Check<'_>) -> Option<String> {
        for t in &c.tools {
            match c.run_dirs.as_deref() {
                Some(dirs) => {
                    for d in dirs {
                        if !tools::has_tool(self.tools.as_ref(), &self.root, &self.root.join(d), t)
                        {
                            return Some(format!("{} ({d})", tools::tool_label(&self.root, t)));
                        }
                    }
                }
                None => {
                    if !tools::has_tool(self.tools.as_ref(), &self.root, &self.root, t) {
                        return Some(tools::tool_label(&self.root, t));
                    }
                }
            }
        }
        None
    }

    /// For a `base: branch` check at Stop or with `forge check --changed`: the branch's change,
    /// computed once per run, its files listed for the builtins (the run's own changed files
    /// included). Whether the check runs against it; when there is none, a note says why and
    /// the check runs against the run's own base.
    fn branch_change(&self, run: &mut Run<'_>, c: &Check<'_>) -> bool {
        if !c.target.branch_base()
            || run.opts.phase != Phase::Stop
            || !matches!(run.change.mode, Mode::Changed | Mode::Turn(_))
        {
            return false;
        }
        if run.branch.is_none() {
            let b = ChangeSet::branch_excluding(&self.root, &Excluded::of(&self.roles));
            if let Ok(b) = &b {
                let mut files: BTreeSet<&str> = b.changed.iter().map(String::as_str).collect();
                files.extend(run.change.changed.iter().map(String::as_str));
                let text: String = files.iter().map(|f| format!("{f}\n")).collect();
                let _ = std::fs::write(run.files.path("changed.branch"), text);
            }
            run.branch = Some(b);
        }
        match &run.branch {
            Some(Ok(_)) => true,
            Some(Err(why)) => {
                let text = format!(
                    "compared with {} instead of the branch's start: {why}",
                    run.change.base_name()
                );
                run.report
                    .notes
                    .push(note(NoteKind::Environment, c.id(), text));
                false
            }
            None => false,
        }
    }

    /// One check under Stop or `forge check` (`forge_run_check_one`).
    /// One check: its result, attributed to the change. An advised check's findings go through
    /// the same attribution, then are advice (§10.7).
    fn run_check(&self, run: &Ctx<'_>, c: &Check<'_>, branch: bool) -> CheckResult {
        let mut result = self.check_attributed(run, c);
        // a branch check judges the branch, but blames the run only for the files it changed:
        // a finding about a file only earlier commits of the branch changed is not this change's
        if branch {
            let own = |f: &Finding| f.path.as_deref().is_none_or(|p| run.change.is_changed(p));
            result = match result {
                CheckResult::Fail(f) => {
                    let f: Vec<Finding> = f.into_iter().filter(own).collect();
                    if f.is_empty() {
                        CheckResult::Pass
                    } else {
                        CheckResult::Fail(f)
                    }
                }
                CheckResult::Advice(f) => CheckResult::Advice(f.into_iter().filter(own).collect()),
                other => other,
            };
        }
        if !run.files.path(&advised_name(c.id())).exists() {
            return result;
        }
        match result {
            CheckResult::Fail(mut f) => {
                for x in &mut f {
                    x.severity = Severity::Advice;
                }
                CheckResult::Advice(f)
            }
            other => other,
        }
    }

    /// One check's result; in a commit and in CI (`--changed`, `--since`), each file its
    /// command rewrote (a formatter, a fixer) is put back as it was and is a finding of its
    /// own: there Forge writes nothing to the tree (§10.3).
    fn check_attributed(&self, run: &Ctx<'_>, c: &Check<'_>) -> CheckResult {
        let mut rewritten = Vec::new();
        let result = self.check_ran(run, c, &mut rewritten);
        if rewritten.is_empty() {
            return result;
        }
        let fix = self.fix_command(c, &rewritten);
        let mut found: Vec<Finding> = rewritten
            .iter()
            .map(|f| Finding::error(c.id(), rewritten_message(fix.as_deref())).at(f.clone(), None))
            .collect();
        match result {
            CheckResult::Pass => {}
            CheckResult::Fail(f) | CheckResult::Advice(f) => {
                found.extend(f.into_iter().filter(|x| {
                    x.path.as_ref().is_none_or(|p| !rewritten.contains(p)) || x.line.is_some()
                }));
            }
        }
        CheckResult::Fail(cap(found, run.opts.cap(15), |x| self.accepted(x)))
    }

    /// The command a person runs to write what a check's `changed_run` would have written to
    /// `files`: its tool's operation as its adapter resolves it here (`forge_do <tool> <op>
    /// {files}`), the tool's path shortened; in a check run per directory (a workspace's
    /// packages), `(cd <dir> && …)` for each directory the files are in. None for another form
    /// of command.
    fn fix_command(&self, c: &Check<'_>, files: &[String]) -> Option<String> {
        let cmd = c.target.changed_run.as_deref()?;
        let words: Vec<&str> = cmd.split_whitespace().collect();
        let [do_, tool, op, placeholder] = words.as_slice() else {
            return None;
        };
        if *do_ != "forge_do" || *placeholder != "{files}" {
            return None;
        }
        let Some(dirs) = c.run_dirs.as_deref() else {
            return self.fix_in(c, tool, op, None, files);
        };
        // each file in the deepest of the directories that holds it
        let mut by_dir: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for f in files {
            let d = dirs
                .iter()
                .filter(|d| f.starts_with(&format!("{d}/")))
                .max_by_key(|d| d.len())?;
            by_dir
                .entry(d)
                .or_default()
                .push(f[d.len() + 1..].to_string());
        }
        let cmds: Option<Vec<String>> = by_dir
            .iter()
            .map(|(d, fs)| {
                self.fix_in(c, tool, op, Some(d), fs)
                    .map(|cmd| format!("(cd {d} && {cmd})"))
            })
            .collect();
        Some(cmds?.join(" && "))
    }

    /// [`Self::fix_command`] in one directory (None: the root), `files` relative to it.
    fn fix_in(
        &self,
        c: &Check<'_>,
        tool: &str,
        op: &str,
        dir: Option<&str>,
        files: &[String],
    ) -> Option<String> {
        let cwd = dir.map_or_else(|| self.root.clone(), |d| self.root.join(d));
        let ctx = crate::adapters::DoCtx {
            root: &self.root,
            cwd: &cwd,
            rule: c.id(),
            tools: self.tools.as_ref(),
            stdin: None,
        };
        let r = crate::adapters::resolve(tool, op, files, &ctx).ok()?;
        // from the directory, the root is this many levels up
        let up = dir.map_or(0, |d| d.split('/').count());
        let words: Vec<String> = r
            .argv()
            .iter()
            .map(|w| {
                let p = Path::new(w);
                if !p.is_absolute() {
                    return w.clone();
                }
                if let Ok(rel) = p.strip_prefix(&cwd) {
                    return rel.display().to_string();
                }
                match p.strip_prefix(&self.root) {
                    Ok(rel) => format!("{}{}", "../".repeat(up), rel.display()),
                    // a tool outside the project (PATH, Forge's own): its name
                    Err(_) => p
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| w.clone()),
                }
            })
            .map(|w| {
                if w.chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || "-_./=:@+,".contains(ch))
                {
                    w
                } else {
                    format!("'{}'", w.replace('\'', "'\\''"))
                }
            })
            .collect();
        Some(words.join(" "))
    }

    fn check_ran(&self, run: &Ctx<'_>, c: &Check<'_>, rewritten: &mut Vec<String>) -> CheckResult {
        let change = run.change;
        let all = change.mode == Mode::All;
        let mode = change.mode.clone();
        let mut files = Vec::new();
        if !all {
            let when = c.target.when_changed.as_ref().map(|w| {
                GlobList::new(
                    &self
                        .roles
                        .expand(&crate::scope::in_dirs(w, c.scope_dirs.as_deref())),
                )
            });
            if let Some(w) = &when
                && !change.changed.iter().any(|f| w.any(f))
            {
                return CheckResult::Pass;
            }
            files = change
                .existing
                .iter()
                .filter(|f| c.scope.matches(f))
                .cloned()
                .collect();
            if when.is_none() && files.is_empty() {
                return CheckResult::Pass;
            }
        }
        if let Some(t) = self.missing_tool(c) {
            run.note(note(
                NoteKind::MissingTool,
                c.id(),
                format!("skipped: {t} not installed"),
            ));
            return CheckResult::Pass;
        }
        if self.gated(c.active).is_some() {
            if let Some(n) = c.active.rule.when.as_ref().and_then(|w| w.note.as_ref()) {
                run.note(note(NoteKind::Environment, c.id(), format!("skipped: {n}")));
            }
            return CheckResult::Pass;
        }
        run.ran(c.id());
        let mut cmd = c.target.run.clone();
        let mut whole = true;
        if matches!(mode, Mode::Changed | Mode::Since(_) | Mode::Turn(_))
            && let Some(cr) = &c.target.changed_run
            && !files.is_empty()
        {
            cmd = cr.clone();
            whole = false;
        }
        let uses_files = !whole && cmd.contains("{files}");
        // in a commit and in CI nothing is written: the files as they were, to put back; a
        // command given files runs alone, so what changed them is its own doing
        let keep = matches!(mode, Mode::Changed | Mode::Since(_));
        let _alone =
            (keep && uses_files).then(|| run.tree.write().unwrap_or_else(|e| e.into_inner()));
        let _shared =
            (keep && !uses_files).then(|| run.tree.read().unwrap_or_else(|e| e.into_inner()));
        let kept: Vec<(String, Vec<u8>)> = if keep && uses_files {
            files
                .iter()
                .filter_map(|f| {
                    std::fs::read(self.root.join(f))
                        .ok()
                        .map(|b| (f.clone(), b))
                })
                .collect()
        } else {
            Vec::new()
        };
        let (exit, out) = self.exec(run, c, &cmd, &files, uses_files, None);
        for (f, before) in kept {
            let path = self.root.join(&f);
            if std::fs::read(&path).ok().as_ref() != Some(&before) {
                let _ = std::fs::write(&path, &before);
                rewritten.push(f);
            }
        }
        drop(_alone);
        drop(_shared);
        match exit {
            Exit::Status(0) => return CheckResult::Pass,
            Exit::Budget(s) => {
                run.note(note(NoteKind::ForgeFailure, c.id(), format!("not checked: the run's time budget ran out after {s}s, before this check finished")));
                return CheckResult::Pass;
            }
            Exit::TimedOut(s) => {
                let mut f = Finding::error(
                    c.id(),
                    format!(
                        "timed out after {s}s and was stopped (a hung test, or a service that never answers?); its output until then:\n{}",
                        diagnostics::excerpt(&out, 15, &self.formats())
                    ),
                );
                f.message = f.message.trim_end().to_string();
                return CheckResult::Fail(vec![f]);
            }
            Exit::Failed(why) => {
                run.note(note(
                    NoteKind::ForgeFailure,
                    c.id(),
                    format!("not checked: the check could not start ({why})"),
                ));
                return CheckResult::Pass;
            }
            Exit::Status(_) => {}
        }
        // a declared dependency the environment lacks is the environment's state, not the
        // change's: the person is told, and only what remains can fail (§10.4)
        let out = if c.target.stage == Stage::Typecheck {
            let (kept, missing) = crate::missing::split(
                &self.root,
                &out,
                &forge_packs::diagnostics::of(&crate::adapters::Adapters::of(&self.root)),
            );
            if missing.is_empty() {
                out
            } else {
                run.note(crate::missing::missing_note(&missing, c.id()));
                if !kept
                    .lines()
                    .any(|l| diagnostics::is_error_diagnostic(l, &self.formats()))
                {
                    return CheckResult::Pass;
                }
                kept
            }
        } else {
            out
        };
        // a builtin that compared with the base itself: its findings are the change's, wherever
        // they are
        if run.files.path(&attributed_name(c.id())).exists() {
            return CheckResult::Fail(cap(
                diagnostics::findings_of(&out, c.id(), &self.root, &self.formats()),
                run.opts.cap(15),
                |x| self.accepted(x),
            ));
        }
        let warn = c.target.fail_on_warnings == Some(true);
        if diagnostics::attributed(c.target.stage, whole) {
            let target = DiagTarget::of(run.change);
            let (what, lines) =
                diagnostics::attribute(&out, &self.root, &target, warn, &self.formats());
            if what == Attribution::Forge {
                run.note(note(
                    NoteKind::Setup,
                    c.id(),
                    "ok: its findings are only in Forge's own files",
                ));
                return CheckResult::Pass;
            }
            if !all {
                match what {
                    // the changed files' findings, and those the change caused elsewhere (a
                    // caller it broke)
                    Attribution::Changed | Attribution::Other
                        if c.target.stage == Stage::Typecheck =>
                    {
                        return self.typecheck_compare(run, c, &cmd, &files, uses_files, &out);
                    }
                    // only other files: what the change caused there counts
                    Attribution::Other => {
                        return self.base_compare(run, c, &cmd, &files, uses_files, &out, 15);
                    }
                    Attribution::Warnings => {
                        run.note(note(NoteKind::Environment, c.id(), "ok: only warnings"));
                        return CheckResult::Pass;
                    }
                    // every finding in a file the change touched, old or new
                    Attribution::Changed => {
                        return CheckResult::Fail(cap(
                            diagnostics::findings_of(
                                &lines.join("\n"),
                                c.id(),
                                &self.root,
                                &self.formats(),
                            ),
                            run.opts.cap(15),
                            |x| self.accepted(x),
                        ));
                    }
                    _ => {}
                }
            }
        }
        // a failure that names no file counts as it is: a failing test is a failing test,
        // whatever its cause
        let n = if c.target.stage == Stage::Test {
            25
        } else {
            15
        };
        CheckResult::Fail(self.failure_findings(c.id(), c.target.stage, &out, n, run.opts.cap(n)))
    }

    /// A failure whose findings are all in files the change did not touch (§10.4): the check run
    /// again on the base tree, and only what it did not already report (what the change caused
    /// there) counts. Lines compare with their digits
    /// left out, so a count or a line number the edit shifted is not new. After an edit there is
    /// no base tree: the failure is a note, and Stop decides.
    #[allow(clippy::too_many_arguments)]
    fn base_compare(
        &self,
        run: &Ctx<'_>,
        c: &Check<'_>,
        cmd: &str,
        files: &[String],
        uses_files: bool,
        now: &str,
        n: usize,
    ) -> CheckResult {
        let stage = c.target.stage;
        if run.opts.phase == Phase::PostEdit {
            run.note(note(
                NoteKind::Environment,
                c.id(),
                "failed naming no added line; the Stop check compares it with the base",
            ));
            return CheckResult::Pass;
        }
        let base_name = run.change.base_name();
        let why = match crate::base_tree::build(
            run.change,
            self.roles.patterns(crate::base_tree::TOOL_CACHES),
        ) {
            Err(w) => w,
            Ok(tree) => {
                let (exit, base_out) = self.exec(run, c, cmd, files, uses_files, Some(&tree));
                match exit {
                    Exit::Status(0) => {
                        return CheckResult::Fail(self.failure_findings(
                            c.id(),
                            stage,
                            now,
                            n,
                            run.opts.cap(n),
                        ));
                    }
                    Exit::Status(_) => {
                        let tree_path = tree.path().display().to_string();
                        let root = self.root.display().to_string();
                        let key = |l: &str| -> String {
                            l.replace(&tree_path, &root)
                                .trim()
                                .chars()
                                .filter(|ch| !ch.is_ascii_digit())
                                .collect()
                        };
                        let mut before: Vec<String> = base_out
                            .lines()
                            .map(key)
                            .filter(|k| !k.is_empty())
                            .collect();
                        let mut new = Vec::new();
                        for l in now.lines() {
                            let k = key(l);
                            if k.is_empty() {
                                continue;
                            }
                            match before.iter().position(|b| *b == k) {
                                Some(i) => {
                                    before.remove(i);
                                }
                                None => new.push(l),
                            }
                        }
                        if new.is_empty() {
                            run.note(note(
                                NoteKind::Environment,
                                c.id(),
                                format!("ok for this change: what it reports was already there at {base_name}"),
                            ));
                            return CheckResult::Pass;
                        }
                        return CheckResult::Fail(self.failure_findings(
                            c.id(),
                            stage,
                            &new.join("\n"),
                            n,
                            run.opts.cap(n),
                        ));
                    }
                    Exit::TimedOut(s) | Exit::Budget(s) => {
                        format!("the run there was stopped after {s}s")
                    }
                    Exit::Failed(e) => e,
                }
            }
        };
        run.note(note(
            NoteKind::Environment,
            c.id(),
            format!("could not be compared with {base_name}: {why}; all of it counts"),
        ));
        CheckResult::Fail(self.failure_findings(c.id(), stage, now, n, run.opts.cap(n)))
    }

    /// An unattributed failure: its output as findings when it names locations, else the stage's
    /// header and an excerpt.
    /// `n`: the lines of an excerpt; `limit`: the findings listed.
    fn failure_findings(
        &self,
        id: &str,
        stage: Stage,
        out: &str,
        n: usize,
        limit: usize,
    ) -> Vec<Finding> {
        // a launcher's or a tool's lines about the whole run (`error: "playwright" exited with
        // code 1`) say nothing the failure does not
        let out = &self.formats().without_totals(out);
        // a diagnostics run (lint, typecheck, format): each line naming a file is a finding,
        // wherever it is in the output and whatever comes before it (a summary)
        if matches!(stage, Stage::Lint | Stage::Typecheck | Stage::Format) {
            let f = self.formats();
            let from: Vec<&str> = out.lines().skip_while(|l| !f.names_a_file(l)).collect();
            if !from.is_empty() {
                return cap(
                    diagnostics::findings_of(&from.join("\n"), id, &self.root, &f),
                    limit,
                    |_| false,
                );
            }
        }
        let text = diagnostics::excerpt(out, n, &self.formats());
        let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
        if diagnostics::parse_location(first, &self.formats()).is_some()
            || text.lines().filter(|l| !l.trim().is_empty()).count() <= 3 && !text.trim().is_empty()
        {
            return diagnostics::findings_of(&text, id, &self.root, &self.formats());
        }
        let body = if text.trim().is_empty() {
            "(it printed nothing)".to_string()
        } else {
            text
        };
        // the rule's own description says what should hold, so the agent knows what to fix
        // when the output alone does not tell
        let header = stage_header(stage).trim_end_matches(':');
        let header = match self.rules.iter().find(|a| a.rule.id == id) {
            Some(a) => {
                let d = a.rule.description.trim().trim_end_matches('.');
                let mut c = d.chars();
                let d = match c.next() {
                    Some(f) => f.to_lowercase().chain(c).collect::<String>(),
                    None => String::new(),
                };
                format!("{header} (expected: {d}):")
            }
            None => format!("{header}:"),
        };
        vec![Finding::error(id, format!("{header}\n{body}"))]
    }

    /// `forge_typecheck_compare`: every error in the changed files counts; one in another file
    /// counts when the change caused it (the base has fewer of its text).
    #[allow(clippy::too_many_arguments)]
    fn typecheck_compare(
        &self,
        run: &Ctx<'_>,
        c: &Check<'_>,
        cmd: &str,
        files: &[String],
        uses_files: bool,
        out: &str,
    ) -> CheckResult {
        let now = diagnostics::diag_keys(
            out,
            &self.root,
            &DiagTarget::of(run.change),
            &self.formats(),
        );
        let changed: Vec<String> = now
            .iter()
            .filter(|k| k.in_changed)
            .map(|k| k.line.clone())
            .collect();
        // nothing elsewhere to tell apart: no base run
        if now.iter().all(|k| k.in_changed) || run.opts.phase == Phase::PostEdit {
            return self.typecheck_result(c, changed, run.opts.cap(15));
        }
        let base_name = run.change.base_name();
        let why;
        match crate::base_tree::build(
            run.change,
            self.roles.patterns(crate::base_tree::TOOL_CACHES),
        ) {
            Err(w) => why = w,
            Ok(tree) => {
                let (exit, base_out) = self.exec(run, c, cmd, files, uses_files, Some(&tree));
                let target = DiagTarget::of(run.change);
                match exit {
                    Exit::Status(0) => {
                        let (new, _) = diagnostics::compare_with_base(&now, &[]);
                        return self.typecheck_result(c, new, run.opts.cap(15));
                    }
                    Exit::TimedOut(s) | Exit::Budget(s) => {
                        why = format!("the run there was stopped after {s}s")
                    }
                    Exit::Failed(e) => why = e,
                    Exit::Status(_) => {
                        let (what, _) = diagnostics::attribute(
                            &base_out,
                            tree.path(),
                            &target,
                            false,
                            &self.formats(),
                        );
                        if what == Attribution::None {
                            why = "the run there failed naming no file".into();
                        } else {
                            let base = diagnostics::diag_keys(
                                &base_out,
                                tree.path(),
                                &target,
                                &self.formats(),
                            );
                            let (new, _) = diagnostics::compare_with_base(&now, &base);
                            return self.typecheck_result(c, new, run.opts.cap(15));
                        }
                    }
                }
            }
        }
        run.note(note(
            NoteKind::Environment,
            c.id(),
            format!("its errors in other files could not be compared with {base_name}: {why}; only those in the changed files count"),
        ));
        self.typecheck_result(c, changed, run.opts.cap(15))
    }

    fn typecheck_result(&self, c: &Check<'_>, lines: Vec<String>, limit: usize) -> CheckResult {
        if lines.is_empty() {
            return CheckResult::Pass;
        }
        CheckResult::Fail(cap(
            diagnostics::findings_of(&lines.join("\n"), c.id(), &self.root, &self.formats()),
            limit,
            |x| self.accepted(x),
        ))
    }

    /// Runs one of a check's commands, in each workspace package when it has some; in the base
    /// tree when given. Returns how it ended and its output.
    fn exec(
        &self,
        run: &Ctx<'_>,
        c: &Check<'_>,
        cmd: &str,
        files: &[String],
        uses_files: bool,
        tree: Option<&crate::base_tree::BaseTree>,
    ) -> (Exit, String) {
        let root: PathBuf = tree
            .map(|t| t.path().to_path_buf())
            .unwrap_or_else(|| self.root.clone());
        // a function body, as check.sh rendered each command (`return` works in it)
        let script = format!(
            "{}\nforge_check_cmd() {{\n{}\n}}\nforge_check_cmd",
            shell::preamble(c.id(), &c.tools, &crate::adapters::Adapters::of(&self.root),),
            shell::fill(cmd)
        );
        let mut env = self.env_for(run, c);
        // a builtin reads the tree it checks from FORGE_ROOT: on the base run, the base tree
        if tree.is_some() {
            env.insert(ENV_ROOT.into(), root.as_os_str().to_owned());
        }
        // the environments' variables there (`PYTHONPATH`, §10.6)
        for (k, v) in tree.iter().flat_map(|t| &t.env) {
            env.insert(k.into(), v.clone());
        }
        let timeout = c.target.timeout.map(|s| Duration::from_secs(s as u64));
        let dirs: Vec<Option<&String>> = match c.run_dirs.as_deref() {
            Some(d) => d.iter().map(Some).collect(),
            None => vec![None],
        };
        let all_dirs: &[String] = c.run_dirs.as_deref().unwrap_or(&[]);
        let mut status = Exit::Status(0);
        let mut output = String::new();
        for d in dirs {
            let (cwd, fs, mut env) = match d {
                Some(d) => {
                    // each file in the deepest of the directories that holds it (a package
                    // inside another, `clients/apps/web` in `clients`), so it is checked once
                    let prefix = format!("{d}/");
                    let fs: Vec<String> = files
                        .iter()
                        .filter(|f| {
                            !all_dirs.iter().any(|o| {
                                o.len() > d.len()
                                    && o.starts_with(&prefix)
                                    && f.starts_with(&format!("{o}/"))
                            })
                        })
                        .filter_map(|f| f.strip_prefix(&prefix).map(str::to_string))
                        .collect();
                    if uses_files && fs.is_empty() {
                        continue;
                    }
                    let mut env = env.clone();
                    env.insert(builtins::ENV_WS_ROOT.into(), root.as_os_str().to_owned());
                    (root.join(d), fs, env)
                }
                None => (root.clone(), files.to_vec(), env.clone()),
            };
            env.insert(builtins::ENV_FILES.into(), OsString::from(fs.join("\n")));
            let budget = run.deadline.saturating_duration_since(Instant::now());
            let r = shell::run(&Spec {
                script: script.clone(),
                cwd,
                env,
                stdin: None,
                timeout,
                budget: Some(budget),
            });
            run.add_time(r.took);
            let text = match d {
                Some(d) => diagnostics::prefix_paths(&r.output, d, &self.formats()),
                None => r.output,
            };
            output.push_str(&text);
            match r.exit {
                Exit::Status(0) => {}
                e @ Exit::Status(_) => {
                    if status == Exit::Status(0) {
                        status = e;
                    }
                }
                e => {
                    status = e;
                    break;
                }
            }
        }
        // notes the builtins wrote, and the old protocol's "forge:<id> …" lines
        run.notes(take_notes(&run.files.path(&notes_name(c.id()))));
        let mut kept = Vec::new();
        for l in output.lines() {
            let plain = crate::adapters::strip_ansi(l);
            if let Some(rest) = plain.strip_prefix("forge:") {
                let (rule, text) = rest.split_once(' ').unwrap_or((rest, ""));
                let text = text.trim();
                if !text.is_empty() && !text.starts_with("timed out") {
                    run.note(note(NoteKind::NotEnforced, rule, text.to_string()));
                }
                continue;
            }
            kept.push(l);
        }
        let mut out = kept.join("\n");
        if !out.is_empty() {
            out.push('\n');
        }
        // a diagnostic whose message is below its line, as one line (§16.5 `messages`)
        (status, self.formats().fold(&out))
    }

    /// [`Self::exec`] for a step that holds the run itself: its notes and time merged back.
    fn exec_run(
        &self,
        run: &mut Run<'_>,
        c: &Check<'_>,
        cmd: &str,
        files: &[String],
    ) -> (Exit, String) {
        let cx = Ctx::of(run);
        let r = self.exec(&cx, c, cmd, files, true, None);
        let (notes, took, ran) = cx.finish();
        run.report.notes.extend(notes);
        run.tool_time += took;
        run.checked.extend(ran);
        r
    }

    /// The environment of a check's commands (forge-core's protocol and the checker's).
    fn env_for(&self, run: &Ctx<'_>, c: &Check<'_>) -> BTreeMap<String, OsString> {
        let change = run.change;
        let mut env = shell::base_env(&run.opts.exe);
        let s = |p: &Path| p.as_os_str().to_owned();
        env.insert(ENV_ROOT.into(), s(&self.root));
        env.insert(ENV_RULE.into(), c.id().into());
        let scope = match change.mode.scope() {
            Scope::All => "all",
            Scope::Changed => "changed",
            Scope::Turn => "turn",
        };
        env.insert(ENV_SCOPE.into(), scope.into());
        env.insert(
            builtins::ENV_MODE.into(),
            match &change.mode {
                Mode::All => "all",
                Mode::Changed => "changed",
                Mode::Since(_) => "since",
                Mode::Turn(_) => "turn",
            }
            .into(),
        );
        if change.mode != Mode::All {
            match run.branch {
                Some(Ok(b)) if c.target.branch_base() => {
                    env.insert(ENV_BASE.into(), s(b.base_dir()));
                    env.insert(ENV_CHANGED.into(), s(&run.files.path("changed.branch")));
                }
                _ => {
                    env.insert(ENV_BASE.into(), s(change.base_dir()));
                    env.insert(ENV_CHANGED.into(), s(&run.files.path("changed")));
                }
            }
        }
        env.insert(ENV_NOTES.into(), s(&run.files.path(&notes_name(c.id()))));
        env.insert(builtins::ENV_TMP.into(), s(run.files.dir.path()));
        // a missing pinned tool may be installed at Stop and `forge check`, never after an edit
        if run.opts.phase == Phase::Stop {
            env.insert(tools::ENV_DOWNLOAD.into(), "1".into());
        }
        let accepted: Vec<&str> = self
            .accept
            .iter()
            .filter(|a| a.rule == c.id())
            .filter_map(|a| a.change.as_deref())
            .collect();
        let acc = run.files.path(&format!("accepted.{}", safe(c.id())));
        let _ = std::fs::write(&acc, accepted.join("\n"));
        env.insert(ENV_ACCEPTED.into(), s(&acc));
        if let Some(snap) = &change.snapshot {
            env.insert(builtins::ENV_SNAPSHOT.into(), s(snap));
        }
        env.insert(
            builtins::ENV_ADVISED.into(),
            s(&run.files.path(&advised_name(c.id()))),
        );
        env.insert(
            builtins::ENV_ATTRIBUTED.into(),
            s(&run.files.path(&attributed_name(c.id()))),
        );
        env.insert(builtins::ENV_ROLES.into(), s(&run.files.path("roles.json")));
        env.insert(builtins::ENV_ADDED.into(), s(&run.files.path("added")));
        env.insert(builtins::ENV_CHECKS.into(), s(&run.files.path("checks")));
        for (var, value) in own_configs(&self.root, &c.tools, &self.rules) {
            env.insert(var, value.into());
        }
        let rule_file = run.files.path(&format!("rule.{}.json", safe(c.id())));
        if !rule_file.exists() {
            let _ = std::fs::write(
                &rule_file,
                serde_json::to_string(&CheckRule {
                    rule: c.active.rule.clone(),
                    dirs: c.scope_dirs.clone(),
                })
                .unwrap_or_default(),
            );
        }
        env.insert(builtins::ENV_CHECK_RULE.into(), s(&rule_file));
        env
    }

    // ---------------------------------------------------------------- added lines and formatting

    /// Formats files Forge wrote into the project (its settings, an offer's edits) as the
    /// project's formatters would: each file through the `format_stdin` filter of each check
    /// covering it (the adapters' `format-stdin` operation), so the project's own format check
    /// does not fail on them. A file no filter covers, one a filter fails on, and a `.json` file
    /// the filters would no longer leave valid JSON are left as they are. The files rewritten.
    pub fn format_files(&self, files: &[String], opts: &Options) -> Vec<String> {
        if files.is_empty() || self.checks_where(|t| t.format_stdin.is_some()).is_empty() {
            return Vec::new();
        }
        let Ok(mut change) =
            ChangeSet::for_files_excluding(&self.root, &[], None, &Excluded::of(&self.roles))
        else {
            return Vec::new();
        };
        let Ok(dir) = tempfile::Builder::new().prefix("forge-format.").tempdir() else {
            return Vec::new();
        };
        let mut run = Run {
            change: &mut change,
            opts,
            files: RunFiles { dir },
            deadline: Instant::now() + opts.budget,
            tool_time: Duration::ZERO,
            report: Report::default(),
            advice: Vec::new(),
            branch: None,
            checked: BTreeSet::new(),
        };
        let mut out = Vec::new();
        for f in files {
            let path = self.root.join(f);
            let Ok(text) = std::fs::read(&path) else {
                continue;
            };
            let Some(formatted) = self.format_copy(&mut run, f, &text) else {
                continue;
            };
            if formatted == text
                || (f.ends_with(".json")
                    && serde_json::from_slice::<serde_json::Value>(&formatted).is_err())
            {
                continue;
            }
            if std::fs::write(&path, &formatted).is_ok() {
                out.push(f.clone());
            }
        }
        out
    }

    /// `forge_format_copy`: `content` formatted as `path` would be, by the `format_stdin` filter
    /// of each check covering it, in check order; None when no filter applies or one fails.
    fn format_copy(&self, run: &mut Run<'_>, path: &str, content: &[u8]) -> Option<Vec<u8>> {
        let checks = self.checks_where(|t| t.format_stdin.is_some());
        let mut cur = content.to_vec();
        let mut any = false;
        for c in checks
            .iter()
            .filter(|c| c.target.format_stdin.is_some() && c.scope.matches(path))
        {
            if self.missing_tool(c).is_some() {
                return None;
            }
            let cmd = c.target.format_stdin.clone().unwrap_or_default();
            let script = format!(
                "{}\n{}",
                shell::preamble(c.id(), &c.tools, &crate::adapters::Adapters::of(&self.root),),
                shell::fill(&cmd)
            );
            let mut env = self.env_for(&Ctx::of(run), c);
            env.insert("FORGE_FILE".into(), path.into());
            let r = shell::run(&Spec {
                script,
                cwd: self.root.clone(),
                env,
                stdin: Some(cur.clone()),
                timeout: Some(Duration::from_secs(30)),
                budget: Some(run.deadline.saturating_duration_since(Instant::now())),
            });
            run.tool_time += r.took;
            let _ = take_notes(&run.files.path(&notes_name(c.id())));
            if !r.exit.ok() || (r.output.is_empty() && !cur.is_empty()) {
                return None;
            }
            cur = r.output.into_bytes();
            any = true;
        }
        any.then_some(cur)
    }

    /// `forge_added_lines`: a line counts when it is added against the base copy and against the
    /// base copy formatted as the file would be, so a whole-file format does not make untouched
    /// lines the change's. Formatted base copies are kept in the turn snapshot.
    fn format_added_lines(&self, run: &mut Run<'_>) {
        if run.change.mode == Mode::All
            || !self
                .checks()
                .iter()
                .any(|c| c.target.format_stdin.is_some())
        {
            return;
        }
        let todo: Vec<(String, BTreeSet<u32>)> = run
            .change
            .added
            .iter()
            .filter_map(|(p, a)| match a {
                Added::Lines(l) if !l.is_empty() => Some((p.clone(), l.clone())),
                _ => None,
            })
            .collect();
        if let Some(s) = &run.change.snapshot {
            invalidate_format_cache(&self.root, s, self.roles.patterns(FORMATTER_CONFIGS));
        }
        for (path, raw) in todo {
            let Some(base) = run.change.base_copy(&path) else {
                continue;
            };
            let base_bytes = std::fs::read(&base).unwrap_or_default();
            let cache = run.change.snapshot.clone();
            let formatted = match cache.as_ref().map(|s| cached_format(s, &path)) {
                Some(Some(Cached::Same)) => continue,
                Some(Some(Cached::Unformattable)) => continue,
                Some(Some(Cached::Formatted(b))) => b,
                _ => {
                    let f = self.format_copy(run, &path, &base_bytes);
                    if let Some(s) = &cache {
                        store_format(s, &path, f.as_deref(), &base_bytes);
                    }
                    match f {
                        Some(f) if f != base_bytes => f,
                        _ => continue,
                    }
                }
            };
            let now = std::fs::read(self.root.join(&path)).unwrap_or_default();
            let now_text = String::from_utf8_lossy(&now).into_owned();
            let fmt = added_lines(&String::from_utf8_lossy(&formatted), &now_text);
            let text: Vec<&str> = now_text.lines().collect();
            let line = |n: u32| text.get(n as usize - 1).copied().unwrap_or("");
            let mut left: BTreeMap<&str, i64> = BTreeMap::new();
            for l in &fmt {
                *left.entry(line(*l)).or_default() += 1;
            }
            let mut keep = BTreeSet::new();
            for n in &raw {
                if fmt.contains(n) {
                    keep.insert(*n);
                    *left.entry(line(*n)).or_default() -= 1;
                }
            }
            for n in &raw {
                if !keep.contains(n)
                    && let Some(k) = left.get_mut(line(*n))
                    && *k > 0
                {
                    *k -= 1;
                    keep.insert(*n);
                }
            }
            run.change.set_added(&path, Added::Lines(keep));
        }
    }
}

enum Cached {
    Same,
    Unformattable,
    Formatted(Vec<u8>),
}

/// The file role whose files at the root, newer than the formatted base copies, drop them.
pub const FORMATTER_CONFIGS: &str = "formatter-configs";

fn cached_format(snap: &Path, path: &str) -> Option<Cached> {
    if !snap.join("format.stamp").is_file() {
        return None;
    }
    if snap.join("same").join(path).is_file() {
        return Some(Cached::Same);
    }
    if snap.join("unformattable").join(path).is_file() {
        return Some(Cached::Unformattable);
    }
    std::fs::read(snap.join("formatted").join(path))
        .ok()
        .map(Cached::Formatted)
}

fn store_format(snap: &Path, path: &str, formatted: Option<&[u8]>, base: &[u8]) {
    let _ = std::fs::write(snap.join("format.stamp"), b"");
    let (dir, bytes): (&str, &[u8]) = match formatted {
        None => ("unformattable", b""),
        Some(f) if f == base => ("same", b""),
        Some(f) => ("formatted", f),
    };
    let to = snap.join(dir).join(path);
    if let Some(d) = to.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(to, bytes);
}

/// Drops the formatted base copies when a formatter's config at the root (an entry whose name
/// matches one of `configs`, the role `formatter-configs`) is newer than them.
pub fn invalidate_format_cache(root: &Path, snap: &Path, configs: &[String]) {
    let Ok(t) = std::fs::metadata(snap.join("format.stamp")).and_then(|m| m.modified()) else {
        return;
    };
    let globs = forge_packs::glob::Globs::new(configs);
    let newer = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| {
            e.file_name().to_str().is_some_and(|n| globs.matches(n))
                && std::fs::metadata(e.path())
                    .and_then(|m| m.modified())
                    .is_ok_and(|m| m >= t)
        });
    if newer {
        for d in ["formatted", "unformattable", "same"] {
            let _ = std::fs::remove_dir_all(snap.join(d));
        }
        let _ = std::fs::remove_file(snap.join("format.stamp"));
    }
}

impl Checker {
    /// The files of the role `prose`, which grep targets never look at.
    fn prose(&self) -> GlobList {
        GlobList::new(self.roles.patterns(PROSE))
    }
}

fn lang_key(l: SupportLang) -> &'static str {
    match l {
        SupportLang::Python => "python",
        SupportLang::Yaml => "yaml",
        _ => "tsx",
    }
}

fn safe(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// The file a check's builtins write their notes to: its own, as checks run at the same time.
fn notes_name(rule: &str) -> String {
    format!("notes.{}", safe(rule))
}

fn advised_name(id: &str) -> String {
    format!("advised.{}", safe(id))
}

fn attributed_name(id: &str) -> String {
    format!("attributed.{}", safe(id))
}

fn rule_finding(rule: &Rule, mode: RuleMode, path: &str, line: u32) -> Finding {
    // a no-increase rule's match is listed only by an audit: something to improve, not a failure
    let f = if matches!(mode, RuleMode::Advise | RuleMode::NoIncrease) {
        Finding::advice(&rule.id, rule.description.clone())
    } else {
        Finding::error(&rule.id, rule.description.clone())
    };
    f.at(path.to_string(), Some(line))
}

fn auto_fixed(path: &str, codes: Option<&str>) -> Finding {
    let what = match codes {
        Some(c) if !c.is_empty() => format!("safe fixes were applied ({c})"),
        _ => "safe lint fixes were applied".to_string(),
    };
    Finding::advice(
        "forge/auto-fix",
        format!("{what}; re-read the file before editing it again"),
    )
    .at(path.to_string(), None)
}

fn fix_linted_or_fixed(checks: &[Check<'_>], f: &str) -> bool {
    checks
        .iter()
        .any(|c| c.target.stage == Stage::Lint && c.target.fix_run.is_some() && c.scope.matches(f))
}

/// The first `n` findings; the count of the others said at the end of the last, never as a
/// finding of its own about no file (which an accept of the file would not cover). The accepted
/// findings are dropped first, so the count is of those left.
fn cap(mut f: Vec<Finding>, n: usize, accepted: impl Fn(&Finding) -> bool) -> Vec<Finding> {
    f.retain(|x| !accepted(x));
    if f.len() > n {
        let more = f.len() - n;
        f.truncate(n);
        if let Some(last) = f.last_mut() {
            last.message.push_str(&format!("\n... and {more} more"));
        }
    }
    f
}

fn take_notes(file: &Path) -> Vec<Note> {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    if !text.is_empty() {
        let _ = std::fs::write(file, "");
    }
    text.lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

fn dedupe_notes(notes: &mut Vec<Note>) {
    let mut seen = BTreeSet::new();
    notes.retain(|n| seen.insert(format!("{n}")));
}

#[cfg(test)]
mod tests {
    use forge_core::Finding;

    /// The findings past the cap are counted at the end of the last one kept, not as a finding
    /// about no file; the accepted ones are dropped first (an accept of the file clears them all).
    #[test]
    fn the_count_past_the_cap_is_the_last_findings() {
        let found: Vec<Finding> = (0..20)
            .map(|i| {
                Finding::error("supply-chain/vuln-audit", format!("vuln {i}")).at("bun.lock", None)
            })
            .collect();
        let capped = super::cap(found.clone(), 15, |_| false);
        assert_eq!(capped.len(), 15);
        assert!(capped.iter().all(|f| f.path.as_deref() == Some("bun.lock")));
        assert_eq!(capped[14].message, "vuln 14\n... and 5 more");
        let accepted = |f: &Finding| f.path.as_deref() == Some("bun.lock");
        assert!(super::cap(found, 15, accepted).is_empty());
    }

    // ruff's `--show-fixes` summary, read by its adapter's `diagnostics.fixes`
    #[test]
    fn ruff_fix_summary() {
        let fixed = |out: &str| crate::diagnostics::Formats::builtin().fixed(out);
        let out = "Fixed 2 errors:\n- app/a.py:\n    1 × I001 (unsorted-imports)\n    1 × UP006 (non-pep585-annotation)\n\nFound 2 errors (2 fixed, 0 remaining).\n";
        assert_eq!(
            fixed(out),
            [
                ("app/a.py".to_string(), "I001".to_string()),
                ("app/a.py".to_string(), "UP006".to_string())
            ]
        );
        // ruff 0.9's own output, the remaining diagnostics first
        let out = "a.py:3:1: UP035 `typing.List` is deprecated, use `list` instead\na.py:6:10: UP006 Use `list` instead of `List` for type annotation\n\nFixed 2 errors:\n- a.py:\n    1 × I001 (unsorted-imports)\n- b.py:\n    1 × I001 (unsorted-imports)\n\nFound 8 errors (2 fixed, 6 remaining).\nNo fixes available (4 hidden fixes can be enabled with the `--unsafe-fixes` option).\n";
        assert_eq!(
            fixed(out),
            [
                ("a.py".to_string(), "I001".to_string()),
                ("b.py".to_string(), "I001".to_string())
            ]
        );
        assert!(fixed("Found 1 error.\n- a.py:\n    1 × I001 (x)\n").is_empty());
    }
}
