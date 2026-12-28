//! Actions (04.67–04.81): a tool operation, an engine function, a pack extension or a shell command, run for a `run`
//! enforcement or a fix; their output read into candidates (08.41–08.49), their rewrites kept or restored as the run
//! policy says (08.34, 08.35), their timeouts against the run's budget (08.31, 08.54).

mod check;
mod code;
mod fix;
mod once;
mod tool;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use forge_core::output::{Finding, Note, NoteKind};
use forge_core::relpath::{deepest, dir_of, join, relative_to};
use forge_packs::model::items::{Action, Runs};
use forge_packs::model::support::InEach;
use forge_sdk::action::Attribution;
use forge_tools::config::says::LayerSays;

use super::{Exec, Job, Keyed, Places, ProjectPlace, shell};
use crate::outcome::Skip;

pub(crate) use self::check::{attribute_by_key, excerpt, run_check};
pub(crate) use self::fix::{applied, fix};

/// How an action ended, before the run decides what its output means.
#[derive(Debug, Clone)]
pub(crate) enum Ended {
    /// It ran: findings read from its output (or answered), and its exit status.
    Read(Readout),
    /// It had no file to read, so it did not run (06.71).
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
    /// This run's ending followed by the next group's: readings add up, one of them decided where every other passed;
    /// the first that did not read stands.
    fn then(self, next: Ended) -> Ended {
        match (self, next) {
            (Ended::Read(mut r), Ended::Read(more)) => {
                let failed = |r: &Readout| r.read == Reading::Plain && r.status != 0;
                r.read = match failed(&r) || failed(&more) {
                    true => Reading::Plain,
                    false if r.read == more.read => r.read,
                    false => Reading::Decided,
                };
                r.findings.extend(more.findings);
                r.output.push_str(&more.output);
                r.keyed = match (r.keyed.take(), more.keyed) {
                    (Some(k), Some(more)) => Some(Keyed { keys: [k.keys, more.keys].concat(), ..k }),
                    // of one that failed unread, no finding is to compare
                    (one, other) => one.or(other),
                };
                if r.status == 0 {
                    r.status = more.status;
                }
                r.layer.extend(more.layer);
                r.notes.extend(more.notes);
                r.beside.extend(more.beside);
                Ended::Read(r)
            }
            // one of the runs had nothing to read
            (Ended::NothingToRead, other) | (other, Ended::NothingToRead) => other,
            // what the others found stands beside one that could not check, was killed or was stopped (06.74); that the
            // machine lacks something takes away no other's pass either
            (Ended::Read(mut r), other) | (other, Ended::Read(mut r))
                if !r.findings.is_empty() || matches!(other, Ended::Skipped(Skip::Unavailable(_))) =>
            {
                r.beside.push(other);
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
    /// What it could not read of its output (06.170).
    pub(crate) notes: Vec<Note>,
    /// How those of its runs ended that did not check, while others did (06.74).
    pub(crate) beside: Vec<Ended>,
}

impl Readout {
    /// Keeps the findings `keep` holds for, with their keys. Without the last one the run passed: its failing exit was
    /// that of the findings left out (08.45, 08.67).
    pub(crate) fn retain(&mut self, keep: impl FnMut(&Finding) -> bool) {
        let kept: Vec<bool> = self.findings.iter().map(keep).collect();
        let left_out = kept.contains(&false);
        let mut of_findings = kept.iter();
        self.findings.retain(|_| of_findings.next().is_some_and(|k| *k));
        if let Some(k) = &mut self.keyed {
            let mut of_keys = kept.iter();
            k.keys.retain(|_| of_keys.next().is_some_and(|k| *k));
        }
        if left_out && self.findings.is_empty() {
            self.status = 0;
        }
    }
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
    pub(super) fn ended(ended: Ended) -> Performed {
        Performed { ended, command: String::new(), notes: Vec::new() }
    }

    /// This run, then the next project's.
    pub(super) fn then(mut self, next: Performed) -> Performed {
        self.notes.extend(next.notes);
        let command = if self.command.is_empty() { next.command } else { self.command };
        Performed { ended: self.ended.then(next.ended), command, notes: self.notes }
    }
}

/// Runs what `runs` says for `job`, given `files` (repository-relative) when it takes some.
pub(crate) fn perform(exec: &Exec<'_>, job: &Job<'_>, runs: &Runs, files: &[String]) -> Performed {
    let own = runs.timeout.unwrap_or(exec.policy.default_timeout);
    let timeout = match exec.timeout(own) {
        Ok(t) => t,
        Err(skip) => return Performed::ended(Ended::Skipped(skip)),
    };
    if let Some(shared) = &job.shared {
        return shared_run(exec, job, shared, runs);
    }
    if let Places::Projects(projects) = &job.places {
        // each project is given its own files alone: those no project below it holds
        let dirs: Vec<String> = projects.iter().map(ProjectPlace::dir).collect();
        let own = |files: &[String], dir: &String| -> Vec<String> {
            files.iter().filter(|f| deepest(&dirs, f) == Some(dir)).cloned().collect()
        };
        let each = projects.iter().zip(&dirs).filter_map(|(p, dir)| {
            let given = own(files, dir);
            if given.is_empty() && !files.is_empty() {
                return None;
            }
            let places = Places::At(p.sub.clone());
            let one = Job { unit: p.unit.clone(), places, files: own(&job.files, dir), ..job.clone() };
            Some(perform(exec, &one, runs, &given))
        });
        return each.reduce(Performed::then).unwrap_or_else(|| Performed::ended(Ended::NothingToRead));
    }
    let budget = Budget { files, timeout, own };
    let in_each = runs.in_each(exec.catalog);
    let performed = match &runs.action {
        Action::Tool { tool, op, args, takes } => {
            let call = forge_tools::OpCall { tool: tool.clone(), op: op.clone(), args: args.clone() };
            tool::tool_op(exec, job, (&call, takes, in_each), budget)
        }
        Action::Shell(script) => shell::run(exec, job, (script, in_each), budget),
        Action::Function { function, with } => Ok(code::function(exec, job, function, with, budget)),
        Action::Extension { code, with, .. } => Ok(code::extension(exec, job, code, with, budget)),
    };
    performed.unwrap_or_else(|skip| Performed::ended(Ended::Skipped(skip)))
}

/// A tool or extension run shared by several units (08.67): run once, from the shared directory, as its unit's
/// job; each unit keeps the findings in its own files, and a finding naming no file stays with the unit it ran
/// from.
fn shared_run(exec: &Exec<'_>, job: &Job<'_>, shared: &crate::exec::SharedRun, runs: &Runs) -> Performed {
    let key = format!("{}\0{}\0{:?}\0{}", exec.moment(), job.rule.id, job.part, shared.dir);
    let all = exec.shared.performed.get(key, || {
        // the run judges every unit's files: an operation reading the rule's files gets them all (08.67); a tool is given
        // them as arguments only where units under it run apart
        let given = if matches!(runs.action, Action::Tool { .. }) { &shared.files } else { &shared.judged };
        let leader = Job { unit: shared.leader.clone(), shared: None, files: shared.judged.clone(), ..job.clone() };
        perform(exec, &leader, runs, given)
    });
    let mut own = all;
    if let Ended::Read(r) = &mut own.ended {
        r.retain(|f| match &f.location {
            Some(l) => shared.owner(&l.path) == Some(job.unit.dir.as_str()),
            None => job.unit.dir == shared.dir,
        });
    }
    own
}

/// The files of one run of an action, and the directory it runs from, unit-relative (`""`: the unit's).
type Group = (Vec<String>, String);

/// The runs of an action on `files`: one in each file or directory of them, else one, in the place of the job.
pub(super) fn groups(job: &Job<'_>, in_each: Option<&InEach>, files: Vec<String>) -> Vec<Group> {
    let at = if let Places::At(dir) = &job.places { dir.as_str() } else { "" };
    match in_each {
        Some(InEach::File) => files.into_iter().map(|f| (vec![f], at.to_owned())).collect(),
        Some(InEach::Directory) => {
            let mut dirs: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for f in files {
                dirs.entry(dir_of(&job.unit.relative(&f)).to_owned()).or_default().push(f);
            }
            dirs.into_iter().map(|(dir, files)| (files, dir)).collect()
        }
        Some(InEach::Holding(_)) | None => vec![(files, at.to_owned())],
    }
}

/// The `forge-failure` note of a rule run Forge could not finish (08.33, 08.60): about the rule, so its text never
/// names it again.
pub(crate) fn failure(job: &Job<'_>, text: String) -> Note {
    Note::new(NoteKind::ForgeFailure, text).about(&job.rule.id)
}

/// A path an action printed, as the repository's: absolute ones under the tree made relative, relative ones joined to
/// the directory it ran from, repository-relative (08.25); one outside the repository stays as printed (06.77).
pub(super) fn repo_path(exec: &Exec<'_>, dir: &str, path: &str) -> String {
    let p = Path::new(path);
    if p.is_absolute() {
        return [exec.root, exec.repo]
            .into_iter()
            .find_map(|root| relative_to(root, p))
            .unwrap_or_else(|| path.to_owned());
    }
    join(dir, path).unwrap_or_else(|| path.to_owned())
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
pub(crate) fn snapshot(root: &Path, files: &[String]) -> Vec<(String, Option<Vec<u8>>)> {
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
