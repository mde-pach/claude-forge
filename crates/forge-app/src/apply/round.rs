//! One round of apply: the change set's proposals, consent, the write, the setups, provisioning, the notes.

use forge_apply::setup::{Accepted, Run, SetupProposal, accept};
use forge_apply::{Change, ChangeSet, Consent, Proposal, Stale};

use super::totals::Totals;
use super::tour::{Asks, file_steps};
use super::{ApplyFlags, Ending, Round, print_notes, provision};
use crate::analysis::Analysis;
use crate::context::Context;
use crate::exit::AppError;
use crate::port::Tour;
use crate::project::Target;
use crate::report::sources::Sources;
use crate::writing::{Outcome, cancelled, confirm, diff_text, notice_lines, setup_text, write_changes};

/// Asks the tour for what no answer covers yet (10.83); whether the person goes on.
fn ask(tour: &mut (dyn Tour + '_), a: &Analysis<'_, '_>, totals: &mut Totals) -> bool {
    let (steps, asks): (Vec<_>, Vec<Asks>) = file_steps(a, &totals.answers).into_iter().unzip();
    if steps.is_empty() {
        return true;
    }
    tour.files(&steps).is_some_and(|replies| totals.answers.take(asks.into_iter().zip(replies).collect()))
}

/// The answers the flags give to the change set's proposals: `--yes` to every one but a hook manager's block,
/// `--pre-commit` to the commit check.
fn answered_by_flags(flags: ApplyFlags, cs: &ChangeSet, totals: &mut Totals) {
    for (p, files) in cs.proposals() {
        let yes = match p {
            Proposal::GitHook => flags.pre_commit || flags.yes,
            Proposal::Block => flags.pre_commit,
            Proposal::Include(_) => flags.yes,
        };
        if yes {
            totals.answers.answer(&p, files, true);
        }
    }
}

/// The change set without the changes a proposal of which is not accepted. Without the tour nobody is there to ask for
/// an include: its setup is said incomplete (05.72).
fn consented(ctx: &Context<'_>, a: &Analysis<'_, '_>, toured: bool, totals: &mut Totals) -> ChangeSet {
    let cs = &a.prepared.changes;
    for (p, mut files) in cs.proposals() {
        files.retain(|file| totals.answers.proposal(&p, file).is_none());
        if let (Proposal::Include(setup), false, false) = (&p, toured, files.is_empty()) {
            let title =
                a.level.plan.facts().catalog().setup(setup).map_or_else(|| setup.to_string(), |s| s.label.clone());
            let files: Vec<String> = files.iter().map(ToString::to_string).collect();
            incomplete(ctx, &title, &format!("add forge's include to {}", files.join(", ")), totals);
            totals.undone = true;
        }
    }
    cs.clone().retain(|c| match &c.consent {
        Consent::Proposed(all) => all.iter().all(|p| totals.answers.proposal(p, &c.path) == Some(true)),
        Consent::Confirm | Consent::None => true,
    })
}

/// Says that a setup is left open, as nobody is there to accept it (05.72).
fn incomplete(ctx: &Context<'_>, title: &str, what: &str, totals: &mut Totals) {
    totals.tell_once(ctx, format!("the project's {title} setup is incomplete; re-run with --yes to {what}"));
}

/// Writes the change set once confirmed (a record-only change, its version keys (12.40), too); how the round ends when
/// it ends there.
fn write(
    ctx: &Context<'_>,
    flags: ApplyFlags,
    a: &Analysis<'_, '_>,
    cs: &ChangeSet,
    totals: &mut Totals,
) -> Result<Option<Round>, AppError> {
    if cs.is_up_to_date() {
        return Ok(None);
    }
    let given = (flags.yes, totals.wrote());
    if !confirm(ctx, cs, &mut totals.answers.confirmed, given, "Write forge's entries to")? {
        return Ok(Some(Round::Ended(Ending::Stopped)));
    }
    let bases = &a.opened.bases;
    Ok(match write_changes(ctx, bases, cs, flags.force)? {
        Outcome::Written(made) => {
            totals.made(&made, bases);
            None
        }
        Outcome::Unfinished(made) => {
            totals.made(&made, bases);
            Some(Round::Ended(Ending::Stopped))
        }
        Outcome::Stale(stale) => Some(Round::Stale(stale)),
    })
}

/// What a round's setups came to.
enum Ran {
    /// None was run, or none changed anything.
    Nothing,
    /// One was run: plan again (05.80).
    Changed,
    /// A file one was proposed on changed (10.95).
    Stale(Stale),
}

/// The proposal `p` on the files as they are: a setup accepted before it changed files it edits (`ran`), or ran a
/// command (`commanded`), which may have installed what it asks (05.74). `None` when it has nothing left to do.
fn as_it_is_now(a: &Analysis<'_, '_>, p: &SetupProposal, ran: &Ran, commanded: bool) -> Option<SetupProposal> {
    if commanded || matches!(ran, Ran::Changed) && p.stale(&a.opened.bases).is_some() {
        a.propose_again(&p.setup)
    } else {
        Some(p.clone())
    }
}

/// Setups (05.66–05.80), project level only: the accepted ones run.
fn setups(
    ctx: &Context<'_>,
    flags: ApplyFlags,
    a: &Analysis<'_, '_>,
    toured: bool,
    totals: &mut Totals,
) -> Result<Ran, AppError> {
    let (mut ran, mut commanded) = (Ran::Nothing, false);
    for p in a.setups.iter().filter(|_| flags.target != Target::User) {
        let Some(p) = as_it_is_now(a, p, &ran, commanded) else { continue };
        let shown = format!("{}: {}\n{}", p.setup, p.question(), setup_text(&p));
        if totals.run.contains(&shown) {
            continue;
        }
        if !flags.yes && totals.answers.setup(&p) != Some(true) {
            if !toured {
                incomplete(ctx, &p.title, &p.what.join(", "), totals);
            }
            continue;
        }
        commanded |= p.runs.iter().any(|run| matches!(run, Run::Command(_)));
        match accept(ctx.world, &p, &a.opened.bases, a.level) {
            Ok(Accepted::Changed(files)) => {
                ran = Ran::Changed;
                totals.failed.remove(&p.setup);
                totals.to_commit.extend(files.iter().map(ToString::to_string));
            }
            Ok(Accepted::Stale(stale)) => return Ok(Ran::Stale(stale)),
            Err(f) => {
                totals.failed.insert(p.setup.clone());
                totals.tell_once(ctx, f.to_string());
            }
        }
        totals.run.insert(shown);
    }
    Ok(ran)
}

/// One round: the change set's proposals, consent, the write, the setups, provisioning, the notes.
pub(super) fn round(
    ctx: &Context<'_>,
    flags: ApplyFlags,
    a: Analysis<'_, '_>,
    (totals, mut tour): (&mut Totals, Option<&mut (dyn Tour + '_)>),
) -> Result<Round, AppError> {
    if flags.dry_run {
        // 10.58: what `forge diff` prints.
        ctx.out.print(&diff_text(&a.prepared.changes))?;
        return Ok(Round::Ended(Ending::Through));
    }
    if flags.asks(ctx) {
        // 10.76: the report's own count, audits as this apply's plan judges them.
        let sources = Sources { a: &a, notes: Vec::new(), audits: &crate::audit::run(&a) };
        totals.not_enforced = sources.rules().1.not_enforced;
    }
    let toured = tour.is_some();
    answered_by_flags(flags, &a.prepared.changes, totals);
    if let Some(t) = tour.as_deref_mut()
        && !ask(t, &a, totals)
    {
        cancelled(ctx, totals.wrote());
        return Ok(Round::Ended(Ending::Stopped));
    }
    let cs = consented(ctx, &a, toured, totals);
    if let Some(ended) = write(ctx, flags, &a, &cs, totals)? {
        return Ok(ended);
    }
    // the drift a write leaves (entries the person overrode, blocks without markers): said, never written (10.11, 10.49)
    for line in cs.drift().iter().map(ToString::to_string).chain(notice_lines(&cs)) {
        totals.tell_once(ctx, line);
    }
    totals.undone |= cs.leaves_blocks();
    // A setup proposed on the files as they were before this round's write (a config the include just created) is
    // proposed again from the new state; an accepted setup plans again too (05.80).
    // 05.80: a round that plans again installs what its own plan needs first, and says so; the next installs
    // only what its plan adds (the tour shows the last round's)
    let wrote_under = !cs.is_up_to_date() && a.setups.iter().any(|p| p.stale(&a.opened.bases).is_some());
    // one no among the proposals of a file held back the others: with it recorded, they are proposed alone
    let answers = |c: &Change, yes| match &c.consent {
        Consent::Proposed(all) => all.iter().any(|p| totals.answers.proposal(p, &c.path) == Some(yes)),
        Consent::Confirm | Consent::None => false,
    };
    let held = a.prepared.changes.changes().iter().any(|c| answers(c, true) && answers(c, false));
    let ran = if wrote_under || held { Ran::Changed } else { setups(ctx, flags, &a, toured, totals)? };
    match ran {
        Ran::Stale(stale) => return Ok(Round::Stale(stale)),
        Ran::Changed => {
            provision(ctx, &a, None);
            return Ok(Round::Again);
        }
        Ran::Nothing => {}
    }
    provision(ctx, &a, tour);
    print_notes(ctx, &a);
    Ok(Round::Ended(Ending::Through))
}
