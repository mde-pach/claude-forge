//! `lock-sync` and `lock-updated` (04.72): a unit's lock agrees with its manifest, read from the `locks` engine data
//! (03.57). `lock-sync` asks the package manager (its tool's `lock-check` operation) and, where the run policy keeps
//! rewrites, relocks with its `lock` operation; `lock-updated` asks a changed manifest's lock for a changed line
//! naming each changed dependency.

use std::collections::{BTreeMap, BTreeSet};

use forge_sdk::action::{ActionRequest, ActionResponse, Attribution, Candidate, Note, NoteKind, Severity};
use forge_sdk::tools::{RunDir, ToolAnswer, ToolCall};
use imara_diff::{Algorithm, Diff as LineDiff, InternedInput};
use serde::Deserialize;

use super::{Engine, Moments, at_file, failed, nowhere};
use crate::policy::{Rewrites, TriggerPolicy};

/// The `locks` engine data's name (03.56).
const LOCKS: &str = "locks";

/// The operations `lock-sync` asks of the tool its `with: {tool}` names: one that fails on a stale lock and writes
/// nothing, and one that writes the lock.
const CHECK_OP: &str = "lock-check";
const WRITE_OP: &str = "lock";

/// One package manager's entry of the `locks` data (03 Formats).
#[derive(Debug, Clone, Deserialize)]
struct LockEntry {
    files: Vec<String>,
    default: String,
    manifest: String,
    command: String,
    #[serde(default)]
    rank: Option<u32>,
    #[serde(default)]
    install: Option<String>,
    #[serde(default)]
    kept_by: Option<String>,
}

/// `lock-sync`'s `with`.
#[derive(Debug, Deserialize)]
struct SyncWith {
    tool: String,
}

/// What `lock-sync` does with a stale lock in this run: the run policy's rewrites cell (08.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stale {
    /// Relocked: the new lock is the change (advice says so).
    Relocked,
    /// Reported: a finding naming the command.
    Reported,
    /// Not judged: this run runs no action that rewrites files.
    NotJudged,
}

fn stale_in(request: &ActionRequest) -> Stale {
    match request.trigger.policy().rewrites {
        Rewrites::Kept => Stale::Relocked,
        Rewrites::Restored => Stale::Reported,
        Rewrites::NotRun => Stale::NotJudged,
    }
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
pub(super) fn lock_sync(request: &ActionRequest, ports: &forge_sdk::Ports<'_>) -> ActionResponse {
    let with: SyncWith = match request.with() {
        Ok(w) => w,
        Err(e) => return failed(format!("{}: lock-sync: {e}", request.rule.id)),
    };
    let locks: BTreeMap<String, LockEntry> = match request.data.get(LOCKS) {
        Ok(l) => l,
        Err(e) => return failed(format!("{}: lock-sync: {e}", request.rule.id)),
    };
    let Some(lock) = locks.get(&with.tool) else {
        return failed(format!("{}: lock-sync: the {LOCKS} data has no entry {}", request.rule.id, with.tool));
    };
    let stale = stale_in(request);
    if stale == Stale::NotJudged {
        return ActionResponse::skipped("this run does not run actions that rewrite files");
    }
    let m = Moments::of(request);
    let severity = severity(request);
    let now = lock.files.iter().find(|f| m.exists(f));
    let path = now.unwrap_or(&lock.default).clone();
    let ran = |cs: Vec<Candidate>| ActionResponse::ran(cs, Attribution::SelfAttributed);
    if now.is_none() {
        let had = lock.files.iter().any(|f| m.existed(f));
        if m.change().is_some() && !had {
            return ran(Vec::new());
        }
        let message = format!(
            "is missing: create it with `{}` and commit it, so every install resolves the same versions.",
            lock.command
        );
        return ran(vec![at_file(&path, message, severity)]);
    }
    let call = |op: &str| ports.tools.call(request, &ToolCall::new(&with.tool, op).dir(RunDir::Unit(String::new())));
    match call(CHECK_OP) {
        Err(e) => return failed(format!("{}: lock-sync: {e}", request.rule.id)),
        Ok(ToolAnswer::Skipped(note)) => return ActionResponse::skipped(note.text),
        Ok(a) if succeeded(&a) => return ran(Vec::new()),
        Ok(_) => {}
    }
    let reported = || {
        let message = format!("does not match {}: run `{}` and commit the result.", lock.manifest, lock.command);
        ran(vec![at_file(&path, message, severity)])
    };
    if stale == Stale::Reported {
        return reported();
    }
    match call(WRITE_OP) {
        Err(e) => failed(format!("{}: lock-sync: {e}", request.rule.id)),
        Ok(ToolAnswer::Skipped(note)) => reported().with_note(Note { kind: NoteKind::NotEnforced, text: note.text }),
        Ok(a) if succeeded(&a) => {
            ran(vec![at_file(&path, format!("was updated to match {}.", lock.manifest), Severity::Advice)])
        }
        Ok(a) => {
            let why = last_line(&a);
            let message = format!("{} does not resolve, so {path} cannot be updated: {why}", lock.manifest);
            ran(vec![at_file(&lock.manifest, message, severity)])
        }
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

/// The directory of a unit-relative path (`""`: the unit).
fn dir_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(d, _)| d)
}

/// `lock-updated` (04.72): a changed manifest whose dependencies changed comes with a lock (next to it, else at the
/// unit's root; the first by the entries' `rank`) whose changed lines name each changed dependency. A lock whose
/// `kept_by` rule is active is left to that rule.
pub(super) fn lock_updated(engine: &Engine<'_>, request: &ActionRequest) -> ActionResponse {
    let locks: BTreeMap<String, LockEntry> = match request.data.get(LOCKS) {
        Ok(l) => l,
        Err(e) => return failed(format!("{}: lock-updated: {e}", request.rule.id)),
    };
    let m = Moments::of(request);
    let Some(change) = m.change() else {
        return ActionResponse::ran(Vec::new(), Attribution::SelfAttributed);
    };
    let mut ranked: Vec<&LockEntry> = locks.values().filter(|l| l.rank.is_some()).collect();
    ranked.sort_by_key(|l| l.rank);
    let manifests = engine.manifests();
    let severity = severity(request);
    let mut candidates = Vec::new();
    let mut commands: BTreeSet<String> = BTreeSet::new();
    for f in &change.existing {
        let name = f.rsplit('/').next().unwrap_or(f);
        let dir = dir_of(f);
        let found = ranked.iter().filter(|l| l.manifest == name).find_map(|l| {
            l.files.iter().find_map(|file| {
                let near = if dir.is_empty() { file.clone() } else { format!("{dir}/{file}") };
                [near, file.clone()].into_iter().find(|p| m.exists(p)).map(|p| (p, *l))
            })
        });
        let Some((lock_path, entry)) = found else {
            continue;
        };
        if entry.kept_by.as_deref().is_some_and(|k| engine.active.iter().any(|r| r.as_str() == k)) {
            continue;
        }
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
        let named = |dep: &str| lines.iter().any(|l| l.contains(dep));
        let mut missing = Vec::new();
        for ((_, dep), version) in &now {
            let what = match then.iter().find(|((_, d), _)| d == dep) {
                None => format!("{dep} {version} added"),
                Some((_, old)) if old != version => format!("{dep} {old} -> {version}"),
                Some(_) => continue,
            };
            if !named(dep) {
                missing.push(what);
            }
        }
        for (_, dep) in then.keys() {
            if !now.keys().any(|(_, d)| d == dep) && !named(dep) {
                missing.push(format!("{dep} removed"));
            }
        }
        missing.sort();
        missing.dedup();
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
