//! One round of apply: the change set's proposals, consent, the write, the setups, provisioning, the notes.

use std::collections::BTreeMap;

use forge_apply::setup::{Command, SetupProposal, accept};
use forge_apply::{Audience, Change, ChangeSet, Consent, Proposal};
use forge_core::ids::SetupId;

use super::{ApplyFlags, DecidedEntry, Round, Totals, print_notes, provision, say_drift};
use crate::analysis::Analysis;
use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::forge_yaml::{DECLINED, Entry};
use crate::port::{Question, Reply, Terminal};
use crate::project::Target;
use crate::writing::{Outcome, confirm, diff_text, notice_lines, write_changes};

/// What the person answered in one round.
#[derive(Default)]
struct Answers {
    /// The setups declined, each with its reason.
    declined: Vec<DecidedEntry>,
    /// A confirmation was needed without a terminal (11.31): the round ends with 1.
    unanswered: bool,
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
                let title = a.loaded.catalog.setup(setup).map_or_else(|| setup.to_string(), |s| s.title.clone());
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
fn shown(p: &SetupProposal) -> String {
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
    totals: &mut Totals,
) -> Result<Option<Exit>, AppError> {
    if cs.is_up_to_date() {
        return Ok(None);
    }
    if let Some(exit) = confirm(ctx, cs, flags.yes, "Write forge's entries to")? {
        return Ok(Some(exit));
    }
    Ok(match write_changes(ctx, &a.loaded.bases, cs, flags.force)? {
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
        if flags.asks(ctx) {
            ctx.out.print(&shown(p))?;
        }
        let what = p.what.join(", ");
        if answers.setup(ctx, flags, (&p.setup, &p.title, &what), &format!("{}?", p.question())) != Some(true) {
            continue;
        }
        match accept(p, &a.loaded.bases, a.runner) {
            Ok(files) => {
                accepted_any = true;
                totals.to_commit.extend(files.iter().map(ToString::to_string));
            }
            Err(f) => ctx.out.tell(&f.to_string()),
        }
    }
    Ok(accepted_any)
}

/// One round: the change set's proposals, consent, the write, the setups, provisioning, the notes.
pub(super) fn round(
    ctx: &Context<'_>,
    flags: ApplyFlags,
    a: Analysis<'_, '_, '_>,
    first: bool,
    totals: &mut Totals,
) -> Result<Round, AppError> {
    let mut answers = Answers::default();
    if flags.dry_run {
        // 10.58: what `forge diff` prints.
        ctx.out.print(&diff_text(&a.prepared.changes))?;
        return Ok(answers.ended(Exit::Done));
    }
    if flags.asks(ctx) {
        // 10.76: the report's own count, audits as this apply's plan judges them.
        let report = crate::status::report_of(&a, crate::status::HookNotes::Leave, &crate::audit::run(&a));
        totals.not_enforced = report.not_enforced();
    }
    let asks_here =
        a.prepared.changes.changes().iter().any(|c| matches!(c.consent, Consent::Proposal(_) | Consent::Confirm))
            || !a.setups.is_empty();
    if asks_here {
        totals.stage(ctx, flags, super::ask::YOUR_FILES);
    }
    let cs = answers.consented(ctx, flags, &a);
    if first && cs.is_up_to_date() && a.setups.is_empty() {
        say_drift(ctx, &cs);
        provision(ctx, flags, &a, totals);
        print_notes(ctx, &a);
        if !answers.unanswered {
            ctx.out.tell("up to date");
        }
        let exit = Exit::no_when(answers.unanswered);
        return Ok(answers.ended(exit));
    }
    if let Some(exit) = write(ctx, flags, &a, &cs, totals)? {
        return Ok(answers.ended(exit));
    }
    say_drift(ctx, &cs);
    for line in notice_lines(&cs) {
        ctx.out.tell(&line);
    }
    totals.to_commit.extend(cs.changes().iter().filter(|c| c.audience == Audience::Shared).map(|c| c.path.to_string()));
    // A setup proposed on the files as they were before this round's write (a config the include just created) is
    // proposed again from the new state; an accepted setup plans again too (05.80).
    let stale = a
        .setups
        .iter()
        .any(|p| p.changes.iter().any(|c| std::fs::read_to_string(a.loaded.bases.abs(&c.path)).ok() != c.before));
    if stale && !cs.is_up_to_date() {
        return Ok(Round::Again { declined: answers.declined });
    }
    let accepted_any = setups(ctx, flags, &a, &mut answers, totals)?;
    let exit = if answers.unanswered { Exit::No } else { Exit::no_when(cs.leaves_blocks()) };
    if accepted_any && exit == Exit::Done {
        return Ok(Round::Again { declined: answers.declined });
    }
    provision(ctx, flags, &a, totals);
    print_notes(ctx, &a);
    Ok(answers.ended(exit))
}
