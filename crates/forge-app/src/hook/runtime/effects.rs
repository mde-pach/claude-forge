//! The effects decision code returns, performed against the session store, the state root and the services.

use std::io::Write as _;
use std::path::Path;
use std::time::Duration;

use forge_capabilities::CapabilityLog;
use forge_core::output::Note;

use super::{Live, types};
use crate::hook::decide::{Effect, ReviewChange};
use crate::hook::error::HookError;
use crate::hook::store::Awaiting;

/// Performs effects; the notes they make are returned for recording.
pub(crate) fn perform(live: &Live<'_>, effects: Vec<Effect>) -> Vec<Note> {
    let mut notes = Vec::new();
    for effect in effects {
        if let Err(e) = perform_one(live, effect, &mut notes) {
            notes.push(Note::new(forge_core::output::NoteKind::ForgeFailure, format!("The session store: {e}")));
        }
    }
    notes
}

fn append(path: &Path, lines: &[String]) -> Result<(), HookError> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| HookError::state(dir, e))?;
    }
    let mut f =
        std::fs::OpenOptions::new().create(true).append(true).open(path).map_err(|e| HookError::state(path, e))?;
    for l in lines {
        writeln!(f, "{l}").map_err(|e| HookError::state(path, e))?;
    }
    Ok(())
}

fn perform_one(live: &Live<'_>, effect: Effect, notes: &mut Vec<Note>) -> Result<(), HookError> {
    let scope = live.planning.scope;
    let world = live.planning.world;
    let store = &scope.store;
    let secs = live.now.as_secs();
    match effect {
        Effect::SetTurn(turn) => store.set_turn(&turn)?,
        Effect::Advice(ledger) => store.update_turn(|t| t.with_advice(&ledger))?,
        Effect::Catalogues(ids) => store.update_turn(|t| t.with_catalogues(&ids))?,
        Effect::DropBase(id) => {
            let _ = std::fs::remove_dir_all(store.bases_dir().join(id));
        }
        Effect::Told(memory) => store.set_told(&memory)?,
        Effect::NormsTold(told) => store.add_norms_told(&told)?,
        Effect::NotEnforced(told) => store.set_not_enforced(&told)?,
        Effect::Await(ecosystems) => {
            if let Some(file) = world.env.claude_env_file() {
                store.set_awaiting(&Awaiting { file, ecosystems })?;
            }
        }
        Effect::Activate(lines, ecosystems) => {
            let file = live.state.awaiting.file.clone();
            append(&file, &lines)?;
            store.set_awaiting(&Awaiting { file, ecosystems })?;
        }
        Effect::CapabilityLog(entries) => {
            if let Some(p) = &scope.project {
                CapabilityLog::new(&world.home, &p.repo).append(&entries).map_err(|e| {
                    HookError::state(world.home.capability_log(&p.repo), std::io::Error::other(e.to_string()))
                })?;
            }
        }
        Effect::Note(n) => notes.push(n),
        Effect::Behaviour { agent, policy, state } => store.set_behaviour(&agent, &policy, &state)?,
        Effect::Review(change) => store.update_reviews(|reviews| match change {
            ReviewChange::Add(r) => {
                if !reviews.iter().any(|x| x.key == r.key) {
                    reviews.push(r);
                }
            }
            ReviewChange::Set(r) => match reviews.iter_mut().find(|x| x.key == r.key) {
                Some(x) => *x = r,
                None => reviews.push(r),
            },
            ReviewChange::Remove(k) => reviews.retain(|x| x.key != k),
        })?,
        Effect::Verdict(key, verdict) => store.add_verdict(&key, &verdict)?,
        Effect::LogVerdict(line) => {
            append(&world.home.verdicts_log(scope.project.as_ref().map(|p| &p.repo)), &[line])?;
        }
        Effect::Reviewer(id) => store.add_reviewer(&id)?,
        Effect::Hold(id, held) => store.hold(&id, &held, secs.saturating_sub(live.budgets.held_sweep.as_secs()))?,
        Effect::Release(ids) => store.release(&ids)?,
        Effect::Bash(id, snap) => store.set_bash(&id, &snap)?,
        Effect::DropBash(id) => store.drop_bash(&id),
        Effect::BashChanged(id, files) => store.bash_changed(&id, &files)?,
        Effect::Approve { path, tests } => store.update_turn(|t| t.with_approved(&path, &tests))?,
        Effect::Mirror(path) => store.mirror(&path, live.budgets.copy_bytes)?,
        Effect::ClearMirror => store.clear_mirror()?,
        Effect::Export(lines) => {
            if let Some(file) = world.env.claude_env_file() {
                append(&file, &lines)?;
            }
        }
        Effect::Types(t) => types::tell(live, &t, notes),
        Effect::Sweep => sweep(live),
        Effect::ClearBash => {
            let _ = std::fs::remove_dir_all(store.bash_dir());
        }
    }
    Ok(())
}

fn modified(path: &Path) -> Option<Duration> {
    std::fs::symlink_metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
}

fn older_than(path: &Path, age: Duration, now: Duration) -> bool {
    modified(path).is_some_and(|t| now.saturating_sub(t) > age)
}

/// When a session store was last touched: the newest of its directory and its entries, the lock file or not.
fn last_touched(store: &Path) -> Option<Duration> {
    let entries = std::fs::read_dir(store).into_iter().flatten().flatten().filter_map(|e| modified(&e.path()));
    modified(store).into_iter().chain(entries).max()
}

/// The SessionStart sweep (09.31): other sessions' stores and old Bash snapshots.
fn sweep(live: &Live<'_>) {
    let store = &live.planning.scope.store;
    if let Some(parent) = store.dir().parent()
        && let Ok(rd) = std::fs::read_dir(parent)
    {
        for e in rd.flatten() {
            let p = e.path();
            if p != store.dir()
                && p.is_dir()
                && last_touched(&p).is_some_and(|t| live.now.saturating_sub(t) > live.budgets.session_sweep)
            {
                let _ = std::fs::remove_dir_all(&p);
            }
        }
    }
    if let Ok(rd) = std::fs::read_dir(store.bash_dir()) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() && older_than(&p, live.budgets.bash_sweep, live.now) {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
}
