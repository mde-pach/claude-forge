//! `lock-sync` and `lock-updated` (04.72): a unit's lock agrees with its manifest, read from the `locks` engine data
//! (03.57). `lock-sync` asks the package manager (its tool's `lock-check` operation) and, where the run policy keeps
//! rewrites, relocks with its `lock` operation; `lock-updated` asks a changed manifest's lock for a changed line
//! naming each changed dependency.

use std::collections::{BTreeMap, BTreeSet};

use forge_packs::model::data::Lock;
use forge_sdk::action::{ActionRequest, ActionResponse, Attribution, Candidate, Note, NoteKind, Severity};
use forge_sdk::tools::{RunDir, ToolAnswer, ToolCall};
use imara_diff::{Algorithm, Diff as LineDiff, InternedInput};
use serde::Deserialize;

use forge_core::relpath::dir_of;

use super::{Engine, Moments, at_file, failed, nowhere};
use crate::manifest::DepKey;
use crate::policy::{Rewrites, TriggerPolicy};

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

/// The last non-empty line of a failure's output.
fn last_line(answer: &ToolAnswer) -> String {
    match answer {
        ToolAnswer::Passed(p) => p.last_line().to_owned(),
        ToolAnswer::Read(f) => f.first().map_or_else(String::new, |f| f.message.clone()),
        ToolAnswer::Skipped(n) => n.text.clone(),
    }
}

/// Whether an operation's answer says it succeeded (a pass, or a reader that read nothing).
fn succeeded(answer: &ToolAnswer) -> bool {
    match answer {
        ToolAnswer::Passed(p) => p.exited_with(&[0]),
        ToolAnswer::Read(f) => f.is_empty(),
        ToolAnswer::Skipped(_) => false,
    }
}

/// `lock-sync` (04.72): the unit's lock matches its manifest. A change is never held to a lock the project never had
/// (creating it is setup); the full report holds the project to the lock it should have.
pub(super) fn lock_sync(engine: &Engine<'_>, request: &ActionRequest, ports: &forge_sdk::Ports<'_>) -> ActionResponse {
    let with: SyncWith = match request.with() {
        Ok(w) => w,
        Err(e) => return failed(format!("{}: lock-sync: {e}", request.rule.id)),
    };
    let Some(lock) = engine.catalog.engine().locks.get(&with.tool) else {
        return failed(format!("{}: lock-sync: the locks data has no entry {}", request.rule.id, with.tool));
    };
    // A stale lock is relocked where the run policy keeps rewrites, reported where it restores them, and not judged
    // where they do not run (08.6).
    let stale = request.trigger.policy().rewrites;
    if stale == Rewrites::NotRun {
        return ActionResponse::skipped("this run does not run actions that rewrite files");
    }
    let m = Moments::of(request);
    let severity = severity(request);
    let ran = |cs: Vec<Candidate>| ActionResponse::ran(cs, Attribution::SelfAttributed);
    let Some(path) = lock.files.iter().find(|f| m.exists(f)) else {
        let had = lock.files.iter().any(|f| m.existed(f));
        let message = format!(
            "is missing: create it with `{}` and commit it, so every install resolves the same versions.",
            lock.command
        );
        let held = m.change().is_none() || had;
        return ran(held.then(|| at_file(&lock.default, message, severity)).into_iter().collect());
    };
    let call = |op: &str| ports.tools.call(request, &ToolCall::new(&with.tool, op).dir(RunDir::Unit(String::new())));
    let reported = || {
        let message = format!("does not match {}: run `{}` and commit the result.", lock.manifest, lock.command);
        ran(vec![at_file(path, message, severity)])
    };
    match call(CHECK_OP) {
        Err(e) => failed(format!("{}: lock-sync: {e}", request.rule.id)),
        Ok(ToolAnswer::Skipped(note)) => ActionResponse::skipped(note.text),
        Ok(a) if succeeded(&a) => ran(Vec::new()),
        Ok(_) if stale == Rewrites::Restored => reported(),
        Ok(_) => match call(WRITE_OP) {
            Err(e) => failed(format!("{}: lock-sync: {e}", request.rule.id)),
            Ok(ToolAnswer::Skipped(note)) => {
                reported().with_note(Note { kind: NoteKind::NotEnforced, text: note.text })
            }
            Ok(a) if succeeded(&a) => {
                ran(vec![at_file(path, format!("was updated to match {}.", lock.manifest), Severity::Advice)])
            }
            Ok(a) => {
                let why = last_line(&a);
                let message = format!("{} does not resolve, so {path} cannot be updated: {why}", lock.manifest);
                ran(vec![at_file(&lock.manifest, message, severity)])
            }
        },
    }
}

/// The lines added or removed between two texts, blank ones left out.
fn changed_lines(before: &str, now: &str) -> Vec<String> {
    let input = InternedInput::new(before, now);
    let mut diff = LineDiff::compute(Algorithm::Myers, &input);
    diff.postprocess_lines(&input);
    let before: Vec<&str> = before.lines().collect();
    let now: Vec<&str> = now.lines().collect();
    let mut out = Vec::new();
    for h in diff.hunks() {
        let take = |lines: &[&str], r: std::ops::Range<u32>| -> Vec<String> {
            let (a, b) = (r.start as usize, (r.end as usize).min(lines.len()));
            lines.get(a..b).unwrap_or_default().iter().map(|l| (*l).to_owned()).collect()
        };
        out.extend(take(&before, h.before));
        out.extend(take(&now, h.after));
    }
    out.retain(|l| !l.trim().is_empty());
    out
}

/// `lock-updated` (04.72): a changed manifest whose dependencies changed comes with a lock (next to it, else at the
/// unit's root; the first by the entries' `rank`) whose changed lines name each changed dependency. A lock whose
/// `kept_by` rule is active is left to that rule.
pub(super) fn lock_updated(engine: &Engine<'_>, request: &ActionRequest, _: &forge_sdk::Ports<'_>) -> ActionResponse {
    let m = Moments::of(request);
    let Some(change) = m.change() else {
        return ActionResponse::ran(Vec::new(), Attribution::SelfAttributed);
    };
    let mut ranked: Vec<&Lock> = engine.catalog.engine().locks.values().filter(|l| l.rank.is_some()).collect();
    ranked.sort_by_key(|l| l.rank);
    let manifests = engine.manifests();
    let severity = severity(request);
    let kept_elsewhere =
        |l: &Lock| l.kept_by.as_deref().is_some_and(|k| request.active_rules.iter().any(|r| r.as_str() == k));
    let mut candidates = Vec::new();
    let mut commands: BTreeSet<String> = BTreeSet::new();
    for f in &change.existing {
        let Some((lock_path, entry)) = lock_of(&ranked, f, &m).filter(|(_, l)| !kept_elsewhere(l)) else {
            continue;
        };
        let Some(now) = m.now(f).and_then(|t| manifests.declared(f, &t)) else {
            continue;
        };
        let then = m.base(f).and_then(|t| manifests.declared(f, &t)).unwrap_or_default();
        if then == now {
            continue;
        }
        let lines = if m.changed(&lock_path) {
            changed_lines(&m.base(&lock_path).unwrap_or_default(), &m.now(&lock_path).unwrap_or_default())
        } else {
            Vec::new()
        };
        let missing = unnamed(&then, &now, &lines);
        if missing.is_empty() {
            continue;
        }
        let what = missing.iter().take(5).cloned().collect::<Vec<_>>().join("; ");
        candidates.push(at_file(f, format!("{what}, but {lock_path} has no changed line for it"), severity));
        commands.insert(entry.install.clone().unwrap_or_else(|| entry.command.clone()));
    }
    if !candidates.is_empty() {
        let commands = commands.into_iter().collect::<Vec<_>>().join("` or `");
        candidates.push(nowhere(
            format!(
                "Run `{commands}` to update the lock file; it is not edited by hand. If it cannot run here, tell the user."
            ),
            severity,
        ));
    }
    ActionResponse::ran(candidates, Attribution::SelfAttributed)
}

/// The lock of a manifest, with its path: of the ranked entries for its name, the first whose file is next to it,
/// else at the unit's root.
fn lock_of<'l>(ranked: &[&'l Lock], manifest: &str, m: &Moments<'_>) -> Option<(String, &'l Lock)> {
    let name = manifest.rsplit('/').next().unwrap_or(manifest);
    let dir = dir_of(manifest);
    ranked.iter().filter(|l| l.manifest == name).find_map(|l| {
        l.files.iter().find_map(|file| {
            let near = if dir.is_empty() { file.clone() } else { format!("{dir}/{file}") };
            [near, file.clone()].into_iter().find(|p| m.exists(p)).map(|p| (p, *l))
        })
    })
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
