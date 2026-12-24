//! `forge apply` (chapter 10, 05.66–05.90, 07.25–07.28, 12.40): decisions asked, the change set written with
//! consent, setups proposed in rounds, the plan's tools provisioned, the notes printed.

mod ask;
mod round;
mod tour;

use std::path::Path;

use forge_apply::ChangeSet;
use forge_core::PROGRAM;
use forge_core::fs::{Mode, write_within};
use forge_core::output::{Note, NoteKind};

use self::ask::{claude_code_refusal, review_new_rules, selector_consent};
use self::round::round;
use crate::analysis::{Analysis, analyse};
use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::forge_yaml::{Entry, forget, record};
use crate::hook::NoteStore;
use crate::port::{Terminal, Tour};
use crate::project::{Target, opened, places, project};
use crate::writing::{cancelled, settle_stopped};
use forge_core::ids::ToolId;
use forge_core::relpath::{relative_to, seen_from};
use forge_core::world::home::physically;
use forge_project::ProjectServer;
use forge_project::model::Audience;
use forge_project::{PERSONAL_FILE, PROJECT_FILE};

/// At most this many plan-write-setup rounds in one apply (05.80).
const ROUNDS: usize = 3;

/// What `forge apply` was asked (11's setup-command flags).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "one field per command-line flag (11 Formats)")]
pub struct ApplyFlags {
    /// The level.
    pub target: Target,
    /// `--dry-run`: print the change set, write nothing, ask nothing (10.58).
    pub dry_run: bool,
    /// `--yes`: confirm shared changes and accept proposed setups (not a hook manager's block).
    pub yes: bool,
    /// `--force`: overwrite drifted and not-Forge's files (10.6).
    pub force: bool,
    /// `--pre-commit`: consent to the commit check.
    pub pre_commit: bool,
    /// `--capability-selector` (with `--user`): consent to the selector without a terminal.
    pub capability_selector: bool,
    /// `--upgrade`: the installed Forge writes the lock whatever it pins (12.40).
    pub upgrade: bool,
}

impl ApplyFlags {
    fn asks(&self, ctx: &Context<'_>) -> bool {
        !self.dry_run && !self.yes && ctx.prompt.terminal() == Terminal::Attended
    }
}

/// `forge apply`: exit 0 when written or up to date; 1 on a stuck change, a refused consent, a failed write, or a
/// confirmation needed without a terminal (11.31).
pub fn apply(ctx: &Context<'_>, flags: ApplyFlags) -> Result<Exit, AppError> {
    claude_code_refusal(ctx)?;
    if flags.target == Target::User && !flags.dry_run {
        selector_consent(ctx, flags)?;
    }
    let bases = places(ctx.world, flags.target, &project(ctx, flags.target, crate::project::HOT_PATH)?)?;
    settle_stopped(ctx, &bases, flags.dry_run)?;
    // 10.79: at project level with a terminal, the questions are the tour's.
    let mut tour: Option<Box<dyn Tour + '_>> =
        (flags.target != Target::User && flags.asks(ctx)).then(|| ctx.prompt.tour());
    let mut totals = Totals::default();
    let ended = rounds(ctx, flags, &mut totals, &mut tour);
    // what was written is said, whatever stopped a later round (10.74)
    totals.say(ctx, flags, bases.base(), ended.as_ref().ok().copied());
    // 10.79: the tour ends; what was told meanwhile is printed now.
    drop(tour);
    ended.map(Ending::exit)
}

/// How the rounds of an apply ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ending {
    /// The person ended it.
    Cancelled(Exit),
    /// Nothing is left to do, or what is left was said.
    Through(Exit),
}

impl Ending {
    fn exit(self) -> Exit {
        match self {
            Ending::Cancelled(exit) | Ending::Through(exit) => exit,
        }
    }
}

/// Plans, asks and writes until a round leaves nothing to plan again (05.80).
fn rounds(
    ctx: &Context<'_>,
    flags: ApplyFlags,
    totals: &mut Totals,
    tour: &mut Option<Box<dyn Tour + '_>>,
) -> Result<Ending, AppError> {
    let mut rules_asked = false;
    for _ in 0..ROUNDS {
        let (round, root) = opened(ctx, (flags.target, crate::project::WAITED), |o| {
            o.stages.project().refuse_unknown_ids()?;
            let round = analyse(ctx, o, |a| {
                let recorded = a.prepared.changes.record_before().meta.as_ref().map(|m| &m.rules);
                if !rules_asked && flags.target != Target::User && !flags.dry_run {
                    rules_asked = true;
                    match tour.as_deref_mut() {
                        Some(t) => {
                            if let Some(stage) = tour::rules_stage(a.plan, a.decisions, recorded) {
                                let Some(answered) = t.rules(stage) else {
                                    return Ok(Round::Cancelled);
                                };
                                let decided = tour::answers(&answered, a.decisions, a.plan.facts().catalog());
                                if !decided.entries.is_empty() {
                                    return Ok(Round::Decided(decided));
                                }
                            }
                        }
                        None => review_new_rules(ctx, a.plan, recorded),
                    }
                }
                round(ctx, flags, a, (totals, tour.as_deref_mut()))
            })?;
            Ok((round, o.root().map(Path::to_path_buf)))
        })?;
        let root = root.as_deref();
        match round {
            Round::Cancelled => return Ok(Ending::Cancelled(cancelled(ctx))),
            Round::Decided(decided) => record_answers(ctx, root, &decided, totals)?,
            Round::Ended { exit, declined } => {
                record_decisions(ctx, root, &declined, totals)?;
                return Ok(Ending::Through(exit));
            }
            Round::Again { declined } => {
                record_decisions(ctx, root, &declined, totals)?;
            }
        }
    }
    Ok(Ending::Through(Exit::Done))
}

/// What every round of one apply wrote, said once at its end (10.74), and what the tour answered (10.83).
#[derive(Debug, Default)]
struct Totals {
    written: usize,
    /// The project's files this apply wrote, edited or deleted, the machine's and this person's aside (10.74).
    to_commit: Vec<String>,
    /// Each setup the tour answered, by id: accepted or not.
    setup_answers: std::collections::BTreeMap<String, bool>,
    /// Each proposal the tour answered (the commit check, an include): accepted or not.
    proposal_answers: std::collections::BTreeMap<forge_apply::Proposal, bool>,
    /// Active rules not enforced here, as the last round planned them (10.76).
    not_enforced: usize,
    /// What a round left to the person, said once however many rounds find it (05.80).
    told: std::collections::BTreeSet<String>,
    /// The proposals accepted, as they are shown: one found open again as it was changed nothing (05.80).
    accepted: std::collections::BTreeSet<String>,
}

impl Totals {
    /// Tells the person `line` unless an earlier round did.
    fn tell_once(&mut self, ctx: &Context<'_>, line: String) {
        if !self.told.contains(&line) {
            ctx.out.tell(&line);
            self.told.insert(line);
        }
    }

    /// 10.74, or that nothing was to write; `ended`: how the rounds ended, `None` on an error.
    fn say(self, ctx: &Context<'_>, flags: ApplyFlags, base: &Path, ended: Option<Ending>) {
        let to_commit = as_git_names(ctx, base, &self.to_commit);
        if self.written == 0 && to_commit.is_empty() {
            if ended == Some(Ending::Through(Exit::Done)) && !flags.dry_run {
                ctx.out.tell("up to date");
            }
            return;
        }
        let mut summary = format!("applied {} change(s)", self.written);
        if !to_commit.is_empty() {
            summary.push_str(&format!("; to commit: {}", to_commit.join(", ")));
        }
        ctx.out.tell(&summary);
        // 10.76: at a terminal, what comes next.
        if flags.asks(ctx) {
            let mut next = "next: sessions started from now on use these rules".to_owned();
            if self.not_enforced > 0 {
                next.push_str(&format!("; {} are not enforced here ({PROGRAM} status says why)", self.not_enforced));
            }
            ctx.out.tell(&next);
        }
    }
}

/// What one round ended with.
enum Round {
    /// The person ended apply in the tour (10.79).
    Cancelled,
    /// The person decided: record and plan again (07.26).
    Decided(Decided),
    /// Done; with the setups declined.
    Ended { exit: Exit, declined: Vec<Entry> },
    /// A setup was accepted: plan again (05.80).
    Again { declined: Vec<Entry> },
}

/// What the Rules stage decided.
struct Decided {
    /// The project's entries.
    entries: Vec<Entry>,
    /// This person's own.
    personal: Vec<Entry>,
    /// The ids turned off whose entry in this person's own file goes: taken, they would still bind them (07.21).
    untaken: Vec<String>,
}

/// The files at `paths` (from the project's root) git takes into a commit, each once, in order: where links lead them,
/// as git knows no path through one, named from the project's root (10.74).
fn as_git_names(ctx: &Context<'_>, project: &Path, paths: &[String]) -> Vec<String> {
    let git = &ctx.world.git;
    let Ok(top) = git.toplevel(project) else { return Vec::new() };
    let (top, project) = (physically(&top), physically(project));
    let from_top = |path: &String| relative_to(&top, &physically(&project.join(path)));
    let mut real: Vec<String> = paths.iter().filter_map(from_top).collect();
    real.sort();
    real.dedup();
    let at = relative_to(&top, &project).unwrap_or_default();
    git.repo(&top).not_ignored(real).iter().map(|path| seen_from(&at, path)).collect()
}

/// Records what the Rules stage decided, in forge.yaml and in this person's own file, or in neither: a person asked who
/// a rule binds gets the whole answer (07.27).
fn record_answers(
    ctx: &Context<'_>,
    root: Option<&Path>,
    decided: &Decided,
    totals: &mut Totals,
) -> Result<(), AppError> {
    let Some(root) = root else { return Ok(()) };
    let read = |file: &str| forge_core::fs::read_optional_text(&root.join(file));
    let project = record(read(PROJECT_FILE)?.as_deref(), &decided.entries);
    let own = read(PERSONAL_FILE)?;
    let personal = record(own.as_deref(), &decided.personal)
        .and_then(|text| decided.untaken.iter().try_fold(text, |text, id| forget(&text, id)));
    let Some((project, personal)) = project.zip(personal) else {
        by_hand(ctx, PROJECT_FILE, decided.entries.iter().map(Entry::line));
        let untaken = decided.untaken.iter().map(|id| format!("{id} (take it out)"));
        by_hand(ctx, PERSONAL_FILE, decided.personal.iter().map(Entry::line).chain(untaken));
        return Ok(());
    };
    write_within(root, &root.join(PROJECT_FILE), project.as_bytes(), Mode::Keep)?;
    totals.to_commit.push(PROJECT_FILE.to_owned());
    if !decided.personal.is_empty() || !decided.untaken.is_empty() {
        write_within(root, &root.join(PERSONAL_FILE), personal.as_bytes(), Mode::Keep)?;
    }
    Ok(())
}

/// Says the decisions Forge does not write in `file` (07.27).
fn by_hand(ctx: &Context<'_>, file: &str, lines: impl Iterator<Item = String>) {
    let mut lines = lines.peekable();
    if lines.peek().is_some() {
        ctx.out.tell(&format!("the decisions cannot be edited in place; add these entries to {file} by hand:"));
    }
    for line in lines {
        ctx.out.tell(&format!("  {line}"));
    }
}

/// Records the project's decisions, in forge.yaml, which is then to commit (10.74).
fn record_decisions(
    ctx: &Context<'_>,
    root: Option<&Path>,
    entries: &[Entry],
    totals: &mut Totals,
) -> Result<(), AppError> {
    let Some(root) = root.filter(|_| !entries.is_empty()) else { return Ok(()) };
    let path = root.join(PROJECT_FILE);
    match record(forge_core::fs::read_optional_text(&path)?.as_deref(), entries) {
        Some(text) => {
            write_within(root, &path, text.as_bytes(), Mode::Keep)?;
            totals.to_commit.push(PROJECT_FILE.to_owned());
        }
        None => by_hand(ctx, PROJECT_FILE, entries.iter().map(Entry::line)),
    }
    Ok(())
}

/// The drift a write leaves (entries the person overrode, blocks without markers): said, never written (10.11,
/// 10.49).
fn say_drift(ctx: &Context<'_>, cs: &ChangeSet, totals: &mut Totals) {
    for d in cs.drift() {
        totals.tell_once(ctx, d.to_string());
    }
}

/// 06.98, 06.99: installs the pins of the tools the rules in effect run and of those the MCP servers run on.
fn provision(ctx: &Context<'_>, a: &Analysis<'_, '_, '_>, tour: Option<&mut (dyn Tour + '_)>) {
    if a.tools.downloads() == forge_check::Downloads::Forbidden {
        ctx.out.note(&Note::new(
            NoteKind::Machine,
            "Forge's tools were not installed: downloads are turned off (FORGE_NO_DOWNLOAD)",
        ));
        return;
    }
    let by_rules = a.plan.tools_run(|binds| binds != Audience::Nobody);
    let run_by_servers: Vec<ToolId> = a.servers.iter().flat_map(ProjectServer::runs_on).collect();
    let tools: Vec<_> = by_rules.iter().chain(&run_by_servers).collect();
    let provisioner = a.tools.provisioner();
    // 10.84: the tour shows each pinned tool as it is looked for and installed.
    let pinned = provisioner.pinned(tools.iter().copied());
    let mut tour = tour.filter(|_| !pinned.is_empty());
    if let Some(t) = tour.as_deref_mut() {
        t.tools(&pinned.iter().map(|t| t.to_string()).collect::<Vec<_>>());
    }
    let report = provisioner.ensure_all(tools, &mut |tool, now| {
        if let (Some(t), Some(i)) = (tour.as_deref_mut(), pinned.iter().position(|p| *p == tool)) {
            t.tool(i, now);
        }
    });
    if let Some(line) = report.installed_line() {
        ctx.out.tell(&line);
    }
    for (tool, e) in &report.failures {
        ctx.out.note(&e.note(tool));
    }
}

/// The notes of this apply: those hooks recorded (taken, 11.9), the desired state's warnings, the setups'.
fn print_notes(ctx: &Context<'_>, a: &Analysis<'_, '_, '_>) {
    for n in NoteStore::of(&ctx.world.home, a.opened.repo()).taken() {
        ctx.out.note(&n);
    }
    for w in a.prepared.built.warnings.iter().chain(&a.setup_notes) {
        ctx.out.note(&Note::new(NoteKind::Config, w.clone()));
    }
    for n in crate::pipeline::env_notes(ctx.world).chain(crate::pipeline::os_notes(a.plan)) {
        ctx.out.note(&n);
    }
}
