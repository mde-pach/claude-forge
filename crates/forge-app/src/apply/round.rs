//! One round of apply: the change set's proposals, consent, the write, the setups, provisioning, the notes.

use std::collections::BTreeMap;

use forge_apply::setup::{Command, SetupProposal, accept};
use forge_apply::{Audience, Change, ChangeSet, Consent, Proposal};
use forge_core::ids::SetupId;

use super::tour::{Stands, file_steps};
use super::{ApplyFlags, DecidedEntry, Round, Totals, print_notes, provision, say_drift};
use crate::analysis::Analysis;
use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::forge_yaml::{DECLINED, Entry};
use crate::port::{Question, Reply, StepAnswer, Terminal, Tour};
use crate::project::Target;
use crate::writing::{Outcome, confirm, diff_text, notice_lines, write_changes};

/// What the person answered in one round.
#[derive(Default)]
struct Answers {
    /// The setups declined, each with its reason.
    declined: Vec<DecidedEntry>,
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

    /// Asks to accept a setup's proposal, an include or a pack's setup (05.70–05.72): a no turns the setup off with
    /// the reason asked (05.77); without a terminal or `--yes` the setup is said incomplete. `None`: not asked.
    fn setup(
        &mut self,
        ctx: &Context<'_>,
        flags: ApplyFlags,
        (setup, title, what): (&SetupId, &str, &str),
        question: &str,
    ) -> Option<bool> {
        let answer = propose(ctx, flags, true, question);
        match answer {
            Some(true) => {}
            Some(false) => {
                let reason = match ctx.prompt.ask(&Question::Line("Why decline it? (empty: declined at forge apply)")) {
                    Reply::Text(t) if !t.trim().is_empty() => t.trim().to_owned(),
                    _ => DECLINED.to_owned(),
                };
                self.declined.push(DecidedEntry { entry: Entry::Off(setup.to_string(), reason), personal_too: false });
            }
            None => ctx.out.tell(&format!("the project's {title} setup is incomplete; re-run with --yes to {what}")),
        }
        answer
    }

    /// Whether the person accepts the proposal of change `c`: the commit check or an include setup.
    fn proposal(&mut self, ctx: &Context<'_>, flags: ApplyFlags, a: &Analysis<'_, '_, '_>, c: &Change) -> bool {
        if let (Some(t), Consent::Proposal(p)) = (&self.toured, &c.consent) {
            let yes = flags.pre_commit && matches!(p, Proposal::GitHook | Proposal::Block)
                || t.proposals.get(p).copied().unwrap_or(false);
            // A skipped include is its setup declined (05.77).
            if let (false, Proposal::Include(setup)) = (yes, p) {
                let entry = Entry::Off(setup.to_string(), DECLINED.to_owned());
                self.declined.push(DecidedEntry { entry, personal_too: false });
            }
            return yes;
        }
        match &c.consent {
            // The commit check: `--yes` accepts git's hook, never a hook manager's block.
            Consent::Proposal(p @ (Proposal::GitHook | Proposal::Block)) => {
                let hook = *p == Proposal::GitHook;
                let at = if hook { "(git's pre-commit hook)".to_owned() } else { format!("in {}", c.path) };
                flags.pre_commit
                    || propose(ctx, flags, hook, &format!("Check commits with claude-forge check --changed {at}?"))
                        .unwrap_or(false)
            }
            Consent::Proposal(Proposal::Include(setup)) => {
                let what = format!("add forge's include to {}", c.path);
                let title =
                    a.plan.facts().catalog().setup(setup).map_or_else(|| setup.to_string(), |s| s.title.clone());
                let question = format!("Add forge's include to {}?", c.path);
                let answer = self.setup(ctx, flags, (setup, &title, &what), &question);
                self.unanswered |= answer.is_none();
                answer == Some(true)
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

/// Asks to accept a proposal; `None`: not asked (no terminal, no `--yes`).
fn propose(ctx: &Context<'_>, flags: ApplyFlags, yes_accepts: bool, question: &str) -> Option<bool> {
    if flags.dry_run {
        return Some(false);
    }
    if yes_accepts && flags.yes {
        return Some(true);
    }
    match ctx.prompt.terminal() {
        Terminal::Attended => Some(ctx.prompt.ask(&Question::YesNo(question)) == Reply::Yes),
        Terminal::Absent => None,
    }
}

fn command_line(Command { unit, tool, op }: &Command) -> String {
    if unit.is_empty() { format!("{tool} {op}") } else { format!("{tool} {op} (in {unit})") }
}

/// A setup's proposal as shown before it is asked: its changes as a diff, then its commands.
pub(super) fn shown(p: &SetupProposal) -> String {
    let diffs = p
        .changes
        .iter()
        .map(|c| crate::report::unified::unified(&c.path.to_string(), c.before.as_deref(), c.after.text()));
    let commands = p.commands.iter().map(|cmd| format!("$ {}\n", command_line(cmd)));
    diffs.chain(commands).collect()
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
    Ok(match write_changes(ctx, &a.opened.bases, cs, flags.force)? {
        Outcome::Written(w) => {
            totals.written += w.changes;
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
        let p = if accepted_any && is_stale(a, p) {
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
        let id = p.setup.to_string();
        let accepted = if let Some(t) = &answers.toured {
            // 10.83: the tour's answer, this round's or an earlier one's.
            match t.setups.get(&id) {
                Some(Ok(())) => true,
                Some(Err(reason)) => {
                    let entry = Entry::Off(id.clone(), reason.clone());
                    answers.declined.push(DecidedEntry { entry, personal_too: false });
                    false
                }
                None => totals.setup_answers.get(&id).copied().unwrap_or(false),
            }
        } else {
            if flags.asks(ctx) {
                ctx.out.print(&shown(p))?;
            }
            let what = p.what.join(", ");
            answers.setup(ctx, flags, (&p.setup, &p.title, &what), &format!("{}?", p.question())) == Some(true)
        };
        totals.setup_answers.entry(id).or_insert(accepted);
        if !accepted {
            continue;
        }
        match accept(p, &a.opened.bases, a.runner) {
            Ok(files) => {
                accepted_any = true;
                totals.to_commit.extend(files.iter().map(ToString::to_string));
            }
            Err(f) => ctx.out.tell(&f.to_string()),
        }
    }
    Ok(accepted_any)
}

/// Whether a proposal was made on files that have changed since.
fn is_stale(a: &Analysis<'_, '_, '_>, p: &SetupProposal) -> bool {
    p.changes.iter().any(|c| std::fs::read_to_string(a.opened.bases.abs(&c.path)).ok() != c.before)
}

/// One round: the change set's proposals, consent, the write, the setups, provisioning, the notes.
pub(super) fn round(
    ctx: &Context<'_>,
    flags: ApplyFlags,
    a: Analysis<'_, '_, '_>,
    first: bool,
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
        let steps = file_steps(&a, &a.prepared.changes, flags.pre_commit, &totals.setup_answers);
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
                        toured.proposals.insert(p, yes);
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
        answers.toured = Some(toured);
    }
    let cs = answers.consented(ctx, flags, &a);
    if first && cs.is_up_to_date() && a.setups.is_empty() {
        say_drift(ctx, &cs);
        provision(ctx, &a, tour);
        print_notes(ctx, &a);
        if !answers.unanswered {
            ctx.out.tell("up to date");
        }
        let exit = Exit::no_when(answers.unanswered);
        return Ok(answers.ended(exit));
    }
    let toured = answers.toured.is_some();
    if let Some(exit) = write(ctx, flags, &a, &cs, (totals, toured))? {
        return Ok(answers.ended(exit));
    }
    say_drift(ctx, &cs);
    for line in notice_lines(&cs) {
        if totals.told.insert(line.clone()) {
            ctx.out.tell(&line);
        }
    }
    totals.to_commit.extend(cs.changes().iter().filter(|c| c.audience == Audience::Shared).map(|c| c.path.to_string()));
    // A setup proposed on the files as they were before this round's write (a config the include just created) is
    // proposed again from the new state; an accepted setup plans again too (05.80).
    // 05.80: a round that plans again installs what its own plan needs first, and says so; the next installs
    // only what its plan adds (the tour shows the last round's)
    let stale = a.setups.iter().any(|p| is_stale(&a, p));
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
