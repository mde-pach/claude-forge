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
use crate::port::{Decision, Terminal, Tour};
use crate::project::{Target, opened};
use crate::writing::cancelled;
use forge_core::ids::{SetupId, ToolId};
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
    // 10.79: at project level with a terminal, the questions are the tour's.
    let mut tour: Option<Box<dyn Tour + '_>> =
        (flags.target != Target::User && flags.asks(ctx)).then(|| ctx.prompt.tour());
    let mut rules_asked = false;
    let mut first = true;
    let mut exit = Exit::Done;
    let mut totals = Totals::default();
    let mut project = None;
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
                                let decided = tour::answers(&answered, a.decisions);
                                if !decided.entries.is_empty() {
                                    return Ok(Round::Decided(decided));
                                }
                            }
                        }
                        None => review_new_rules(ctx, a.plan, recorded),
                    }
                }
                round(ctx, flags, a, first, (&mut totals, tour.as_deref_mut()))
            })?;
            Ok((round, o.root().map(Path::to_path_buf)))
        })?;
        project = root;
        let root = project.as_deref();
        first = false;
        match round {
            Round::Cancelled => {
                exit = cancelled(ctx);
                break;
            }
            Round::Decided(Decided { entries, untaken }) => {
                record_decisions(ctx, root, &entries, &mut totals)?;
                untake(ctx, root, &untaken)?;
            }
            Round::Ended { exit: e, declined } => {
                record_decisions(ctx, root, &declined, &mut totals)?;
                exit = e;
                break;
            }
            Round::Again { declined } => {
                record_decisions(ctx, root, &declined, &mut totals)?;
            }
        }
    }
    totals.say(ctx, flags, project.as_deref());
    // 10.79: the tour ends; what was told meanwhile is printed now.
    drop(tour);
    Ok(exit)
}

/// What every round of one apply wrote, said once at its end (10.74), and the setups the tour answered (10.83).
#[derive(Debug, Default)]
struct Totals {
    written: usize,
    /// The project's files this apply wrote, edited or deleted, the machine's and this person's aside (10.74).
    to_commit: Vec<String>,
    /// Each setup the tour answered, by id: accepted or not.
    setup_answers: std::collections::BTreeMap<String, bool>,
    /// Active rules not enforced here, as the last round planned them (10.76).
    not_enforced: usize,
    /// What a round left to the person, said once however many rounds find it (05.80).
    told: std::collections::BTreeSet<String>,
}

impl Totals {
    fn say(mut self, ctx: &Context<'_>, flags: ApplyFlags, project: Option<&Path>) {
        self.to_commit.sort();
        self.to_commit.dedup();
        if let Some(root) = project.filter(|_| !self.to_commit.is_empty()) {
            self.to_commit = ctx.world.git.repo(root).not_ignored(self.to_commit);
        }
        if self.written == 0 && self.to_commit.is_empty() {
            return;
        }
        let mut summary = format!("applied {} change(s)", self.written);
        if !self.to_commit.is_empty() {
            summary.push_str(&format!("; to commit: {}", self.to_commit.join(", ")));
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
    Ended { exit: Exit, declined: Vec<DecidedEntry> },
    /// A setup was accepted: plan again (05.80).
    Again { declined: Vec<DecidedEntry> },
}

/// What the Rules stage decided.
struct Decided {
    /// The entries to record.
    entries: Vec<DecidedEntry>,
    /// The ids turned off that this person's own file takes: taken, they would still bind this person (07.21).
    untaken: Vec<String>,
}

/// An entry and the file it goes to.
#[derive(Debug, Clone)]
struct DecidedEntry {
    entry: Entry,
    personal_too: bool,
}

impl DecidedEntry {
    /// A setup declined for `reason` (05.77).
    fn declined(setup: &SetupId, reason: String) -> DecidedEntry {
        DecidedEntry { entry: Entry { id: setup.to_string(), says: Decision::Off(reason) }, personal_too: false }
    }
}

/// Records the entries in forge.yaml, and those of each person in the personal file too; a file whose decisions are
/// a flow mapping gets the lines to add by hand.
fn record_decisions(
    ctx: &Context<'_>,
    root: Option<&Path>,
    entries: &[DecidedEntry],
    totals: &mut Totals,
) -> Result<(), AppError> {
    let Some(root) = root else {
        return Ok(());
    };
    for (file, personal) in [(PROJECT_FILE, false), (PERSONAL_FILE, true)] {
        let chosen: Vec<Entry> =
            entries.iter().filter(|e| !personal || e.personal_too).map(|e| e.entry.clone()).collect();
        if chosen.is_empty() {
            continue;
        }
        let path = root.join(file);
        let before = forge_core::fs::read_optional_text(&path)?;
        match record(before.as_deref(), &chosen) {
            Ok(text) => {
                write_within(root, &path, text.as_bytes(), Mode::Keep)?;
                if !personal {
                    totals.to_commit.push(file.to_owned());
                }
            }
            Err(lines) => {
                ctx.out.tell(&format!("{file}'s decisions are a flow mapping; add these entries to it:"));
                for l in lines {
                    ctx.out.tell(&format!("  {l}"));
                }
            }
        }
    }
    Ok(())
}

/// Takes `ids`, answered off, out of what this person takes (10.82); one the file's flow mapping holds is said, for the
/// person to take out.
fn untake(ctx: &Context<'_>, root: Option<&Path>, ids: &[String]) -> Result<(), AppError> {
    let Some(root) = root.filter(|_| !ids.is_empty()) else { return Ok(()) };
    let path = root.join(PERSONAL_FILE);
    let mut text = forge_core::fs::read_optional_text(&path)?.unwrap_or_default();
    for id in ids {
        match forget(&text, id) {
            Some(without) => text = without,
            None => ctx.out.tell(&format!(
                "{PERSONAL_FILE}'s decisions are a flow mapping; take {id} out of it: it still binds you"
            )),
        }
    }
    Ok(write_within(root, &path, text.as_bytes(), Mode::Keep)?)
}

/// The drift a write leaves (entries the person overrode, blocks without markers): said, never written (10.11,
/// 10.49).
fn say_drift(ctx: &Context<'_>, cs: &ChangeSet) {
    for d in cs.drift() {
        ctx.out.tell(&d.to_string());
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
    for n in NoteStore::of(&ctx.world.home, Some(&a.opened.repo)).taken() {
        ctx.out.note(&n);
    }
    for w in a.prepared.built.warnings.iter().chain(&a.setup_notes) {
        ctx.out.note(&Note::new(NoteKind::Config, w.clone()));
    }
    for n in crate::pipeline::env_notes(ctx.world).chain(crate::pipeline::os_notes(a.plan)) {
        ctx.out.note(&n);
    }
}
