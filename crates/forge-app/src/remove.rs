//! `forge remove` (10.57–10.68): the change set of the empty desired state, read from the record and the disk
//! alone, never the packs. The machine-wide reviewer stays while another record lists it (resolution 121).

use std::path::{Path, PathBuf};

use forge_apply::desired::REVIEWER_FILE;
use forge_apply::record::Recorded;
use forge_apply::{Actual, Bases, Change, ChangeSet, Desired, Record, Stores, diff};
use forge_core::world::World;
use forge_tools::format::Unformatted;

use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::project::{Target, claude_dir, places};
use crate::writing::{Outcome, confirm, diffs, notice_lines, write_changes};

/// What `forge remove` was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "one field per command-line flag (11 Formats)"
)]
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

/// Whether `record` lists the reviewer file at `path`.
fn lists(record: &Record, path: &Path, bases: &Bases) -> bool {
    record
        .items
        .iter()
        .any(|(_, r)| matches!(r, Recorded::File { .. }) && bases.abs(r.path()) == path)
}

/// The records of this machine other than `bases`' own: the user record, and every repository's machine record.
fn other_records(world: &World, bases: &Bases) -> Vec<(Record, Bases)> {
    let Ok(claude) = claude_dir(world) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut candidates: Vec<Bases> = Vec::new();
    candidates.push(Bases::user(claude.clone()));
    if let Ok(dirs) = std::fs::read_dir(world.home.state_root()) {
        for d in dirs.flatten() {
            let record = d.path().join("record.toml");
            if record.is_file() {
                candidates.push(Bases::project(PathBuf::from("/"), claude.clone(), record));
            }
        }
    }
    for b in candidates {
        let same = b.shared_record() == bases.shared_record()
            && b.machine_record() == bases.machine_record();
        let own_machine = b.level() == forge_packs::model::items::Level::Project
            && b.machine_record().is_some()
            && b.machine_record() == bases.machine_record();
        if same || own_machine {
            continue;
        }
        if let Ok((r, _)) = Record::read(&b) {
            out.push((r, b));
        }
    }
    out
}

/// Keeps the reviewer (`~/.claude/agents/quality-reviewer.md`) when another record lists it (121), released from
/// this record (152).
fn keep_shared_reviewer(world: &World, bases: &Bases, cs: ChangeSet) -> ChangeSet {
    let Ok(reviewer) = bases.claude_path(REVIEWER_FILE) else {
        return cs;
    };
    let path = bases.abs(&reviewer);
    let listed_elsewhere = other_records(world, bases)
        .iter()
        .any(|(r, b)| lists(r, &path, b));
    if !listed_elsewhere {
        return cs;
    }
    cs.release(|c: &Change| c.path == reviewer)
}

/// `forge remove`: takes out exactly what the record holds (10.60). Exit 1 with no shared record (10.66), on a stuck
/// change without `--force`, without consent, or when a block is left in place (10.64).
pub fn remove(ctx: &Context<'_>, flags: RemoveFlags) -> Result<Exit, AppError> {
    let world = ctx.world;
    let (bases, _repo) = places(world, flags.target)?;
    let (record, stores) = Record::read(&bases)?;
    if matches!(stores, Stores::None | Stores::Machine) {
        ctx.out.tell(&format!(
            "no {}; nothing to remove",
            bases.shared_record().display()
        ));
        return Ok(Exit::No);
    }
    let level = bases.level();
    let actual = Actual::new(bases.clone());
    let cs = diff(&Desired::empty(level), &actual, &record, &Unformatted)
        .map_err(|e| AppError::Desired(e.to_string()))?;
    let cs = keep_shared_reviewer(world, &bases, cs);
    if stores == Stores::Shared
        && let Some(machine) = bases.machine_record()
    {
        ctx.out.tell(&format!(
            "note: this machine has no record of what forge added here; the files {} would list are left as they are",
            machine.display()
        ));
    }
    if flags.dry_run {
        ctx.out.print(&diffs(&cs))?;
        return Ok(Exit::Done);
    }
    if let Some(exit) = confirm(ctx, &cs, flags.yes, "Remove forge's entries from")? {
        return Ok(exit);
    }
    let written = match write_changes(ctx, &bases, &cs, flags.force)? {
        Outcome::Written(w) => w,
        Outcome::Ended(exit) => return Ok(exit),
    };
    for line in notice_lines(&cs) {
        ctx.out.tell(&line);
    }
    ctx.out
        .tell(&format!("removed {} change(s)", written.changes));
    Ok(Exit::no_when(cs.leaves_blocks()))
}
