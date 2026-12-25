//! Writing a change set as apply and remove both do: consent for shared changes (10.7, 10.8, 10.65), stuck
//! changes (10.5, 10.64), the write itself and how it ended (10.12).

use std::collections::BTreeSet;

use forge_apply::journal::Settled;
use forge_apply::setup::{Run, SetupProposal};
use forge_apply::{
    ArtifactPath, Bases, ChangeSet, Consent, Force, Kept, Made, Notice, Stale, WriteError, journal, write,
};
use forge_check::command_line;
use forge_core::PROGRAM;

use crate::context::Context;
use crate::exit::AppError;
use crate::port::{Question, Reply, Terminal};
use crate::report::sources::{change_line, change_lines};

/// At most this many plans in a row, each found stale when its turn to write came (10.95).
pub(crate) const PLANS: usize = 3;

/// How a write ended for the person.
pub(crate) enum Outcome {
    /// Written.
    Written(Made),
    /// It ended before its end, which was said: what it wrote before; the command exits 1.
    Unfinished(Made),
    /// Nothing was written: what it was planned on changed, it is to be planned again.
    Stale(Stale),
}

/// The changes' unified diffs, as `forge diff` prints them.
pub(crate) fn diffs(cs: &ChangeSet) -> String {
    change_lines(cs).into_iter().map(|c| c.diff).collect()
}

/// `forge diff`'s text of a change set (11.23): its diffs, then its drift.
pub(crate) fn diff_text(cs: &ChangeSet) -> String {
    crate::report::diff_text(change_lines(cs).into_iter().map(|c| c.diff), cs.drift().iter().map(ToString::to_string))
}

/// A setup's proposal as shown before it is asked: its changes as a diff, then what it runs and deletes.
pub(crate) fn setup_text(p: &SetupProposal) -> String {
    let diffs = p.files.iter().map(|f| change_line(&f.change).diff);
    diffs.chain(runs(p).map(|r| format!("{r}\n"))).collect()
}

/// What a setup does after its edits, in order: `$ <command line>`, `delete <file>`.
pub(crate) fn runs(p: &SetupProposal) -> impl Iterator<Item = String> {
    p.runs.iter().map(|run| match run {
        Run::Command(c) => format!("$ {}", command_line(&c.unit, &format!("{} {}", c.tool, c.op))),
        Run::Delete(d) => format!("delete {}", d.path),
    })
}

/// Whether the person accepts: `given` when a flag says yes already, else their answer to `question` at the
/// terminal; `None` when there is nobody to ask.
pub(crate) fn accepts(ctx: &Context<'_>, given: bool, question: &str) -> Option<bool> {
    if given {
        return Some(true);
    }
    match ctx.prompt.terminal() {
        Terminal::Attended => Some(ctx.prompt.ask(&Question::YesNo(question)) == Reply::Yes),
        Terminal::Absent => None,
    }
}

/// The person ended the command (10.8); `wrote`: it had written something before.
pub(crate) fn cancelled(ctx: &Context<'_>, wrote: bool) {
    ctx.out.tell(if wrote { "cancelled; nothing more is written" } else { "cancelled; nothing written" });
}

/// The files of `cs` needing a yes (10.7) that no earlier one covers.
pub(crate) fn unconfirmed(cs: &ChangeSet, confirmed: &BTreeSet<ArtifactPath>) -> Vec<ArtifactPath> {
    let needs = cs.changes().iter().filter(|c| c.consent == Consent::Confirm && !confirmed.contains(&c.path));
    needs.map(|c| c.path.clone()).collect()
}

/// How the changes needing a yes were answered.
pub(crate) enum Confirmed {
    /// Go on.
    Yes,
    /// No (10.8).
    No,
    /// Nobody is there to ask, which was said (10.7).
    Unasked,
}

/// Asks for the changes needing a yes (10.7), those `confirmed` covers aside, which it adds to: `--yes` gives it; without
/// a terminal the question is the error line.
pub(crate) fn confirm(
    ctx: &Context<'_>,
    cs: &ChangeSet,
    confirmed: &mut BTreeSet<ArtifactPath>,
    yes: bool,
    verb: &str,
) -> Result<Confirmed, AppError> {
    let files = unconfirmed(cs, confirmed);
    if files.is_empty() || yes {
        return Ok(Confirmed::Yes);
    }
    let names: Vec<String> = files.iter().map(ToString::to_string).collect();
    let question = format!("{verb} {}?", names.join(", "));
    // 10.7: the diff of what needs the yes comes first.
    let needing = change_lines(cs).into_iter().zip(cs.changes()).filter(|(_, c)| files.contains(&c.path));
    ctx.out.print(&needing.map(|(l, _)| l.diff).collect::<String>())?;
    Ok(match accepts(ctx, yes, &question) {
        Some(true) => {
            confirmed.extend(files);
            Confirmed::Yes
        }
        Some(false) => Confirmed::No,
        None => {
            ctx.out.tell(&format!("{question} Re-run with --yes to confirm non-interactively."));
            Confirmed::Unasked
        }
    })
}

/// The lines of the notices a change set leaves for the person (manual includes, blocks left in place).
pub(crate) fn notice_lines(cs: &ChangeSet) -> Vec<String> {
    cs.notices()
        .iter()
        .map(|n| match n {
            Notice::ByHand { file, what, line } => format!("{file}: {what} by hand: {line}"),
            Notice::AlreadyThere { file, keys } => {
                let keys: Vec<String> = keys.iter().map(ToString::to_string).collect();
                format!(
                    "{file}: no record says who wrote {}, there already: {PROGRAM} remove leaves them",
                    keys.join(", ")
                )
            }
            Notice::BlockLeft(file) => {
                format!("{file}: forge's block markers are gone; the block is left in place, remove it by hand")
            }
        })
        .collect()
}

/// Settles what an earlier apply or remove that was stopped left (10.90, 10.91), and says it; a preview only says it is
/// there. What that one made was never told: the caller tells it.
pub(crate) fn settle_stopped(ctx: &Context<'_>, bases: &Bases, preview: bool) -> Result<Option<Settled>, AppError> {
    if preview {
        if journal::is_left(bases) {
            ctx.out.tell(&format!(
                "an earlier apply or remove was stopped before it was done: the next {PROGRAM} apply settles it"
            ));
        }
        return Ok(None);
    }
    let settled = journal::settle(ctx.world, bases)?;
    if let Some(settled) = &settled {
        ctx.out.tell(&settled.said);
    }
    Ok(settled)
}

/// Writes `cs` (stuck changes stop it without `force`, listed with their drift and diff, 10.5).
pub(crate) fn write_changes(
    ctx: &Context<'_>,
    bases: &Bases,
    cs: &ChangeSet,
    force: bool,
) -> Result<Outcome, AppError> {
    let force = if force { Force::Yes } else { Force::No };
    let error = match write(ctx.world, cs, bases, force) {
        Ok(made) => {
            if cs.record_before().shared == Kept::InConflict && bases.shared_record().is_file() {
                let record = bases.shared_record_path();
                ctx.out.tell(&format!("{record} was in conflict: it is made again from what both sides record"));
            }
            return Ok(Outcome::Written(made));
        }
        Err(e) => e,
    };
    let said = error.to_string();
    let made = match error {
        WriteError::Stale(stale) => return Ok(Outcome::Stale(stale)),
        WriteError::Journal(e) => return Err(e.into()),
        WriteError::Unfinished { made, .. } => made,
        WriteError::Stopped { stuck } => {
            let mut text = String::new();
            for d in cs.drift().iter().filter(|d| stuck.contains(d.file())) {
                text.push_str(&format!("{d}\n"));
            }
            for (line, _) in change_lines(cs).into_iter().zip(cs.changes()).filter(|(_, c)| stuck.contains(&c.path)) {
                text.push_str(&line.diff);
            }
            ctx.out.print(&text)?;
            Made::default()
        }
    };
    ctx.out.tell(&said);
    Ok(Outcome::Unfinished(made))
}
