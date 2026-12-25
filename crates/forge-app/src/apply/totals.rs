//! What the rounds of one apply came to: the person's answers, and what was done, whatever way they end.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use forge_apply::setup::SetupProposal;
use forge_apply::{ArtifactPath, Audience, Bases, Made, Proposal};
use forge_core::PROGRAM;
use forge_core::ids::SetupId;
use forge_core::relpath::{relative_to, seen_from};
use forge_core::world::home::physically;
use forge_project::packs::model::items::Level;

use super::tour::Asks;
use super::{ApplyFlags, Ending};
use crate::context::Context;
use crate::exit::Exit;
use crate::forge_yaml::{DECLINED, Entry};
use crate::port::StepAnswer;
use crate::writing::runs;

/// How a setup was answered.
#[derive(Debug, Clone)]
enum SetupAnswer {
    /// Yes, to these files, commands and deletions.
    Accepted(BTreeSet<String>),
    /// No, for this reason.
    Declined(String),
}

/// What the person answered, for the whole apply: an answer covers what it showed, and is not asked again (10.83).
#[derive(Debug, Default)]
pub(super) struct Answers {
    /// The files Forge may write (10.7).
    pub(super) confirmed: BTreeSet<ArtifactPath>,
    proposals: BTreeMap<(Proposal, ArtifactPath), bool>,
    setups: BTreeMap<SetupId, SetupAnswer>,
}

/// What a setup shows: the files it edits, what it runs and deletes.
pub(super) fn shown(p: &SetupProposal) -> BTreeSet<String> {
    p.files.iter().map(|f| f.change.path.to_string()).chain(runs(p)).collect()
}

impl Answers {
    /// The answer to proposal `p` for `file`; `None`: not asked.
    pub(super) fn proposal(&self, p: &Proposal, file: &ArtifactPath) -> Option<bool> {
        self.proposals.get(&(p.clone(), file.clone())).copied()
    }

    /// The answer to the setup proposed as `p`; `None`: not asked, or not with all it changes now.
    pub(super) fn setup(&self, p: &SetupProposal) -> Option<bool> {
        match self.setups.get(&p.setup)? {
            SetupAnswer::Accepted(covered) => shown(p).is_subset(covered).then_some(true),
            SetupAnswer::Declined(_) => Some(false),
        }
    }

    /// Proposal `p` answered for `files`.
    pub(super) fn answer(&mut self, p: &Proposal, files: Vec<ArtifactPath>, yes: bool) {
        self.proposals.extend(files.into_iter().map(|file| ((p.clone(), file), yes)));
    }

    /// The answers of one Your files stage; `false`, and nothing kept, when the person cancelled at Forge's files
    /// (10.8).
    pub(super) fn take(&mut self, replies: Vec<(Asks, StepAnswer)>) -> bool {
        if replies.iter().any(|(asks, reply)| matches!(asks, Asks::Write(_)) && *reply != StepAnswer::Yes) {
            return false;
        }
        for (asks, reply) in replies {
            match (asks, reply) {
                (Asks::Write(files), _) => self.confirmed.extend(files),
                (Asks::Proposal(p, files), reply) => self.answer(&p, files, reply == StepAnswer::Yes),
                (Asks::Setup(id, shown), StepAnswer::Yes) => {
                    self.setups.insert(id, SetupAnswer::Accepted(shown));
                }
                (Asks::Setup(id, _), StepAnswer::No(reason)) => {
                    let reason = reason.filter(|r| !r.trim().is_empty()).unwrap_or_else(|| DECLINED.to_owned());
                    self.setups.insert(id, SetupAnswer::Declined(reason));
                }
            }
        }
        true
    }

    /// The setups declined (05.77): a skipped include is its setup's no, unless something of the setup was accepted.
    fn declined(&self) -> BTreeMap<&SetupId, &str> {
        let includes = || {
            self.proposals.iter().filter_map(|((p, _), yes)| match p {
                Proposal::Include(setup) => Some((setup, *yes)),
                Proposal::GitHook | Proposal::Block => None,
            })
        };
        let mut out: BTreeMap<&SetupId, &str> =
            includes().filter(|(_, yes)| !yes).map(|(setup, _)| (setup, DECLINED)).collect();
        for (setup, answer) in &self.setups {
            if let SetupAnswer::Declined(reason) = answer {
                out.insert(setup, reason);
            }
        }
        let accepted = self.setups.iter().filter(|(_, a)| matches!(a, SetupAnswer::Accepted(_))).map(|(s, _)| s);
        for setup in includes().filter(|(_, yes)| *yes).map(|(setup, _)| setup).chain(accepted) {
            out.remove(setup);
        }
        out
    }
}

/// What every round of one apply answered and did, said once at its end (10.74).
#[derive(Debug, Default)]
pub(super) struct Totals {
    /// What the person answered.
    pub(super) answers: Answers,
    /// The declined setups already recorded in forge.yaml.
    recorded: BTreeSet<SetupId>,
    /// The change set's changes written.
    written: usize,
    /// The project's files this apply wrote, edited or deleted, the machine's and this person's aside (10.74).
    pub(super) to_commit: Vec<String>,
    /// Active rules not enforced here, as the last round planned them (10.76).
    pub(super) not_enforced: usize,
    /// What a round left to the person, said once however many rounds find it (05.80).
    told: BTreeSet<String>,
    /// The setups run, as they are shown: one found open again as it was changed nothing (05.80).
    pub(super) run: BTreeSet<String>,
    /// The setups whose last run failed (05.75).
    pub(super) failed: BTreeSet<SetupId>,
    /// Whether something wanted was left undone: a consent nobody could give, a block left in place.
    pub(super) undone: bool,
}

impl Totals {
    /// Tells the person `line` unless an earlier round did.
    pub(super) fn tell_once(&mut self, ctx: &Context<'_>, line: String) {
        if !self.told.contains(&line) {
            ctx.out.tell(&line);
            self.told.insert(line);
        }
    }

    /// Counts what a write made, this apply's or a stopped one's (10.90).
    pub(super) fn made(&mut self, made: &Made, bases: &Bases) {
        self.written += made.changes.len();
        if bases.level() == Level::Project {
            let shared = made.changes.iter().filter(|(_, audience)| *audience == Audience::Shared);
            self.to_commit.extend(shared.map(|(path, _)| path.to_string()));
            if made.record {
                self.to_commit.push(bases.shared_record_path().to_string());
            }
        }
    }

    /// The setups declined since the last call, to record in forge.yaml (05.77).
    pub(super) fn newly_declined(&mut self) -> Vec<Entry> {
        let new: Vec<(SetupId, String)> = self
            .answers
            .declined()
            .into_iter()
            .filter(|(setup, _)| !self.recorded.contains(*setup))
            .map(|(setup, reason)| (setup.clone(), reason.to_owned()))
            .collect();
        self.recorded.extend(new.iter().map(|(setup, _)| setup.clone()));
        new.into_iter().map(|(setup, reason)| Entry::declined(&setup, reason)).collect()
    }

    /// Whether anything was written.
    pub(super) fn wrote(&self) -> bool {
        self.written > 0 || !self.to_commit.is_empty()
    }

    /// How the apply exits once the rounds ended so.
    pub(super) fn exit(&self, ended: Ending) -> Exit {
        Exit::no_when(ended == Ending::Stopped || self.undone || !self.failed.is_empty())
    }

    /// 10.74, or that nothing was to write; `ended`: how the rounds ended, `None` on an error.
    pub(super) fn say(&self, ctx: &Context<'_>, flags: ApplyFlags, base: &Path, ended: Option<Ending>) {
        let to_commit = as_git_names(ctx, base, &self.to_commit);
        if self.written == 0 && to_commit.is_empty() {
            if ended.is_some_and(|e| self.exit(e) == Exit::Done) && !flags.dry_run {
                ctx.out.tell("up to date");
            }
            return;
        }
        let mut summary = format!("applied {} change(s)", self.written);
        if !to_commit.is_empty() {
            summary.push_str(&format!("; to commit: {}", to_commit.join(", ")));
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

/// The files at `paths` (from the project's root) git takes into a commit, each once, in order: where links lead them,
/// as git knows no path through one, named from the project's root (10.74).
fn as_git_names(ctx: &Context<'_>, project: &Path, paths: &[String]) -> Vec<String> {
    let git = &ctx.world.git;
    let Ok(top) = git.toplevel(project) else { return Vec::new() };
    let (top, project) = (physically(&top), physically(project));
    let from_top = |path: &String| relative_to(&top, &physically(&project.join(path)));
    let mut real: Vec<String> = paths.iter().filter_map(from_top).collect();
    real.sort();
    real.dedup();
    let at = relative_to(&top, &project).unwrap_or_default();
    git.repo(&top).not_ignored(real).iter().map(|path| seen_from(&at, path)).collect()
}
