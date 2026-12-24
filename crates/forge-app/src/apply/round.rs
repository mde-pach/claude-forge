//! One round of apply: the change set's proposals, consent, the write, the setups, provisioning, the notes.

use std::collections::BTreeMap;

use forge_apply::setup::accept;
use forge_apply::{Audience, Change, ChangeSet, Consent, Proposal};

use super::tour::{Stands, file_steps};
use super::{ApplyFlags, Round, Totals, print_notes, provision, say_drift};
use crate::analysis::Analysis;
use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::forge_yaml::{DECLINED, Entry};
use crate::port::{StepAnswer, Tour};
use crate::project::Target;
use crate::writing::{Outcome, confirm, diff_text, notice_lines, setup_text, write_changes};

/// What the person answered in one round.
#[derive(Default)]
struct Answers {
    /// The setups declined, each with its reason.
    declined: Vec<Entry>,
    /// A confirmation was needed without a terminal (11.31): the round ends with 1.
    unanswered: bool,
    /// The tour's answers for this round (10.83); `None` without the tour.
    toured: Option<Toured>,
}

/// The Your files stage's answers of one round.
#[derive(Default)]
struct Toured {
    /// Cancel was chosen at Forge's files (10.8).
    cancelled: bool,
    proposals: BTreeMap<Proposal, bool>,
    /// Each setup answered, with a skip's reason.
    setups: BTreeMap<String, Result<(), String>>,
}

impl Answers {
    fn ended(self, exit: Exit) -> Round {
        Round::Ended { exit, declined: self.declined }
    }

    /// Whether the person accepts the proposal of change `c`: the commit check or an include setup.
    fn proposal(&mut self, ctx: &Context<'_>, flags: ApplyFlags, a: &Analysis<'_, '_, '_>, c: &Change) -> bool {
        if let (Some(t), Consent::Proposal(p)) = (&self.toured, &c.consent) {
            let yes = flags.pre_commit && matches!(p, Proposal::GitHook | Proposal::Block)
                || t.proposals.get(p).copied().unwrap_or(false);
            // A skipped include is its setup declined (05.77).
            if let (false, Proposal::Include(setup)) = (yes, p) {
                self.declined.push(Entry::declined(setup, DECLINED.to_owned()));
            }
            return yes;
        }
        match &c.consent {
            // The commit check: `--yes` accepts git's hook, never a hook manager's block.
            Consent::Proposal(Proposal::GitHook) => flags.pre_commit || flags.yes,
            Consent::Proposal(Proposal::Block) => flags.pre_commit,
            Consent::Proposal(Proposal::Include(setup)) => {
                let title =
                    a.plan.facts().catalog().setup(setup).map_or_else(|| setup.to_string(), |s| s.title.clone());
                let accepted = unasked(ctx, flags, &title, &format!("add forge's include to {}", c.path));
                self.unanswered |= !accepted;
                accepted
            }
            _ => true,
        }
    }

    /// The change set without the proposals the person did not accept, each proposal asked once.
    fn consented(&mut self, ctx: &Context<'_>, flags: ApplyFlags, a: &Analysis<'_, '_, '_>) -> ChangeSet {
        let cs = &a.prepared.changes;
        let mut keep: BTreeMap<Proposal, bool> = BTreeMap::new();
        for c in cs.changes() {
            if let Consent::Proposal(p) = &c.consent
                && !keep.contains_key(p)
            {
                let accepted = self.proposal(ctx, flags, a, c);
                keep.insert(p.clone(), accepted);
            }
        }
        cs.clone().retain(|c| match &c.consent {
            Consent::Proposal(p) => keep.get(p).copied().unwrap_or(false),
            _ => true,
        })
    }
}

/// Whether a setup's proposal, an include or a pack's setup, is accepted without the tour: with `--yes` (05.71);
/// else nobody is there to ask, and the setup is said incomplete (05.72).
fn unasked(ctx: &Context<'_>, flags: ApplyFlags, title: &str, what: &str) -> bool {
    if !flags.yes {
        ctx.out.tell(&format!("the project's {title} setup is incomplete; re-run with --yes to {what}"));
    }
    flags.yes
}

/// Writes the change set once confirmed (a record-only change, its version keys (12.40), too); the exit when the
/// round ends there.
fn write(
    ctx: &Context<'_>,
    flags: ApplyFlags,
    a: &Analysis<'_, '_, '_>,
    cs: &ChangeSet,
    (totals, toured): (&mut Totals, bool),
) -> Result<Option<Exit>, AppError> {
    if cs.is_up_to_date() {
        return Ok(None);
    }
    if let Some(exit) = confirm(ctx, cs, flags.yes || toured, "Write forge's entries to")? {
        return Ok(Some(exit));
    }
    let bases = &a.opened.bases;
    let recorded = || forge_core::fs::read_optional_text(&bases.shared_record());
    let before = recorded()?;
    Ok(match write_changes(ctx, bases, cs, flags.force)? {
        Outcome::Written(w) => {
            totals.written += w.changes;
            if flags.target != Target::User {
                let shared = cs.changes().iter().filter(|c| c.audience == Audience::Shared);
                totals.to_commit.extend(shared.map(|c| c.path.to_string()));
                if recorded()? != before {
                    totals.to_commit.push(bases.shared_record_path().to_string());
                }
            }
            None
        }
        Outcome::Ended(exit) => Some(exit),
    })
}

/// Setups (05.66–05.80), project level only: each proposed, the accepted ones run; whether any was accepted.
fn setups(
    ctx: &Context<'_>,
    flags: ApplyFlags,
    a: &Analysis<'_, '_, '_>,
    answers: &mut Answers,
    totals: &mut Totals,
) -> Result<bool, AppError> {
    let mut accepted_any = false;
    for p in a.setups.iter().filter(|_| flags.target != Target::User) {
        // 05.74: a setup accepted before this one changed files it edits: it is proposed again on them as they are
        let fresh;
        let p = if accepted_any && p.is_stale(&a.opened.bases) {
            match a.propose_again(&p.setup) {
                Some(again) => {
                    fresh = again;
                    &fresh
                }
                None => continue,
            }
        } else {
            p
        };
        let shown = format!("{}: {}\n{}", p.setup, p.question(), setup_text(p));
        if totals.accepted.contains(&shown) {
            continue;
        }
        let id = p.setup.to_string();
        let accepted = if let Some(t) = &answers.toured {
            // 10.83: the tour's answer, this round's or an earlier one's.
            match t.setups.get(&id) {
                Some(Ok(())) => true,
                Some(Err(reason)) => {
                    answers.declined.push(Entry::declined(&p.setup, reason.clone()));
                    false
                }
                None => totals.setup_answers.get(&id).copied().unwrap_or(false),
            }
        } else {
            unasked(ctx, flags, &p.title, &p.what.join(", "))
        };
        totals.setup_answers.entry(id).or_insert(accepted);
        if !accepted {
            continue;
        }
        totals.accepted.insert(shown);
        match accept(ctx.world, p, &a.opened.bases, a.runner) {
            Ok(files) => {
                accepted_any = true;
                totals.to_commit.extend(files.iter().map(ToString::to_string));
            }
            Err(f) => totals.tell_once(ctx, f.to_string()),
        }
    }
    Ok(accepted_any)
}

/// One round: the change set's proposals, consent, the write, the setups, provisioning, the notes.
pub(super) fn round(
    ctx: &Context<'_>,
    flags: ApplyFlags,
    a: Analysis<'_, '_, '_>,
    (totals, mut tour): (&mut Totals, Option<&mut (dyn Tour + '_)>),
) -> Result<Round, AppError> {
    let mut answers = Answers::default();
    if flags.dry_run {
        // 10.58: what `forge diff` prints.
        ctx.out.print(&diff_text(&a.prepared.changes))?;
        return Ok(answers.ended(Exit::Done));
    }
    if flags.asks(ctx) {
        // 10.76: the report's own count, audits as this apply's plan judges them.
        let report = crate::status::report_of(&a, crate::status::HookNotes::Leave, &crate::audit::run(&a))?;
        totals.not_enforced = report.not_enforced();
    }
    if let Some(t) = tour.as_deref_mut() {
        let steps = file_steps(&a, &a.prepared.changes, flags.pre_commit, totals);
        let mut toured = Toured::default();
        if !steps.is_empty() {
            let shown: Vec<_> = steps.iter().map(|(s, _)| s.clone()).collect();
            let Some(replies) = t.files(&shown) else {
                return Ok(Round::Cancelled);
            };
            for ((_, stands), reply) in steps.into_iter().zip(replies) {
                let yes = reply == StepAnswer::Yes;
                match stands {
                    Stands::Write => toured.cancelled = !yes,
                    Stands::Proposal(p) => {
                        totals.proposal_answers.insert(p, yes);
                    }
                    Stands::Setup(id) => {
                        let answer = match reply {
                            StepAnswer::Yes => Ok(()),
                            StepAnswer::No(reason) => {
                                Err(reason.filter(|r| !r.trim().is_empty()).unwrap_or_else(|| DECLINED.to_owned()))
                            }
                        };
                        toured.setups.insert(id, answer);
                    }
                }
            }
        }
        if toured.cancelled {
            return Ok(Round::Cancelled);
        }
        // 10.83: a proposal keeps its answer, this round's or an earlier one's.
        toured.proposals.clone_from(&totals.proposal_answers);
        answers.toured = Some(toured);
    }
    let cs = answers.consented(ctx, flags, &a);
    let toured = answers.toured.is_some();
    if let Some(exit) = write(ctx, flags, &a, &cs, (totals, toured))? {
        return Ok(answers.ended(exit));
    }
    say_drift(ctx, &cs, totals);
    for line in notice_lines(&cs) {
        totals.tell_once(ctx, line);
    }
    // A setup proposed on the files as they were before this round's write (a config the include just created) is
    // proposed again from the new state; an accepted setup plans again too (05.80).
    // 05.80: a round that plans again installs what its own plan needs first, and says so; the next installs
    // only what its plan adds (the tour shows the last round's)
    let stale = a.setups.iter().any(|p| p.is_stale(&a.opened.bases));
    if stale && !cs.is_up_to_date() {
        provision(ctx, &a, None);
        return Ok(Round::Again { declined: answers.declined });
    }
    let accepted_any = setups(ctx, flags, &a, &mut answers, totals)?;
    let exit = if answers.unanswered { Exit::No } else { Exit::no_when(cs.leaves_blocks()) };
    if accepted_any && exit == Exit::Done {
        provision(ctx, &a, None);
        return Ok(Round::Again { declined: answers.declined });
    }
    provision(ctx, &a, tour);
    print_notes(ctx, &a);
    Ok(answers.ended(exit))
}
