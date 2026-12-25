//! `forge apply` (chapter 10, 05.66–05.90, 07.25–07.28, 12.40): decisions asked, the change set written with
//! consent, setups proposed in rounds, the plan's tools provisioned, the notes printed.

mod ask;
mod round;
mod totals;
mod tour;

use std::path::Path;

use forge_apply::{Bases, Stale};
use forge_core::fs::{Mode, write_within};
use forge_core::output::{Note, NoteKind};

use self::ask::{claude_code_refusal, review_new_rules, selector_consent};
use self::round::round;
use self::totals::Totals;
use crate::analysis::{Analysis, analyse};
use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::forge_yaml::{Entry, forget, record};
use crate::hook::NoteStore;
use crate::port::{Terminal, Tour};
use crate::project::{Target, opened, places, project};
use crate::writing::{PLANS, cancelled, settle_stopped};
use forge_core::ids::ToolId;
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

/// `forge apply`: exit 0 when written or up to date; 1 on a stuck change, a refused consent, a failed write or setup, or
/// a confirmation needed without a terminal (11.31).
pub fn apply(ctx: &Context<'_>, flags: ApplyFlags) -> Result<Exit, AppError> {
    claude_code_refusal(ctx)?;
    if flags.target == Target::User && !flags.dry_run {
        selector_consent(ctx, flags)?;
    }
    let bases = places(ctx.world, flags.target, &project(ctx, flags.target, crate::project::HOT_PATH)?)?;
    // 10.79: at project level with a terminal, the questions are the tour's.
    let mut tour: Option<Box<dyn Tour + '_>> =
        (flags.target != Target::User && flags.asks(ctx)).then(|| ctx.prompt.tour());
    let mut totals = Totals::default();
    let ended = rounds(ctx, flags, &bases, &mut totals, &mut tour);
    // what was written is said, whatever stopped a later round (10.74)
    totals.say(ctx, flags, bases.base(), ended.as_ref().ok().copied());
    // 10.79: the tour ends; what was told meanwhile is printed now.
    drop(tour);
    ended.map(|ended| totals.exit(ended))
}

/// How the rounds of an apply ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ending {
    /// Before their end, for what was said: the person's no, a stuck change, a write that failed.
    Stopped,
    /// Nothing is left to do, or what is left was said.
    Through,
}

/// What one round ended with.
enum Round {
    /// The person decided: record and plan again (07.26).
    Decided(Decided),
    /// The rounds end.
    Ended(Ending),
    /// What it was planned on changed before it could write: plan again (10.95).
    Stale(Stale),
    /// Something was written that changes the plan: plan again (05.80).
    Again,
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

/// Plans, asks and writes until a round leaves nothing to plan again: at most [`ROUNDS`] that wrote (05.80), and
/// [`PLANS`] in a row that could not (10.95).
fn rounds(
    ctx: &Context<'_>,
    flags: ApplyFlags,
    bases: &Bases,
    totals: &mut Totals,
    tour: &mut Option<Box<dyn Tour + '_>>,
) -> Result<Ending, AppError> {
    let mut rules_asked = flags.target == Target::User || flags.dry_run;
    let (mut written, mut stale) = (0, 0);
    while written < ROUNDS {
        if let Some(settled) = settle_stopped(ctx, bases, flags.dry_run)? {
            totals.made(&settled.made, bases);
        }
        let mut root = None;
        let round = opened(ctx, (flags.target, crate::project::WAITED), |o| {
            o.stages.project().refuse_unknown_ids()?;
            root = o.root().map(Path::to_path_buf);
            analyse(ctx, o, |a| {
                if !std::mem::replace(&mut rules_asked, true)
                    && let Some(round) = review_rules(ctx, &a, tour, totals)
                {
                    return Ok(round);
                }
                round(ctx, flags, a, (totals, tour.as_deref_mut()))
            })
        });
        // 05.77: a no is recorded whatever way the round ended
        let declined = totals.newly_declined();
        record_decisions(ctx, root.as_deref(), &declined, totals)?;
        match round? {
            Round::Decided(decided) => record_answers(ctx, root.as_deref(), &decided, totals)?,
            Round::Ended(ending) => return Ok(ending),
            Round::Again => (written, stale) = (written + 1, 0),
            Round::Stale(changed) => {
                stale += 1;
                if stale == PLANS {
                    ctx.out.tell(&changed.to_string());
                    return Ok(Ending::Stopped);
                }
            }
        }
    }
    Ok(Ending::Through)
}

/// The Rules stage (10.80), or without the tour what is new since the last apply (10.77); how the round ends when it
/// ends there.
fn review_rules(
    ctx: &Context<'_>,
    a: &Analysis<'_, '_, '_>,
    tour: &mut Option<Box<dyn Tour + '_>>,
    totals: &Totals,
) -> Option<Round> {
    let recorded = a.prepared.changes.record_before().meta.as_ref().map(|m| &m.rules);
    let Some(t) = tour else {
        review_new_rules(ctx, a.plan, recorded);
        return None;
    };
    let stage = tour::rules_stage(a.plan, a.decisions, recorded)?;
    let Some(answered) = t.rules(stage) else {
        cancelled(ctx, totals.wrote());
        return Some(Round::Ended(Ending::Stopped));
    };
    let decided = tour::answers(&answered, a.decisions, a.plan.facts().catalog());
    (!decided.entries.is_empty()).then_some(Round::Decided(decided))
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
    let catalog = a.plan.facts().catalog();
    let run_by_servers: Vec<ToolId> = a.servers.iter().flat_map(|s| s.runs_on(catalog)).collect();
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
