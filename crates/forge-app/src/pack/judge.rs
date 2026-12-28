//! A rule case judged as `forge check` judges a change (04.84), and its verdict.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use forge_apply::Audience;
use forge_check::{Disposition, Origin, Request, RuleRun, RunResult, Skip, TurnStart};
use forge_core::ids::RuleId;
use forge_core::world::git::GitRepo;
use forge_project::model::{Inactivity, Placement, Plan};
use forge_project::packs::model::items::Severity;
use forge_project::{Project, Repository};
use forge_services::policy::WAITS;
use forge_services::types::client::TypesClient;
use forge_tools::audit::Expect;
use forge_tools::config::IncludeEdit;

use super::files::{mark_executable, write_files};
use super::install::link_environments;
use super::project::case_config;
use super::{Prepared, RuleCases, Shared};
use crate::check::{Checker, checking};
use crate::exit::AppError;
use crate::project::{Opened, PROJECT};
use crate::report::sources::inactivity;
use forge_project::PROJECT_FILE;

/// How long a case waits for its repository's type services to finish loading after they could not answer.
const TYPES_LOADED_WAIT: Duration = Duration::from_secs(180);

type Files = BTreeMap<String, String>;

/// Why the rule `id` is active nowhere in `plan`, and whether its own `when` says so; `None` when it is active.
fn inactive(plan: &Plan<'_, '_>, id: &RuleId) -> Option<(String, bool)> {
    let Some(r) = plan.rules().find(|r| &r.rule.id == id) else {
        return Some(("it is not in the plan".to_owned(), false));
    };
    match &r.placement {
        Placement::Active { .. } => None,
        Placement::Inactive(why) => Some((inactivity(why), matches!(why, Inactivity::Condition(_)))),
    }
}

/// Commits what is staged as the head, or amends it.
fn commit(git: &GitRepo, amend: bool) -> Result<(), String> {
    let mut args = vec!["-c", "user.name=forge", "-c", "user.email=forge@localhost", "commit", "-q"];
    // `--allow-empty`: the previous case of this repository may have committed the same tree.
    args.extend(["--no-verify", "--allow-empty", "-m", "head"]);
    if amend {
        args.push("--amend");
    }
    git.run(&args).map(drop).map_err(|e| e.to_string())
}

/// Writes the tool configs `forge apply` would write in the case project (Forge's layers and the includes,
/// 06.59–06.64); what it wrote, by path.
fn tool_configs(o: &Opened<'_>, rule: &RuleId) -> Result<Files, String> {
    let plan = o.stages.plan().map_err(|e| e.to_string())?;
    let desired = forge_apply::desired::tool_configs(plan, rule, &forge_apply::Actual::new(o.bases.clone()))
        .map_err(|e| e.to_string())?;
    let mut written: Files = desired
        .files
        .into_iter()
        .filter(|f| f.audience == Audience::Shared)
        .map(|f| (f.path.rel().to_owned(), f.content))
        .collect();
    for i in desired.includes {
        if let IncludeEdit::Edited(t) | IncludeEdit::Created(t) = i.edit {
            written.insert(i.file.rel().to_owned(), t);
        }
    }
    write_files(o.base(), &written).map_err(|e| e.to_string())?;
    Ok(written)
}

impl RuleCases<'_> {
    /// The socket of the type service of the cases' repository, once a case of it asked the service.
    pub(super) fn types_socket(&self, shared: &Shared) -> Option<PathBuf> {
        shared.socket.clone().filter(|_| !shared.typed.is_empty())
    }

    /// Waits until the repository's type service loads no project, at most [`TYPES_LOADED_WAIT`].
    fn wait_loaded(&self, shared: &Shared) {
        let until = std::time::Instant::now() + TYPES_LOADED_WAIT;
        let Some(socket) = self.types_socket(shared) else { return };
        for unit in &shared.typed {
            let client = TypesClient::new(&socket, unit, WAITS);
            while std::time::Instant::now() < until && client.ping().is_ok_and(|status| !status.loading.is_empty()) {
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    }

    /// The case's head committed, its `forge.yaml` kept with the rule's packs and decision added; then its change
    /// written over it and the environments linked. The head and the change.
    fn commit_head(
        &self,
        git: &GitRepo,
        case: &Prepared<'_>,
        repository: &Repository,
    ) -> Result<(Files, Files), String> {
        let io = |e: std::io::Error| e.to_string();
        let dir = repository.root.as_path();
        let mut files = case.files.clone();
        // The case's own `forge.yaml` (its files over its head) is kept, with the rule's packs and decision added.
        let own = files.remove(PROJECT_FILE).or_else(|| case.head.get(PROJECT_FILE).cloned());
        let mut committed = case.head.clone();
        committed.insert(PROJECT_FILE.to_owned(), case_config(case.rule, own.as_deref())?);
        let mut next = committed.clone();
        next.extend(files.iter().map(|(k, v)| (k.clone(), v.clone())));
        self.clear(repository, case, &next).map_err(io)?;
        write_files(dir, &committed).map_err(io)?;
        mark_executable(dir, &committed, &case.executable.head).map_err(io)?;
        git.run(&["add", "-A"]).map_err(|e| e.to_string())?;
        // A file the case adds that the previous case left in place (same text, kept for the type services) is
        // the change's, never the head's.
        let added: Vec<&str> = files.keys().filter(|p| !committed.contains_key(*p)).map(String::as_str).collect();
        if !added.is_empty() {
            let unstage = ["rm", "-q", "--cached", "--ignore-unmatch", "--"];
            git.run(&[&unstage[..], &added[..]].concat()).map_err(|e| e.to_string())?;
        }
        commit(git, false)?;
        write_files(dir, &files).map_err(io)?;
        mark_executable(dir, &files, &case.executable.files).map_err(io)?;
        link_environments(dir, &case.installed).map_err(io)?;
        Ok((committed, files))
    }

    /// The files this case wrote over the previous one's, told to the running type services: they re-read them
    /// (06.128).
    fn tell_changed(&self, shared: &mut Shared, now: Files) {
        let mut changed: Vec<String> =
            now.iter().filter(|(p, t)| shared.previous.get(*p) != Some(*t)).map(|(p, _)| p.clone()).collect();
        changed.extend(shared.previous.keys().filter(|p| !now.contains_key(*p)).cloned());
        shared.previous = now;
        if let Some(socket) = self.types_socket(shared) {
            let _ = TypesClient::new(&socket, "", WAITS).changed(&changed);
        }
    }

    /// A case judged as `forge check` judges a change (04.84): its head committed with Forge's tool configs, its
    /// change written over it, then a turn-end run of the rule alone, the turn opened at the head.
    pub(super) fn judge(&self, case: &Prepared<'_>, shared: &mut Shared) -> Result<(bool, String), String> {
        let repository = shared.repository.clone();
        let dir = repository.root.as_path();
        let err = |e: AppError| e.to_string();
        let git = self.ctx.world.git.repo(dir);
        if !shared.ready {
            git.run(&["init", "-q"]).map_err(|e| e.to_string())?;
            shared.ready = true;
        }
        let (committed, files) = self.commit_head(&git, case, &repository)?;
        let ctx = self.ctx;
        let open = || Project::case(ctx.world, ctx.registry, self.catalog, &repository);
        // 04.84: the tool configs `forge apply` writes, committed with the head. A tool is Forge's once its layer is
        // written (06.61), so the project judged is the one opened after them, as `forge check` opens it after apply.
        let applied = open();
        let configs = applied.with(|stages| {
            let o = Opened::of(ctx.world, PROJECT, *stages).map_err(err)?;
            tool_configs(&o, &case.rule.id)
        })?;
        let add: Vec<&str> = configs.keys().filter(|p| !files.contains_key(*p)).map(String::as_str).collect();
        if !add.is_empty() {
            git.run(&[&["add", "--"][..], &add[..]].concat()).map_err(|e| e.to_string())?;
            commit(&git, true)?;
        }
        let project = if configs.is_empty() { applied } else { open() };
        shared.socket = project.runtime(ctx.exe).types_socket();
        self.tell_changed(shared, committed.into_iter().chain(files).chain(configs).collect());
        let turn = TurnStart::at_head(&git).map_err(|e| e.to_string())?;
        let request = Request::TurnEnd { turn: Some(turn) };
        project.with(|stages| {
            let o = Opened::of(ctx.world, PROJECT, *stages).map_err(err)?;
            checking(ctx, &o, |c| self.run_case(c, case, shared, &request)).map_err(err)?
        })
    }

    /// The case's run: the type service started and the plan's type units loaded, as `forge check` does (06.126;
    /// kept for the next cases of this repository), then the rule alone run.
    fn run_case(
        &self,
        c: &Checker<'_, '_>,
        case: &Prepared<'_>,
        shared: &mut Shared,
        request: &Request,
    ) -> Result<(bool, String), String> {
        let rule = case.rule;
        if let Some((why, by_its_when)) = inactive(c.plan, &rule.id) {
            let passes = by_its_when && matches!(case.expect, Expect::NoMatch);
            return Ok((passes, format!("the rule is not active in the case's project: {why}")));
        }
        let typed = c.plan.type_units(|id| *id == rule.id);
        shared.typed.extend(typed.iter().cloned());
        // Known before it starts: an interrupt while it starts waits for it, then stops it.
        let sockets: Vec<PathBuf> = self.types_socket(shared).into_iter().collect();
        let started =
            self.started.starting(sockets, || c.ensure_types(None).0).ok_or_else(|| "interrupted".to_owned())?;
        let only = BTreeSet::from([rule.id.clone()]);
        let mut result = c.run(request, Some(&only));
        // A case is judged by its rule, never by how busy the machine is: a type service that could not answer
        // in time (its language's project still loading) is waited for, then the case runs again.
        let unanswered = |r: &RunResult| {
            r.rule_runs
                .iter()
                .any(|r| r.rule == rule.id && matches!(r.run, RuleRun::Skipped(Skip::NeedsTypeService(_))))
        };
        for _ in 0..2 {
            if !result.as_ref().is_ok_and(unanswered) {
                break;
            }
            self.wait_loaded(shared);
            result = c.run(request, Some(&only));
        }
        let mut result = result.map_err(|e| e.to_string())?;
        result.output.notes.splice(0..0, started);
        let dir = shared.repository.root.as_path();
        let judged = verdict(case, dir, &result);
        if !served(c, rule) || !judged.0 {
            return Ok(judged);
        }
        // 06.155: an operation a server serves finds what its command line finds; the case is run again with every
        // operation's command line, and both runs must find the same
        let unserved = c.run_unserved(request, Some(&only)).map_err(|e| e.to_string())?;
        let (by_server, by_command) = (found(case, dir, &result).0, found(case, dir, &unserved).0);
        if by_server == by_command {
            return Ok(judged);
        }
        let say = |f: &[String]| if f.is_empty() { "nothing".to_owned() } else { f.join("; ") };
        Ok((false, format!("its server found {}, its command line {}", say(&by_server), say(&by_command))))
    }
}

/// Whether one of the rule's enforcements calls an operation a server serves (06.155).
fn served(c: &Checker<'_, '_>, rule: &forge_project::packs::model::items::Rule) -> bool {
    let catalog = c.plan.facts().catalog();
    rule.enforce.iter().any(|e| e.served_tools(catalog).next().is_some())
}

/// The text of the rule's run when it was skipped: the note's own text (it says "skipped: …" or "not enforced: …"),
/// never the value's Debug form.
fn skipped(result: &RunResult, rule: &RuleId) -> Option<String> {
    result.rule_runs.iter().find_map(|r| match &r.run {
        RuleRun::Skipped(s) if &r.rule == rule => Some(s.note(rule).text),
        _ => None,
    })
}

/// What the rule found in the case, and how many of them are errors: its findings, and each of the case's files a
/// turn-end run's formatter or fixer rewrote (08.6), as a commit run's finding would say it (08.35).
fn found(case: &Prepared<'_>, dir: &Path, result: &RunResult) -> (Vec<String>, usize) {
    let mine = result.settlement.settled.iter().filter(|s| s.finding.rule == case.rule.id);
    let kept = mine.filter(|s| matches!(s.disposition, Disposition::Blocks | Disposition::Advice));
    let (mut found, mut errors) = (Vec::new(), 0);
    for s in kept {
        errors += usize::from(s.disposition == Disposition::Blocks);
        found.push(s.finding.person_text());
    }
    let rewritten = case.files.iter().filter(|(p, t)| {
        p.as_str() != PROJECT_FILE && std::fs::read(dir.join(p.as_str())).is_ok_and(|b| b != t.as_bytes())
    });
    for (p, _) in rewritten {
        found.push(format!("{p} This file is not as its formatter or fixer writes it"));
        errors += 1;
    }
    (found, errors)
}

/// Whether an action of the rule failed, its output standing for the findings nothing read of it (08.31, 08.46).
fn failed(result: &RunResult, rule: &RuleId) -> bool {
    result
        .rule_runs
        .iter()
        .filter(|r| &r.rule == rule)
        .any(|r| r.run.candidates().iter().any(|c| c.origin == Origin::Failure))
}

/// A case's verdict from its run (04.84): a `match` case passes when the rule reports a finding (advice counts) and
/// none of its actions failed, a `no_match` case when it reports no error, and no advice when the rule's severity is
/// advice; a case whose rule run is skipped fails, except a `fails` case, which passes when the rule's run says what
/// it `says`: its skip note, a note, or a finding (06.73, 08.47).
fn verdict(case: &Prepared<'_>, dir: &Path, result: &RunResult) -> (bool, String) {
    let notes: Vec<String> = result.output.notes.iter().map(ToString::to_string).collect();
    let notes = if notes.is_empty() { "none".to_owned() } else { notes.join("; ") };
    let skip = skipped(result, &case.rule.id);
    if case.expect == Expect::Fails {
        // an operation without findings fails as a finding holding its output (08.47)
        let found = found(case, dir, result).0.join("; ");
        let says = case.rule.tests.failing.get(case.index).map_or("", |(_, s)| s.as_str());
        let said = skip.iter().chain([&notes, &found]).any(|t| t.contains(says));
        let what = skip.map_or_else(|| format!("notes: {notes}"), |s| format!("{s}; notes: {notes}"));
        let what = if found.is_empty() { what } else { format!("{what}; found: {found}") };
        return (said, if said { what } else { format!("not said {says:?}; {what}") });
    }
    if let Some(skip) = skip {
        return (false, format!("{skip}; notes: {notes}"));
    }
    let (found, errors) = found(case, dir, result);
    match case.expect {
        Expect::Match if found.is_empty() => (false, format!("no finding; notes: {notes}")),
        Expect::Match if failed(result, &case.rule.id) => {
            (false, format!("it failed, which is no finding: {}", found.join("; ")))
        }
        Expect::Match => (true, found.join("; ")),
        Expect::NoMatch | Expect::Fails => {
            let none = if case.rule.severity == Severity::Error { errors == 0 } else { found.is_empty() };
            (none, if none { "nothing found".to_owned() } else { found.join("; ") })
        }
    }
}
