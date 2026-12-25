//! Actions (04.67–04.81): a tool operation, an engine function, a pack extension or a shell command, run for a `run`
//! enforcement or a fix; their output read into candidates (08.41–08.49), their rewrites kept or restored as the run
//! policy says (08.34, 08.35), their timeouts against the run's budget (08.31, 08.54).

mod check;
mod code;
mod fix;
mod once;
mod tool;

use std::path::Path;
use std::time::Duration;

use forge_core::output::{Finding, Note, NoteKind};
use forge_core::relpath::relative_to;
use forge_packs::model::items::Action;
use forge_sdk::action::{Attribution, BaseRun};
use forge_tools::config::says::LayerSays;

use super::{Exec, Job, shell};
use crate::outcome::Skip;

pub(crate) use self::check::{attribute_by_key, excerpt, run_check};
pub(crate) use self::fix::fix;

/// How an action ended, before the run decides what its output means.
#[derive(Debug, Clone)]
pub(crate) enum Ended {
    /// It ran: findings read from its output (or answered), and its exit status.
    Read(Readout),
    /// It had no file to read: nothing applies, so it passes (06.71).
    NothingToRead,
    /// It did not judge.
    Skipped(Skip),
    /// Forge's own failure: a note, never a finding (08.33).
    Failed(Note),
    /// It ran past its own timeout (08.31).
    TimedOut {
        /// Its timeout.
        after: Duration,
        /// What it printed until then.
        output: String,
    },
}

impl Ended {
    /// This run's ending followed by the next group's: readings add up; the first that did not read stands.
    fn then(self, next: Ended) -> Ended {
        match (self, next) {
            (Ended::Read(mut r), Ended::Read(more)) => {
                r.findings.extend(more.findings);
                r.output.push_str(&more.output);
                if let (Some(k), Some(k2)) = (r.keyed.as_mut(), more.keyed) {
                    k.keys.extend(k2.keys);
                }
                if r.status == 0 {
                    r.status = more.status;
                }
                r.layer.extend(more.layer);
                r.notes.extend(more.notes);
                Ended::Read(r)
            }
            // what was read stands; what one of the runs could not check is said beside it
            (Ended::Read(mut r), Ended::Skipped(Skip::Unavailable(note)))
            | (Ended::Skipped(Skip::Unavailable(note)), Ended::Read(mut r)) => {
                r.notes.push(note);
                Ended::Read(r)
            }
            (Ended::Read(_), other) => other,
            (first, _) => first,
        }
    }
}

/// What an action that ran gave.
#[derive(Debug, Clone)]
pub(crate) struct Readout {
    /// The findings, repository-relative.
    pub(crate) findings: Vec<Finding>,
    /// Its exit status (`0` for an answered response).
    pub(crate) status: i32,
    /// Its output, for an excerpt.
    pub(crate) output: String,
    /// Whether its findings are taken as they are.
    pub(crate) attribution: Attribution,
    /// Who says whether it failed.
    pub(crate) read: Reading,
    /// Each finding's attribution key, when it is compared with a run on the base (06.83, 08.71).
    pub(crate) keyed: Option<Keyed>,
    /// What Forge's layer of the tool's config said of its codes (06.60).
    pub(crate) layer: LayerSays,
    /// What some of its runs could not check, while others did.
    pub(crate) notes: Vec<Note>,
}

/// The attribution keys of a tool's findings (`only_new`, 06.83) or a response's (08.71), in the findings'
/// order; `None`: it is not compared, it counts.
#[derive(Debug, Clone)]
pub(crate) struct Keyed {
    pub(crate) keys: Vec<Option<String>>,
    /// Whether one about a file the base did not have is advice.
    pub(crate) new_file_advice: bool,
    /// Where the run on the base is made.
    pub(crate) base: BaseRun,
}

/// Who read an action's output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reading {
    /// The findings of a tool that says its `exits`, or the function's response: they are the result.
    Decided,
    /// The exit status says whether it failed (06.80).
    Plain,
}

/// One performed action: how it ended, the command line it ran (for messages) and its notes.
#[derive(Debug, Clone)]
pub(crate) struct Performed {
    pub(crate) ended: Ended,
    pub(crate) command: String,
    pub(crate) notes: Vec<Note>,
}

impl Performed {
    fn ended(ended: Ended) -> Performed {
        Performed { ended, command: String::new(), notes: Vec::new() }
    }
}

/// Runs `action` for `job`, given `files` (repository-relative) when it takes some.
pub(crate) fn perform(exec: &Exec<'_>, job: &Job<'_>, action: &Action, files: &[String], own: Duration) -> Performed {
    let timeout = match exec.timeout(own) {
        Ok(t) => t,
        Err(skip) => return Performed::ended(Ended::Skipped(skip)),
    };
    if let Some(shared) = &job.shared {
        return shared_run(exec, job, shared, action, own);
    }
    let budget = Budget { files, timeout, own };
    match action {
        Action::Tool { tool, op, args, takes } => {
            let call = forge_tools::OpCall { tool: tool.clone(), op: op.clone(), args: args.clone() };
            tool::tool_op(exec, job, &call, takes, budget)
        }
        Action::Shell(script) => shell::run(exec, job, script, budget),
        Action::Function { function, with } => code::function(exec, job, function, with, budget),
        Action::Extension { code, with, .. } => code::extension(exec, job, code, with, budget),
    }
}

/// A tool or extension run shared by several units (08.67): run once, from the shared directory, as its unit's
/// job; each unit keeps the findings in its own files, and a finding naming no file stays with the unit it ran
/// from.
fn shared_run(
    exec: &Exec<'_>,
    job: &Job<'_>,
    shared: &crate::exec::SharedRun,
    action: &Action,
    own: Duration,
) -> Performed {
    let key = format!("{}\0{}\0{:?}\0{}", exec.moment(), job.rule.id, job.part, shared.dir);
    let all = exec.shared.performed.get(key, || {
        // the run judges every unit's files: an operation reading the rule's files gets them all (08.67); a tool is given
        // them as arguments only where units under it run apart
        let given = if matches!(action, Action::Tool { .. }) { &shared.files } else { &shared.judged };
        let leader = Job { unit: shared.leader.clone(), shared: None, files: shared.judged.clone(), ..job.clone() };
        perform(exec, &leader, action, given, own)
    });
    let mut own = all;
    if let Ended::Read(r) = &mut own.ended {
        let had = !r.findings.is_empty();
        let mine = |f: &Finding| match &f.location {
            Some(l) => shared.owner(&l.path) == Some(job.unit.dir.as_str()),
            None => job.unit.dir == shared.dir,
        };
        let keep: Vec<bool> = r.findings.iter().map(mine).collect();
        let mut it = keep.iter();
        r.findings.retain(|_| *it.next().unwrap_or(&false));
        if let Some(k) = r.keyed.as_mut() {
            let mut it = keep.iter();
            k.keys.retain(|_| *it.next().unwrap_or(&false));
        }
        // its failing exit was the other units' findings: this unit's part passed
        if had && r.findings.is_empty() {
            r.status = 0;
        }
    }
    own
}

/// The `forge-failure` note of a rule run Forge could not finish (08.33, 08.60): about the rule, so its text never
/// names it again.
pub(crate) fn failure(job: &Job<'_>, text: String) -> Note {
    Note::new(NoteKind::ForgeFailure, text).about(&job.rule.id)
}

/// A path a tool printed, as the repository's: absolute ones under the tree made relative, relative ones joined to
/// the unit (08.25); one outside the repository stays as printed (06.77).
pub(super) fn repo_path(exec: &Exec<'_>, job: &Job<'_>, path: &str) -> String {
    let p = Path::new(path);
    if p.is_absolute() {
        return [exec.root, exec.repo]
            .into_iter()
            .find_map(|root| relative_to(root, p))
            .unwrap_or_else(|| path.to_owned());
    }
    job.unit.repo_path(path)
}

/// What an action is given and how long it may take.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Budget<'a> {
    /// Its files, repository-relative.
    pub(crate) files: &'a [String],
    /// Its timeout, cut to the run's budget.
    pub(crate) timeout: Duration,
    /// Its own timeout.
    pub(crate) own: Duration,
}

/// The command line as the person runs it: from the unit's directory when it is not the root (08.35).
pub fn command_line(unit: &str, line: &str) -> String {
    if unit.is_empty() { line.to_owned() } else { format!("(cd {unit} && {line})") }
}

/// The bytes of each file, to see what an action rewrote.
fn snapshot(root: &Path, files: &[String]) -> Vec<(String, Option<Vec<u8>>)> {
    files.iter().map(|f| (f.clone(), std::fs::read(root.join(f)).ok())).collect()
}

/// The files an action changed, with what they held before.
fn changed<'b>(
    root: &Path,
    before: &'b [(String, Option<Vec<u8>>)],
) -> impl Iterator<Item = (&'b String, &'b Option<Vec<u8>>)> {
    before.iter().filter(move |(path, bytes)| std::fs::read(root.join(path)).ok() != *bytes).map(|(p, b)| (p, b))
}

/// Puts back every file an action changed; the paths it put back (08.35).
fn restore(root: &Path, before: &[(String, Option<Vec<u8>>)]) -> Vec<String> {
    let mut out = Vec::new();
    for (path, bytes) in changed(root, before) {
        if let Some(b) = bytes {
            // A file that cannot be put back stays as the action wrote it; the finding still names it.
            let _ = std::fs::write(root.join(path), b);
        }
        out.push(path.clone());
    }
    out
}

/// The paths of the files an action changed in place.
fn rewritten(root: &Path, before: &[(String, Option<Vec<u8>>)]) -> Vec<String> {
    changed(root, before).map(|(p, _)| p.clone()).collect()
}
