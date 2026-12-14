//! `forge check` (chapter 08, 11.25–11.29): runs the active rules on a change or the whole project through
//! forge-check, and prints the run report. Also the pre-commit check git's hook runs.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use forge_check::{
    AdviceLedger, ApprovedTests, Check, CheckError, Disposition, Engine, Request, RuleRun, RunResult, RunStatus, Step,
    ToolBench,
};
use forge_core::ids::RuleId;
use forge_core::output::{Finding, Location, Note, NoteKind};
use forge_core::world::env::Caller;
use forge_core::world::home::RepoId;
use forge_model::{Decisions, Plan};
use forge_packs::ids::PackId;
use forge_tools::ToolResolver;
use forge_tools::provision::NetPolicy;
use forge_tools::runner::ToolRunner;
use serde_json::{Value, json};

use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::project::{Loaded, PROJECT_FILE, Target};
use crate::servers::ProjectServers;
use crate::status::pretty;
use crate::wiring::{FactsUnits, ToolBase, WithEnvironments, machine};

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

/// The `forge` commands the agent may run (11.30), by their first words: every other is refused.
const AGENT_COMMANDS: &[&str] = &["activate", "exec", "hook", "internal", "serve", "types", "use", "pack"];

/// Whether the agent may run the `forge` command whose words follow the program name (11.30).
pub fn agent_may_run<S: AsRef<str>>(words: &[S]) -> bool {
    words.first().is_some_and(|w| AGENT_COMMANDS.contains(&w.as_ref()))
}

/// Refuses a command run with `CLAUDECODE` set (11.30), given the words after the program name. `statusline` runs:
/// Claude Code sets the variable for the person's status line too; the agent's own call of it is denied before it
/// runs (09.46).
pub fn refuse_agent<S: AsRef<str>>(ctx: &Context<'_>, words: &[S]) -> Result<(), AppError> {
    let statusline = words.first().is_some_and(|w| w.as_ref() == "statusline");
    match ctx.world.env.caller() {
        Caller::Agent if !agent_may_run(words) && !statusline => Err(AppError::RunByAgent),
        Caller::Agent | Caller::Person => Ok(()),
    }
}

/// `forge check`: exit 0 on `pass` (advice only included), 1 on a blocking finding, 2 on `not-run` (08.62).
pub fn check(ctx: &Context<'_>, flags: &CheckFlags) -> Result<Exit, AppError> {
    let loaded = Loaded::load(ctx, Target::Project(forge_apply::desired::SettingsTarget::Shared))?;
    loaded.refuse_unknown_ids()?;
    let only: Option<BTreeSet<RuleId>> = match &flags.rules {
        None => None,
        Some(ids) => Some(
            ids.iter()
                .map(|id| {
                    RuleId::parse(id)
                        .ok()
                        .filter(|r| loaded.catalog.rule(r).is_some())
                        .ok_or_else(|| AppError::UnknownId(id.clone()))
                })
                .collect::<Result<_, _>>()?,
        ),
    };
    let request = match &flags.scope {
        Scope::Changed => Request::Commit,
        Scope::Since(reference) => Request::PullRequest { reference: reference.clone() },
        Scope::All => Request::FullReport,
    };
    let mut result = checking(ctx, &loaded, NetPolicy::Allowed, |c| {
        // 06.126: the type service, started when none answers, with the units whose rules ask it loaded, held by
        // this check as a session of its own and left when it ends
        let typed = c.plan.type_units(|id| only.as_ref().is_none_or(|o| o.contains(id)));
        let holder = format!("check-{}", std::process::id());
        let (started, held) = c.servers().ensure_types(&typed, Some(&holder));
        let mut result = c.run(&request, only.as_ref()).unwrap_or_else(|e| RunResult::not_run(request.trigger(), &e));
        drop(held);
        result.output.notes.extend(started);
        result
    })?;
    result.output.notes.extend(ctx.launcher.cloned());
    let text = if flags.json {
        format!("{}\n", pretty(&json_report(&result)))
    } else {
        let mut t = match flags.scope {
            Scope::All => full_report(&result),
            Scope::Changed | Scope::Since(_) => person_report(&result),
        };
        if flags.scope == Scope::Changed && result.status == RunStatus::Fail {
            t.push_str(&accept_suggestion(&result, !loaded.config_exists || loaded.config.accept.is_empty()));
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
    /// The plan.
    pub(crate) plan: &'a Plan<'f, 'c>,
    decisions: &'a Decisions<'c>,
    settings: &'a BTreeMap<PackId, Value>,
    repo: &'a RepoId,
    /// The tool specs and the resolver's base.
    pub(crate) tools: &'a ToolBase<'a>,
    /// The tool resolver of this command.
    pub(crate) resolver: &'a ToolResolver<'a>,
    /// The units, as forge-tools resolves in them.
    pub(crate) units: &'a FactsUnits,
    /// This machine, its units' environments found.
    pub(crate) machine: &'a WithEnvironments<'a>,
    /// The level's base: the repository root, or the user level's directory.
    pub(crate) root: &'a Path,
}

/// What a level is read into before it is made ready: its plan and decisions (a command's, or the session's cached
/// ones), its packs' settings, its repository id and base.
pub(crate) struct Level<'a, 'f, 'c> {
    pub(crate) plan: &'a Plan<'f, 'c>,
    pub(crate) decisions: &'a Decisions<'c>,
    pub(crate) settings: &'a BTreeMap<PackId, Value>,
    pub(crate) repo: &'a RepoId,
    pub(crate) root: &'a Path,
}

/// Makes `level` ready, its tools provisioned under `net` (06.96), and hands it to `f`.
pub(crate) fn ready<R>(
    ctx: &Context<'_>,
    level: &Level<'_, '_, '_>,
    net: NetPolicy,
    f: impl FnOnce(&Checker<'_, '_, '_>) -> R,
) -> R {
    let world = ctx.world;
    let tools = ToolBase::new(world, level.plan.facts().catalog(), (level.repo.clone(), level.root));
    let resolver = tools.resolver(net);
    let here = machine(world, level.root);
    let units = FactsUnits::of(level.plan, level.root, &here, ctx, tools.kept());
    let here = WithEnvironments { here, units: &units };
    let out = f(&Checker {
        ctx,
        plan: level.plan,
        decisions: level.decisions,
        settings: level.settings,
        repo: level.repo,
        tools: &tools,
        resolver: &resolver,
        units: &units,
        machine: &here,
        root: level.root,
    });
    // 06.12: the versions read in this run are kept for the next.
    resolver.finish();
    out
}

/// Reads `loaded`'s level (facts, plan, decisions) and makes it ready under `net` for `f`.
pub(crate) fn checking<R>(
    ctx: &Context<'_>,
    loaded: &Loaded<'_>,
    net: NetPolicy,
    f: impl FnOnce(&Checker<'_, '_, '_>) -> R,
) -> Result<R, AppError> {
    let facts = loaded.facts(ctx.world)?;
    let plan = loaded.plan(&facts)?;
    let decisions = loaded.decisions()?;
    let settings = &loaded.config.settings;
    let level = Level { plan: &plan, decisions: &decisions, settings, repo: &loaded.repo, root: loaded.base() };
    Ok(ready(ctx, &level, net, f))
}

impl<'a, 'f, 'c> Checker<'a, 'f, 'c> {
    /// The project's servers, prepared from its plan and this command's resolver.
    pub(crate) fn servers(&self) -> ProjectServers<'a, 'f, 'c> {
        ProjectServers {
            world: self.ctx.world,
            registry: self.ctx.registry,
            plan: self.plan,
            root: self.root,
            resolver: self.resolver,
            units: self.units,
            forge: self.ctx.exe,
        }
    }

    /// Starts the type services of `units` that none answers (06.126); what starting them noted.
    pub(crate) fn start_types(&self, units: &[String]) -> Vec<Note> {
        self.servers().ensure_types(units, None).0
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
        self.running(request, only, (&ApprovedTests::new(), &AdviceLedger::new()), self.resolver.runner().unserved())
    }

    /// One run on `request`, given the test edits approved and the advice shown this turn (a session's, 09).
    pub(crate) fn run_in(
        &self,
        request: &Request,
        only: Option<&BTreeSet<RuleId>>,
        approved: &ApprovedTests,
        ledger: &AdviceLedger,
    ) -> Result<RunResult, CheckError> {
        self.running(request, only, (approved, ledger), self.resolver.runner())
    }

    fn running(
        &self,
        request: &Request,
        only: Option<&BTreeSet<RuleId>>,
        (approved, ledger): (&ApprovedTests, &AdviceLedger),
        runner: ToolRunner<'_>,
    ) -> Result<RunResult, CheckError> {
        let world = self.ctx.world;
        let bench = ToolBench::new(self.resolver, runner, self.units, self.root);
        let functions = Engine::new(self.plan.facts().catalog(), self.ctx.registry, approved);
        let git = world.git.repo(self.root);
        let repo_state = world.home.repo_state_dir(self.repo);
        Check {
            plan: self.plan,
            decisions: self.decisions,
            settings: self.settings,
            tools: &bench,
            registry: self.ctx.registry,
            functions: &functions,
            world,
            machine: self.machine,
            git: &git,
            repo_state: &repo_state,
            only,
            ledger,
        }
        .run(request)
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

/// A note's line, and its next step on the line under it (11.40).
fn with_step(n: &Note) -> String {
    match &n.next {
        Some(step) => format!("{n}\n    {step}"),
        None => n.to_string(),
    }
}

fn notes_text(out: &mut String, notes: impl IntoIterator<Item = String>) {
    let notes: Vec<String> = notes.into_iter().collect();
    if !notes.is_empty() {
        out.push_str("Notes:\n");
        for n in notes {
            let _ = writeln!(out, "  {n}");
        }
    }
}

/// 11.25: the blocking findings, then the advice, then the notes.
fn person_report(r: &RunResult) -> String {
    let mut out = String::new();
    for f in blocking(r).chain(advice(r)) {
        let _ = writeln!(out, "{}", f.person_text());
    }
    notes_text(&mut out, r.output.notes.iter().map(with_step));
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
    let uncovered = [NoteKind::MissingTool, NoteKind::NotEnforced, NoteKind::ForgeFailure];
    let (not_covered, other): (Vec<_>, Vec<_>) = r.output.notes.iter().partition(|n| uncovered.contains(&n.kind));
    if !not_covered.is_empty() {
        out.push_str("Not covered (install what is missing, then run it again):\n");
        for n in &not_covered {
            let _ = writeln!(out, "  {n}");
            if let Some(step) = &n.next {
                let _ = writeln!(out, "    {step}");
            }
        }
    }
    if !r.not_applicable.is_empty() {
        let na: Vec<&str> = r.not_applicable.iter().map(RuleId::as_str).collect();
        let _ = writeln!(out, "Not applicable without a change: {}", na.join(", "));
    }
    by_rule(&mut out, &shown);
    notes_text(&mut out, other.iter().map(|n| with_step(n)));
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
    let notes: Vec<Value> = r
        .output
        .notes
        .iter()
        .map(|n| {
            let mut v = json!({"kind": n.kind, "rule": n.subject.as_ref().map(|s| s.as_str()), "text": n.text});
            if let Some(step) = &n.next {
                v["next"] = json!(step);
            }
            v
        })
        .collect();
    let ms = |steps: &mut dyn Iterator<Item = &(Step, std::time::Duration)>| -> u128 {
        steps.map(|(_, d)| d.as_millis()).sum()
    };
    let tools = ms(&mut r.timings.iter().filter(|(s, _)| matches!(s, Step::Phase(_))));
    let all = ms(&mut r.timings.iter());
    json!({
        "status": status,
        "exit": r.exit_code(),
        "findings": findings,
        "notes": notes,
        "ran": ran(r).into_iter().map(RuleId::as_str).collect::<Vec<_>>(),
        "timings_ms": {"forge": all.saturating_sub(tools), "tools": tools},
    })
}
