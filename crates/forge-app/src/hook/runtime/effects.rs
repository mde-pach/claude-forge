//! The effects decision code returns, performed against the session store, the state root and the services.

use std::path::{Path, PathBuf};
use std::time::Duration;

use forge_capabilities::CapabilityLog;
use forge_core::fs::modified;
use forge_core::output::Note;

use super::{Live, types};
use crate::hook::budgets;
use crate::hook::decide::{Effect, STORE};
use crate::hook::error::HookError;

/// Performs effects; the notes they make are returned for recording.
pub(crate) fn perform(live: &Live<'_>, effects: Vec<Effect>) -> Vec<Note> {
    let mut notes = Vec::new();
    for effect in effects {
        if let Err(e) = perform_one(live, effect, &mut notes) {
            notes.push(e.note(STORE));
        }
    }
    notes
}

fn perform_one(live: &Live<'_>, effect: Effect, notes: &mut Vec<Note>) -> Result<(), HookError> {
    let scope = live.scope;
    let world = live.world;
    let store = &scope.store;
    let secs = live.now.as_secs();
    match effect {
        Effect::SweepBases => store.sweep_bases()?,
        Effect::CapabilityLog(entries) => {
            if let Some(p) = &scope.project {
                CapabilityLog::new(&world.home, &p.repo).append(&entries)?;
            }
        }
        Effect::Note(n) => notes.push(n),
        Effect::Reviewer(agent, event) => {
            store.reviewer(&agent, event)?;
        }
        Effect::LogVerdict(line) => {
            forge_core::fs::append(&world.home.verdicts_log(scope.project.as_ref().map(|p| &p.repo)), &[line])?;
        }
        Effect::Hold(id, held) => store.hold(&id, &held, secs.saturating_sub(budgets::HELD_SWEEP.as_secs()))?,
        Effect::Bash(id, snap) => store.set_bash(&id, &snap)?,
        Effect::DropBash(id) => store.drop_bash(&id),
        Effect::BashChanged(id, files) => store.bash_changed(&id, &files)?,
        Effect::Compared(id, found) => store.turn(|t| t.compare(id, found))?,
        Effect::Approve(id) => store.turn(|t| t.approve(&id))?,
        Effect::Mirror(path) => store.mirror(&path, budgets::COPY_BYTES)?,
        Effect::ClearMirror => store.clear_mirror()?,
        Effect::Export(lines) => {
            if let Some(file) = world.env.claude_env_file() {
                forge_core::fs::append(&file, &lines)?;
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

fn older_than(path: &Path, age: Duration, now: Duration) -> bool {
    modified(path).is_some_and(|t| now.saturating_sub(t) > age)
}

/// Whether `path` and everything under it is older than `age`: whatever its depth, one thing written since keeps it.
fn untouched(path: &Path, age: Duration, now: Duration) -> bool {
    older_than(path, age, now)
        && (path.is_symlink() || !path.is_dir() || entries(path).iter().all(|e| untouched(e, age, now)))
}

/// The entries of `dir`; none when it cannot be read.
fn entries(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect()
}

/// The SessionStart sweep (09.31): old Bash snapshots, other sessions' stores, the scratch directories killed runs
/// left and the state of rules that are gone.
fn sweep(live: &Live<'_>) {
    let (home, repo) = (&live.world.home, live.scope.project.as_ref().map(|p| &p.repo));
    let store = &live.scope.store;
    let sessions = store.dir().parent().map(entries).unwrap_or_default();
    let left = sessions.into_iter().filter(|p| p != store.dir()).chain(entries(&home.runs_dir(repo)));
    for dir in left.chain(gone_rules(live, &home.rules_dir(repo))).filter(|p| p.is_dir()) {
        if untouched(&dir, budgets::SESSION_SWEEP, live.now) {
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
    for p in entries(&store.bash_dir()) {
        if p.is_file() && older_than(&p, budgets::BASH_SWEEP, live.now) {
            let _ = std::fs::remove_file(&p);
        }
    }
}

/// The directories under `rules` (04.131) that are no loaded rule's, the topmost ones: none when there is no state, or
/// the packs do not load.
fn gone_rules(live: &Live<'_>, rules: &Path) -> Vec<PathBuf> {
    let mut within = entries(rules);
    if within.is_empty() {
        return within;
    }
    let Ok(catalog) = live.stages.catalog() else { return Vec::new() };
    let repo = live.scope.project.as_ref().map(|p| &p.repo);
    let kept: Vec<PathBuf> = catalog.rules().map(|r| live.world.home.rule_state_dir(repo, &r.id)).collect();
    let mut gone = Vec::new();
    while let Some(dir) = within.pop() {
        if kept.contains(&dir) {
            // a rule's own directory, whatever it holds
        } else if kept.iter().any(|k| k.starts_with(&dir)) {
            within.extend(entries(&dir));
        } else {
            gone.push(dir);
        }
    }
    gone
}
