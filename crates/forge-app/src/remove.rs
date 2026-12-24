//! `forge remove` (10.57–10.68): the change set of the empty desired state, read from the record and the disk
//! alone, never the packs. A machine-wide file (the reviewer) stays while another record lists it.

use std::collections::BTreeSet;
use std::path::PathBuf;

use forge_apply::desired::REVIEWER_FILE;
use forge_apply::journal::Stopped;
use forge_apply::{Actual, ArtifactPath, Bases, Desired, Kept, Record, Stale, diff};
use forge_core::output::{Note, NoteKind};
use forge_core::world::World;
use forge_project::packs::model::items::Level;
use forge_tools::format::Unformatted;

use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::project::{Target, claude_dir, places, project};
use crate::writing::{
    Confirmed, Outcome, PLANS, cancelled, confirm, diffs, notice_lines, settle_stopped, write_changes,
};

/// What `forge remove` was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "one field per command-line flag (11 Formats)")]
pub struct RemoveFlags {
    /// The level.
    pub target: Target,
    /// `--dry-run`: print the change set, write nothing (10.59).
    pub dry_run: bool,
    /// `--yes`: confirm shared changes.
    pub yes: bool,
    /// `--force`: delete modified owned files (10.64).
    pub force: bool,
}

/// Whether another record of this machine, the user record or another repository's machine record, lists the reviewer
/// (10.39). One that cannot be read may: it counts, and is named.
fn reviewer_is_used(ctx: &Context<'_>, bases: &Bases) -> Result<bool, AppError> {
    let world: &World = ctx.world;
    let claude = claude_dir(world)?;
    let user = Bases::user(claude.clone(), &world.home);
    let repos = world.home.repos();
    // a machine record names the project's files from a root it does not say: none of them is the reviewer
    let others = repos.iter().map(|repo| Bases::project(PathBuf::from("/"), claude.clone(), &world.home, repo));
    let mut used = false;
    for other in others.chain((bases.level() == Level::Project).then_some(user)) {
        if other.machine_record().is_some() && other.machine_record() == bases.machine_record() {
            continue;
        }
        match Record::on_machine(&other) {
            Ok(items) => {
                let reviewer = claude.join(REVIEWER_FILE);
                used |= items.iter().any(|r| other.abs(r.path()) == reviewer);
            }
            Err(e) => {
                used = true;
                ctx.out.note(&Note::new(NoteKind::Machine, format!("{REVIEWER_FILE} is left in place: {e}")));
            }
        }
    }
    Ok(used)
}

/// What the plans of one remove came to so far.
#[derive(Default)]
struct Removal {
    /// The files confirmed (10.65).
    confirmed: BTreeSet<ArtifactPath>,
    /// The changes made.
    made: usize,
    /// Whether an earlier plan of this command, or the remove it settled, found something to remove.
    begun: bool,
}

/// How one plan of a remove ended.
enum Ended {
    /// With this.
    Exit(Exit),
    /// Nothing is left of Forge's here.
    Through(Exit),
    /// What it was planned on changed (10.95).
    Stale(Stale),
}

/// `forge remove`: takes out exactly what the records hold (10.60). Exit 1 with no record at all (10.66), on a stuck
/// change without `--force`, without consent, on a failed write, or when a block is left in place (10.64).
pub fn remove(ctx: &Context<'_>, flags: RemoveFlags) -> Result<Exit, AppError> {
    let bases = places(ctx.world, flags.target, &project(ctx, flags.target, crate::project::HOT_PATH)?)?;
    let mut so_far = Removal::default();
    let mut plans = 1;
    let ended = loop {
        match plan(ctx, flags, &bases, &mut so_far) {
            Ok(Ended::Stale(_)) if plans < PLANS => plans += 1,
            Ok(Ended::Stale(stale)) => {
                ctx.out.tell(&stale.to_string());
                break Ok(Ended::Exit(Exit::No));
            }
            ended => break ended,
        }
    };
    // what was removed is said, however it ended
    if so_far.made > 0 || matches!(ended, Ok(Ended::Through(_))) {
        ctx.out.tell(&format!("removed {} change(s)", so_far.made));
    }
    match ended? {
        Ended::Exit(exit) | Ended::Through(exit) => Ok(exit),
        Ended::Stale(_) => Ok(Exit::No),
    }
}

/// One plan of a remove, from what the records and the files hold now, and its write.
fn plan(ctx: &Context<'_>, flags: RemoveFlags, bases: &Bases, so_far: &mut Removal) -> Result<Ended, AppError> {
    if let Some(settled) = settle_stopped(ctx, bases, flags.dry_run)?
        && settled.stopped == Stopped::Remove
    {
        so_far.begun = true;
        so_far.made += settled.made.changes.len();
    }
    let record = Record::read(bases)?;
    if (record.shared, record.machine) == (Kept::Absent, Kept::Absent) {
        if so_far.begun {
            return Ok(Ended::Through(Exit::Done));
        }
        ctx.out.tell(&format!("no {}; nothing to remove", bases.shared_record().display()));
        return Ok(Ended::Exit(Exit::No));
    }
    let actual = Actual::new(bases.clone());
    let empty = Desired::empty(bases.level());
    let cs = diff(&empty, &actual, &record, &Unformatted).map_err(|e| AppError::Desired(e.to_string()))?;
    let reviewer = claude_dir(ctx.world)?.join(REVIEWER_FILE);
    let kept = cs.changes().iter().any(|c| bases.abs(&c.path) == reviewer) && reviewer_is_used(ctx, bases)?;
    let cs = cs.release(|c| kept && bases.abs(&c.path) == reviewer);
    if record.machine == Kept::Absent
        && !so_far.begun
        && let Some(machine) = bases.machine_record()
    {
        ctx.out.note(&Note::new(
            NoteKind::Machine,
            format!(
                "this machine has no record of what forge added here; the files {} would list are left as they are",
                machine.display()
            ),
        ));
    }
    if flags.dry_run {
        ctx.out.print(&diffs(&cs))?;
        return Ok(Ended::Exit(Exit::Done));
    }
    so_far.begun = true;
    match confirm(ctx, &cs, &mut so_far.confirmed, flags.yes, "Remove forge's entries from")? {
        Confirmed::Yes => {}
        Confirmed::No => {
            cancelled(ctx, so_far.made > 0);
            return Ok(Ended::Exit(Exit::No));
        }
        Confirmed::Unasked => return Ok(Ended::Exit(Exit::No)),
    }
    let made = match write_changes(ctx, bases, &cs, flags.force)? {
        Outcome::Written(made) => made,
        Outcome::Unfinished(made) => {
            so_far.made += made.changes.len();
            return Ok(Ended::Exit(Exit::No));
        }
        Outcome::Stale(stale) => return Ok(Ended::Stale(stale)),
    };
    so_far.made += made.changes.len();
    for line in notice_lines(&cs) {
        ctx.out.tell(&line);
    }
    Ok(Ended::Through(Exit::no_when(cs.leaves_blocks())))
}
