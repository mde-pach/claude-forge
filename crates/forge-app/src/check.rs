//! `forge check` (chapter 08, 11.25–11.29): runs the active rules on a change or the whole project through
//! forge-check, and prints the run report. Also the pre-commit check git's hook runs.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use forge_check::{
    AdviceLedger, ApprovedTests, Check, CheckError, Disposition, Request, RuleRun, RunResult, RunStatus, Step,
    ToolBench,
};
use forge_core::ids::RuleId;
use forge_core::output::{Finding, Location, Note};
use forge_core::world::env::Caller;
use forge_core::world::home::RepoId;
use forge_project::Stages;
use forge_project::model::{Decisions, Plan};
use forge_project::packs::ids::PackId;
use forge_tools::ToolTable;
use forge_tools::runner::ToolRunner;
use serde_json::{Value, json};

use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::project::{Opened, PROJECT, opened};
use crate::report::note_lines;
use crate::servers::ProjectServers;
use crate::status::pretty;
use crate::wiring::{FactsUnits, WithEnvironments, machine};
use forge_project::{PROJECT_FILE, PackHost, Runtime};
use forge_services::types::client::Holder;

/// What `forge check` runs on (`--changed`, `--since`, `--all` exclude each other).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    /// `--changed`: the staged change against `HEAD`, the commit check (also git's pre-commit hook).
    Changed,
    /// `--since <ref>`: everything since `git merge-base <ref> HEAD`.
    Since(String),
    /// `--all` (the default): the full report.
    All,
}

/// What `forge check` was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckFlags {
    /// The change.
    pub scope: Scope,
    /// `--rules`: only these rules, active or not.
    pub rules: Option<Vec<String>>,
    /// `--json`: the run report as JSON (11.26).
    pub json: bool,
}

/// Who may run a `forge` command (11.30).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RunBy {
    /// The agent too.
    Anyone,
    /// Claude Code or Forge itself, which run it with `CLAUDECODE` set for the person; the agent's own call is denied
    /// before it runs (09.46).
    Host,
    /// The person alone.
    Person,
}

/// Who may run the command line whose words follow the program name: by its first word, the one table of them. A line
/// that names no command (`--version`, `--help`) is anyone's.
fn run_by<S: AsRef<str>>(words: &[S]) -> RunBy {
    match words.first().map(AsRef::as_ref) {
        Some("activate" | "exec" | "hook" | "internal" | "serve" | "types" | "use" | "pack") | None => RunBy::Anyone,
        Some(option) if option.starts_with('-') => RunBy::Anyone,
        Some("statusline" | "reap") => RunBy::Host,
        Some(_) => RunBy::Person,
    }
}

/// Whether the agent may run the `forge` command whose words follow the program name (09.46).
pub fn agent_may_run<S: AsRef<str>>(words: &[S]) -> bool {
    run_by(words) == RunBy::Anyone
}

/// Refuses a command run with `CLAUDECODE` set (11.30), given the words after the program name.
pub fn refuse_agent<S: AsRef<str>>(ctx: &Context<'_>, words: &[S]) -> Result<(), AppError> {
    match (ctx.world.env.caller(), run_by(words)) {
        (Caller::Agent, RunBy::Person) => Err(AppError::RunByAgent),
        (Caller::Agent | Caller::Person, _) => Ok(()),
    }
}

/// `forge check`: exit 0 on `pass` (advice only included), 1 on a blocking finding, 2 on `not-run` (08.62).
pub fn check(ctx: &Context<'_>, flags: &CheckFlags) -> Result<Exit, AppError> {
    let request = match &flags.scope {
        Scope::Changed => Request::Commit,
        Scope::Since(reference) => Request::PullRequest { reference: reference.clone() },
        Scope::All => Request::FullReport,
    };
    opened(ctx, (PROJECT, request.trigger()), |o| {
        o.stages.project().refuse_unknown_ids()?;
        let catalog = o.stages.catalog()?;
        let only: Option<BTreeSet<RuleId>> = match &flags.rules {
            None => None,
            Some(ids) => Some(
                ids.iter()
                    .map(|id| {
                        RuleId::parse(id)
                            .ok()
                            .filter(|r| catalog.rule(r).is_some())
                            .ok_or_else(|| AppError::UnknownId(id.clone()))
                    })
                    .collect::<Result<_, _>>()?,
            ),
        };
        let result = checking(ctx, o, |c| {
            // 06.126: the type service, started when none answers, with the plan's type units loaded, held by this
            // check as a session of its own and left when it ends
            let holder = format!("check-{}", std::process::id());
            let (started, held) = c.servers().ensure_types(Some(Holder::Held(&holder)));
            let mut result =
                c.run(&request, only.as_ref()).unwrap_or_else(|e| RunResult::not_run(request.trigger(), &e));
            drop(held);
            started.into_iter().for_each(|n| result.output.note(n));
            result
        })?;
        reported(ctx, flags, o, result)
    })
}

/// Prints the run report of `result` and ends as its status says (08.62).
fn reported(ctx: &Context<'_>, flags: &CheckFlags, o: &Opened<'_>, mut result: RunResult) -> Result<Exit, AppError> {
    ctx.launcher.cloned().into_iter().for_each(|n| result.output.note(n));
    let text = if flags.json {
        format!("{}\n", pretty(&json_report(&result)))
    } else {
        let mut t = match flags.scope {
            Scope::All => full_report(&result),
            Scope::Changed | Scope::Since(_) => person_report(&result),
        };
        if flags.scope == Scope::Changed && result.status == RunStatus::Fail {
            let project = o.stages.project();
            let no_accepts = !project.config_exists()? || project.config()?.accept.is_empty();
            t.push_str(&accept_suggestion(&result, no_accepts));
        }
        t
    };
    ctx.out.print(&text)?;
    Ok(match result.status {
        RunStatus::Pass | RunStatus::AdviceOnly => Exit::Done,
        RunStatus::Fail => Exit::No,
        RunStatus::NotRun => Exit::CouldNotRun,
    })
}

/// A level made ready: its plan, decisions, tools and units, built once per command by [`ready`]. `forge check`
/// checks through it, and so do `forge pack test` for each case project (04.84), `forge serve`, the setup
/// commands' analysis and the session's runs.
pub(crate) struct Checker<'a, 'f, 'c> {
    pub(crate) ctx: &'a Context<'a>,
    /// The stages the level is read from.
    pub(crate) stages: Stages<'c, 'c>,
    /// The plan.
    pub(crate) plan: &'a Plan<'f, 'c>,
    /// The decisions the plan was built with.
    pub(crate) decisions: &'a Decisions<'c>,
    settings: &'a BTreeMap<PackId, Value>,
    repo: &'a RepoId,
    /// The Project's tool table.
    pub(crate) tools: &'a ToolTable<'a>,
    /// The units, as forge-tools resolves in them.
    pub(crate) units: &'a FactsUnits,
    /// This machine, its units' environments found.
    pub(crate) machine: &'a WithEnvironments<'a>,
    /// The level's base: the repository root, or the user level's directory.
    pub(crate) root: &'a Path,
    /// The door into pack code.
    pub(crate) host: &'a PackHost<'a>,
    /// The Project's servers.
    pub(crate) runtime: Runtime<'a>,
}

/// What a level is read into before it is made ready: its plan and decisions (a command's, or the session's cached
/// ones), its packs' settings, its Project's tool table, pack host and runtime, its repository
/// id and base.
pub(crate) struct Level<'a, 'f, 'c> {
    pub(crate) stages: Stages<'c, 'c>,
    pub(crate) plan: &'a Plan<'f, 'c>,
    pub(crate) decisions: &'a Decisions<'c>,
    pub(crate) settings: &'a BTreeMap<PackId, Value>,
    pub(crate) tools: &'a ToolTable<'a>,
    pub(crate) repo: &'a RepoId,
    pub(crate) root: &'a Path,
    pub(crate) host: &'a PackHost<'a>,
    pub(crate) runtime: Runtime<'a>,
}

/// Makes `level` ready (its units' environments found) and hands it to `f`.
pub(crate) fn ready<'f, 'c, R>(
    ctx: &Context<'_>,
    level: &Level<'_, 'f, 'c>,
    f: impl FnOnce(&Checker<'_, 'f, 'c>) -> R,
) -> R {
    let world = ctx.world;
    let here = machine(world, level.root);
    let units = FactsUnits::of(level.plan, level.root, &here, (world, level.host), level.tools);
    let here = WithEnvironments { here, units: &units };
    let out = f(&Checker {
        ctx,
        stages: level.stages,
        plan: level.plan,
        decisions: level.decisions,
        settings: level.settings,
        repo: level.repo,
        tools: level.tools,
        units: &units,
        machine: &here,
        root: level.root,
        host: level.host,
        runtime: level.runtime,
    });
    // 06.12: the versions read in this run are kept for the next.
    level.tools.finish();
    out
}

/// Reads `opened`'s level (facts, plan, decisions, tool table) and makes it ready for `f`.
pub(crate) fn checking<'s, R>(
    ctx: &Context<'_>,
    opened: &Opened<'s>,
    f: impl FnOnce(&Checker<'_, 's, 's>) -> R,
) -> Result<R, AppError> {
    let stages = opened.stages;
    let (plan, decisions, tools) = (stages.plan()?, stages.decisions()?, stages.tools()?);
    let settings = &stages.project().config()?.settings;
    let (host, runtime) = (stages.project().host(), stages.project().runtime(ctx.exe));
    let level =
        Level { stages, plan, decisions, settings, tools, repo: &opened.repo, root: opened.base(), host, runtime };
    Ok(ready(ctx, &level, f))
}

impl<'a, 'f, 'c> Checker<'a, 'f, 'c> {
    /// The project's servers, prepared from its plan and the Project's tool table.
    pub(crate) fn servers(&self) -> ProjectServers<'a, 'f, 'c> {
        ProjectServers {
            world: self.ctx.world,
            stages: self.stages,
            plan: self.plan,
            root: self.root,
            tools: self.tools,
            units: self.units,
            forge: self.ctx.exe,
            runtime: self.runtime,
        }
    }

    /// Starts the type service when none answers, with the plan's type units loaded (06.126); what starting noted.
    pub(crate) fn start_types(&self) -> Vec<Note> {
        self.servers().ensure_types(None).0
    }

    /// One run on `request` of the active rules, or of `only` (active or not), outside a session.
    pub(crate) fn run(&self, request: &Request, only: Option<&BTreeSet<RuleId>>) -> Result<RunResult, CheckError> {
        self.run_in(request, only, &ApprovedTests::new(), &AdviceLedger::new())
    }

    /// One run on `request` where every operation runs its command line, none asked to a server (04.84: a served
    /// rule's case is judged both ways).
    pub(crate) fn run_unserved(
        &self,
        request: &Request,
        only: Option<&BTreeSet<RuleId>>,
    ) -> Result<RunResult, CheckError> {
        self.running(request, only, (&ApprovedTests::new(), &AdviceLedger::new()), self.tools.runner().unserved())
    }

    /// One run on `request`, given the test edits approved and the advice shown this turn (a session's, 09).
    pub(crate) fn run_in(
        &self,
        request: &Request,
        only: Option<&BTreeSet<RuleId>>,
        approved: &ApprovedTests,
        ledger: &AdviceLedger,
    ) -> Result<RunResult, CheckError> {
        self.running(request, only, (approved, ledger), self.tools.runner())
    }

    fn running(
        &self,
        request: &Request,
        only: Option<&BTreeSet<RuleId>>,
        (approved, ledger): (&ApprovedTests, &AdviceLedger),
        runner: ToolRunner<'_>,
    ) -> Result<RunResult, CheckError> {
        let world = self.ctx.world;
        let bench = ToolBench::new(self.tools, runner, self.units);
        let git = world.git.repo(self.root);
        let mut result = Check {
            plan: self.plan,
            decisions: self.decisions,
            settings: self.settings,
            tools: &bench,
            servers: self.tools.servers(),
            host: self.host,
            approved,
            world,
            machine: self.machine,
            git: &git,
            repo: self.repo,
            only,
            ledger,
        }
        .run(request)?;
        self.host.failures().into_iter().for_each(|n| result.output.note(n));
        Ok(result)
    }
}

fn blocking(r: &RunResult) -> impl Iterator<Item = &Finding> {
    r.settlement.settled.iter().filter(|s| s.disposition == Disposition::Blocks).map(|s| &s.finding)
}

fn advice(r: &RunResult) -> impl Iterator<Item = &Finding> {
    r.settlement.settled.iter().filter(|s| s.disposition == Disposition::Advice).map(|s| &s.finding)
}

/// The rules whose enforcements ran (11.27).
fn ran(r: &RunResult) -> BTreeSet<&RuleId> {
    r.rule_runs.iter().filter(|x| matches!(x.run, RuleRun::Ran(_))).map(|x| &x.rule).collect()
}

/// `Notes:` and each note (11.25); nothing when there is none.
fn notes_text<'n>(out: &mut String, notes: impl IntoIterator<Item = &'n Note>) {
    let mut notes = notes.into_iter().peekable();
    if notes.peek().is_some() {
        out.push_str("Notes:\n");
        notes.for_each(|n| note_lines(out, n));
    }
}

/// 11.25: the blocking findings, then the advice, then the notes.
fn person_report(r: &RunResult) -> String {
    let mut out = String::new();
    for f in blocking(r).chain(advice(r)) {
        let _ = writeln!(out, "{}", f.person_text());
    }
    notes_text(&mut out, &r.output.notes);
    out
}

/// One rule's findings in the full report: its errors, advice and files.
#[derive(Default)]
struct Tally<'r> {
    errors: usize,
    advice: usize,
    files: BTreeSet<&'r str>,
    findings: Vec<&'r Finding>,
}

impl<'r> Tally<'r> {
    fn add(&mut self, f: &'r Finding, blocking: bool) {
        *(if blocking { &mut self.errors } else { &mut self.advice }) += 1;
        self.files.extend(f.location.as_ref().map(|l| l.path.as_str()));
        self.findings.push(f);
    }

    /// The rule's findings, each message once with every place it was found at.
    fn text(&self, id: &RuleId, out: &mut String) {
        let _ = writeln!(out, "{id} ({})", self.findings.len());
        let mut by_message: Vec<(&str, Vec<&Option<Location>>)> = Vec::new();
        for f in &self.findings {
            match by_message.iter_mut().find(|(m, _)| *m == f.message) {
                Some((_, places)) => places.push(&f.location),
                None => by_message.push((&f.message, vec![&f.location])),
            }
        }
        for (message, places) in by_message {
            let _ = writeln!(out, "  {message}");
            for l in places.into_iter().flatten() {
                let _ = writeln!(out, "  - {l}");
            }
        }
    }
}

/// 11.28's findings by rule: each rule's counts, the rules with errors first, then each rule's findings.
fn by_rule(out: &mut String, shown: &[(&Finding, bool)]) {
    let mut by_rule: BTreeMap<&RuleId, Tally<'_>> = BTreeMap::new();
    for &(f, blocking) in shown {
        by_rule.entry(&f.rule).or_default().add(f, blocking);
    }
    let mut order: Vec<_> = by_rule.into_iter().collect();
    order.sort_by_key(|(id, t)| (t.errors == 0, (*id).clone()));
    if order.is_empty() {
        return;
    }
    out.push_str("By rule:\n");
    for (id, t) in &order {
        let _ = writeln!(out, "  {id}: {} errors, {} advice, {} files", t.errors, t.advice, t.files.len());
    }
    for (id, t) in &order {
        t.text(id, out);
    }
}

/// 11.28: the full report's text.
fn full_report(r: &RunResult) -> String {
    let mut out = String::new();
    let shown: Vec<(&Finding, bool)> = blocking(r).map(|f| (f, true)).chain(advice(r).map(|f| (f, false))).collect();
    let errors = shown.iter().filter(|(_, b)| *b).count();
    let files: BTreeSet<&str> =
        shown.iter().filter_map(|(f, _)| f.location.as_ref().map(|l| l.path.as_str())).collect();
    let rules: BTreeSet<&RuleId> = shown.iter().map(|(f, _)| &f.rule).collect();
    let _ = writeln!(
        out,
        "Full report: {errors} errors, {} advice, from {} rules, in {} files.",
        shown.len() - errors,
        rules.len(),
        files.len()
    );
    let ran = ran(r);
    let passed: Vec<&str> = ran.iter().filter(|id| !rules.contains(*id)).map(|id| id.as_str()).collect();
    let _ = writeln!(out, "Ran: {} rules, {} passed: {}", ran.len(), passed.len(), passed.join(", "));
    let (not_covered, other): (Vec<&Note>, Vec<&Note>) = r.output.notes.iter().partition(|n| n.kind.uncovered());
    if !not_covered.is_empty() {
        out.push_str("Not covered (install what is missing, then run it again):\n");
        not_covered.into_iter().for_each(|n| note_lines(&mut out, n));
    }
    if !r.not_applicable.is_empty() {
        let na: Vec<&str> = r.not_applicable.iter().map(RuleId::as_str).collect();
        let _ = writeln!(out, "Not applicable without a change: {}", na.join(", "));
    }
    by_rule(&mut out, &shown);
    notes_text(&mut out, other);
    out
}

/// 11.29: the accept entries that would set aside each blocking finding.
fn accept_suggestion(r: &RunResult, with_heading: bool) -> String {
    let mut out = format!("\nTo accept these findings, add to {PROJECT_FILE}:\n");
    if with_heading {
        out.push_str("accept:\n");
    }
    for f in blocking(r) {
        let entry = match &f.location {
            Some(l) => format!("{{rule: {}, file: {}, reason: \"<why>\"}}", f.rule, quoted(&l.path)),
            None => format!("{{rule: {}, text: {}, reason: \"<why>\"}}", f.rule, quoted(&f.message)),
        };
        let _ = writeln!(out, "  - {entry}");
    }
    out
}

fn quoted(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

/// 11.26: the run report as one object.
fn json_report(r: &RunResult) -> Value {
    let status = match r.status {
        RunStatus::Pass | RunStatus::AdviceOnly => "pass",
        RunStatus::Fail => "fail",
        RunStatus::NotRun => "not-run",
    };
    let findings: Vec<_> = blocking(r).chain(advice(r)).collect();
    let ms = |steps: &mut dyn Iterator<Item = &(Step, std::time::Duration)>| -> u128 {
        steps.map(|(_, d)| d.as_millis()).sum()
    };
    let tools = ms(&mut r.timings.iter().filter(|(s, _)| matches!(s, Step::Phase(_))));
    let all = ms(&mut r.timings.iter());
    json!({
        "status": status,
        "exit": r.exit_code(),
        "findings": findings,
        "notes": r.output.notes,
        "ran": ran(r).into_iter().map(RuleId::as_str).collect::<Vec<_>>(),
        "timings_ms": {"forge": all.saturating_sub(tools), "tools": tools},
    })
}
