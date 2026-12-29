//! `lock-sync` and `lock-updated` (04.72): a unit's lock agrees with its manifest, both named by its package manager,
//! as is the command told to the agent (03.55, 03.57). `lock-sync` asks the package manager (its tool's `lock-check`
//! operation) and, where the run policy keeps rewrites, relocks with its `lock` operation; `lock-updated` asks a changed
//! manifest's lock for a changed line naming each changed dependency. Both judge the one lock of a project root (03.23),
//! in that unit's run, and none where the project's git ignores it (03.14).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use forge_model::RootLock;
use forge_packs::model::items::{Action, Enforcement};
use forge_sdk::SdkError;
use forge_sdk::action::{ActionRequest, ActionResponse, Attribution, Candidate, Change, Coverage, Severity};
use forge_sdk::files::FileView;
use forge_sdk::tools::{RunDir, ToolAnswer, ToolCall};
use serde::Deserialize;

use forge_core::glob::Glob;
use forge_core::relpath::{dir_of, name_of};

use super::{Engine, at_file, nowhere};
use crate::manifest::DepKey;
use crate::policy::{Rewrites, TriggerPolicy};

/// The function that keeps a lock in sync.
pub(super) const LOCK_SYNC: &str = "lock-sync";

/// The operations `lock-sync` asks of the tool its `with: {tool}` names: one that fails on a stale lock and writes
/// nothing, and one that writes the lock.
const CHECK_OP: &str = "lock-check";
const WRITE_OP: &str = "lock";

/// `lock-sync`'s `with`.
#[derive(Debug, Deserialize)]
struct SyncWith {
    tool: String,
}

fn severity(request: &ActionRequest) -> Severity {
    request.rule.severity
}

/// What a failed operation says (06.73).
fn failure(answer: &ToolAnswer) -> String {
    match answer {
        ToolAnswer::Passed(p) => p.reason.clone(),
        ToolAnswer::Read(f) => f.first().map_or_else(String::new, |f| f.message.clone()),
    }
}

/// Whether an operation's answer says it succeeded (a pass, or no findings).
fn succeeded(answer: &ToolAnswer) -> bool {
    match answer {
        ToolAnswer::Passed(p) => p.exited_with(&[0]),
        ToolAnswer::Read(f) => f.is_empty(),
    }
}

/// Why no lock rule judges where git ignores `lock` (04.72).
fn ignored(lock: &RootLock<'_, '_>) -> ActionResponse {
    ActionResponse::skipped(format!("git ignores {}: each clone has its own, so it is not judged", lock.name))
}

/// `lock-sync` (04.72): the unit's lock matches its manifest. A change is never held to a lock the project never had
/// (creating it is setup); the full report holds the project to the lock it should have.
pub(super) fn lock_sync(engine: &Engine<'_>, request: &ActionRequest, ports: &forge_sdk::Ports<'_>) -> ActionResponse {
    let with: SyncWith = match request.with() {
        Ok(w) => w,
        Err(e) => return ActionResponse::failure(&format!("lock-sync: {e}")),
    };
    let mut locks = engine.facts.root_locks(&request.unit);
    locks.retain(|l| l.lock.manager == with.tool);
    let created = locks.iter().find_map(|l| Some((l, l.lock.made_by.as_deref()?)));
    let Some((created, install)) = created else {
        return ActionResponse::failure(&format!("lock-sync: no lock that {} creates is declared", with.tool));
    };
    // A stale lock is relocked where the run policy keeps rewrites, reported where it restores them, and not judged
    // where they do not run (08.6).
    let stale = request.trigger.policy().rewrites;
    if stale == Rewrites::NotRun {
        return ActionResponse::skipped("this run does not run actions that rewrite files");
    }
    let files = FileView::new(request.unit_dir());
    let manifests = &created.lock.manifest;
    let there = manifests.iter().map(Glob::as_str).find(|m| files.is_file(m));
    let manifest = there.or_else(|| manifests.first().map(Glob::as_str)).unwrap_or_default();
    let severity = severity(request);
    let ran = |cs: Vec<Candidate>| ActionResponse::ran(cs, Attribution::SelfAttributed);
    let there = |l: &&RootLock<'_, '_>| files.is_file(&l.name);
    let Some(path) = locks.iter().filter(there).find(|l| !l.is_ignored()).map(|l| &l.name) else {
        if let Some(l) = locks.iter().find(|l| (there(l) || l.lock.made_by.is_some()) && l.is_ignored()) {
            return ignored(l);
        }
        // a lock the base had is held; so is every one in the full report
        let held = match &request.change {
            Coverage::Whole => true,
            Coverage::Change(c) => locks.iter().any(|l| c.existed(&request.unit_dir(), &l.name)),
        };
        let message = format!(
            "is missing: create it with `{install}` and commit it, so every install resolves the same versions."
        );
        return ran(held.then(|| at_file(&created.name, message, severity)).into_iter().collect());
    };
    let call = |op: &str| ports.tools.call(&ToolCall::new(&with.tool, op).dir(RunDir::Unit(String::new())));
    let reported = || {
        let message = format!("does not match {manifest}: run `{install}` and commit the result.");
        ran(vec![at_file(path, message, severity)])
    };
    match call(CHECK_OP) {
        Err(e) => ActionResponse::failed(e),
        Ok(a) if succeeded(&a) => ran(Vec::new()),
        Ok(_) if stale == Rewrites::Restored => reported(),
        Ok(_) => match call(WRITE_OP) {
            Err(SdkError::ToolUnavailable(note)) => reported().with_note(note),
            Err(e) => ActionResponse::failed(e),
            Ok(a) if succeeded(&a) => {
                ran(vec![at_file(path, format!("was updated to match {manifest}."), Severity::Advice)])
            }
            Ok(a) => {
                let why = failure(&a);
                let message = format!("{manifest} does not resolve, so {path} cannot be updated: {why}");
                ran(vec![at_file(manifest, message, severity)])
            }
        },
    }
}

/// The lines added or removed between two texts, blank ones left out.
fn changed_lines(before: &str, now: &str) -> Vec<String> {
    let lines = |text: &str, at: std::ops::Range<u32>| -> Vec<String> {
        text.lines().skip(at.start as usize).take(at.len()).map(str::to_owned).collect()
    };
    let hunks = forge_core::lines::hunks(before, now).into_iter();
    let mut out: Vec<String> = hunks.flat_map(|(old, new)| [lines(before, old), lines(now, new)].concat()).collect();
    out.retain(|l| !l.trim().is_empty());
    out
}

/// `lock-updated`'s `with`.
#[derive(Debug, Deserialize)]
struct UpdatedWith {
    ecosystem: String,
}

/// `lock-updated` (04.72): a changed manifest whose dependencies changed comes with its lock, whose changed lines name
/// each changed dependency. The lock is the one its project root holds (03.23), the first in their order (03.55): each project root's
/// run judges its own lock, for its manifest and its members'. Where git ignores the lock, it is not judged. A lock a
/// `lock-sync` rule active there keeps is left to that rule, which judges it in the same run.
pub(super) fn lock_updated(engine: &Engine<'_>, request: &ActionRequest, change: &Change) -> ActionResponse {
    let dir = request.unit_dir();
    let files = FileView::new(dir.clone());
    let with: UpdatedWith = match request.with() {
        Ok(w) => w,
        Err(e) => return ActionResponse::failure(&format!("lock-updated: {e}")),
    };
    let mut locks = engine.facts.root_locks(&request.unit);
    locks.retain(|l| l.lock.ecosystem.as_str() == with.ecosystem);
    let manifests = engine.manifests();
    let severity = severity(request);
    let active = request.active_rules.iter().filter_map(|r| engine.catalog.rule(r));
    let kept: BTreeSet<&str> =
        active.flat_map(|r| &r.enforce).flat_map(Enforcement::actions).filter_map(kept_by).collect();
    let units = engine.facts.units();
    let here = units.of_dir(&request.unit);
    // the manifest of a unit whose project root is this one: a directory no declaration names is in no lock
    let locked_here = |f: &str| {
        let dir = forge_core::relpath::join(&request.unit, f).map(|p| dir_of(&p).to_owned());
        let unit = dir.and_then(|d| units.of_dir(&d));
        unit.is_some_and(|u| Some(units.get(u).project_root()) == here)
    };
    let mut unjudged = None;
    let mut candidates = Vec::new();
    let mut commands: BTreeSet<String> = BTreeSet::new();
    for f in change.existing.iter().filter(|f| locked_here(f)) {
        let Some(now) = change.text_now(&dir, f).and_then(|t| manifests.declared(f, &t)) else {
            continue;
        };
        let then = change.text_at_base(&dir, f).and_then(|t| manifests.declared(f, &t)).unwrap_or_default();
        let lock = if then == now { None } else { lock_of(&locks, name_of(f), &files) };
        let Some(lock) = lock.filter(|l| !kept.contains(l.lock.manager.as_str())) else {
            continue;
        };
        if lock.is_ignored() {
            unjudged = Some(lock);
            continue;
        }
        let missing = unnamed(&then, &now, &lines_changed(change, &dir, &lock.name));
        if missing.is_empty() {
            continue;
        }
        let what = missing.iter().take(5).cloned().collect::<Vec<_>>().join("; ");
        candidates.push(at_file(f, format!("{what}, but {} has no changed line for it", lock.name), severity));
        let of_manager = engine.catalog.ecosystems().locks.iter().filter(|l| l.manager == lock.lock.manager);
        commands.extend(of_manager.filter_map(|l| l.made_by.clone()));
    }
    if !candidates.is_empty() {
        candidates.push(nowhere(how_to_update(commands), severity));
    } else if let Some(lock) = unjudged {
        return ignored(lock);
    }
    ActionResponse::ran(candidates, Attribution::SelfAttributed)
}

/// The lock of the manifest `name`: the first one there that git does not ignore, else the first one it ignores.
fn lock_of<'l, 'c, 'f>(locks: &'l [RootLock<'c, 'f>], name: &str, files: &FileView) -> Option<&'l RootLock<'c, 'f>> {
    let of_manifest = || locks.iter().filter(|l| l.lock.manifest.iter().any(|m| m.is_match(name)));
    let judged = of_manifest().find(|l| files.is_file(&l.name) && !l.is_ignored());
    judged.or_else(|| of_manifest().find(|l| l.is_ignored()))
}

/// The lines `change` added to the file `path` under `dir`, or removed from it.
fn lines_changed(change: &Change, dir: &Path, path: &str) -> Vec<String> {
    if !change.is_changed(path) {
        return Vec::new();
    }
    let before = change.text_at_base(dir, path).unwrap_or_default();
    changed_lines(&before, &change.text_now(dir, path).unwrap_or_default())
}

/// What to do about the lock files left behind, `commands` being those that write them.
fn how_to_update(commands: BTreeSet<String>) -> String {
    let how = if commands.is_empty() {
        "Update the lock file with its package manager".to_owned()
    } else {
        let commands = commands.into_iter().collect::<Vec<_>>().join("` or `");
        format!("Run `{commands}` to update the lock file")
    };
    format!("{how}; it is not edited by hand. If it cannot run here, tell the user.")
}

/// The manager whose lock `action` keeps in sync: that of a `lock-sync`.
fn kept_by(action: &Action) -> Option<&str> {
    match action {
        Action::Function { function, with } if function.as_str() == LOCK_SYNC => with.get("tool")?.as_str(),
        _ => None,
    }
}

/// Each dependency added, changed or removed between `then` and `now` that no changed line of the lock names,
/// sorted.
fn unnamed(then: &BTreeMap<DepKey, String>, now: &BTreeMap<DepKey, String>, lines: &[String]) -> Vec<String> {
    let named = |dep: &str| lines.iter().any(|l| l.contains(dep));
    let changed = now.iter().filter_map(|((_, dep), version)| match then.iter().find(|((_, d), _)| d == dep) {
        None => Some((dep, format!("{dep} {version} added"))),
        Some((_, old)) if old != version => Some((dep, format!("{dep} {old} -> {version}"))),
        Some(_) => None,
    });
    let removed = then
        .keys()
        .filter(|(_, dep)| !now.keys().any(|(_, d)| d == dep))
        .map(|(_, dep)| (dep, format!("{dep} removed")));
    let mut missing: Vec<String> =
        changed.chain(removed).filter(|(dep, _)| !named(dep)).map(|(_, what)| what).collect();
    missing.sort();
    missing.dedup();
    missing
}
