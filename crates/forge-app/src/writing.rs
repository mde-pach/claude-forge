//! Writing a change set as apply and remove both do: consent for shared changes (10.7, 10.8, 10.65), stuck
//! changes (10.5, 10.64), the write itself and how it ended (10.12).

use forge_apply::setup::SetupProposal;
use forge_apply::{Bases, ChangeSet, Consent, Force, Notice, WriteError, Written, write};
use forge_check::command_line;

use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::port::{Question, Reply, Terminal};
use crate::report::sources::{change_line, change_lines};

/// How a write ended for the person.
pub(crate) enum Outcome {
    /// Written.
    Written(Written),
    /// Stopped before writing, or partly written; the command exits with this.
    Ended(Exit),
}

/// The changes' unified diffs, as `forge diff` prints them.
pub(crate) fn diffs(cs: &ChangeSet) -> String {
    change_lines(cs).into_iter().map(|c| c.diff).collect()
}

/// `forge diff`'s text of a change set (11.23): its diffs, then its drift.
pub(crate) fn diff_text(cs: &ChangeSet) -> String {
    crate::report::diff_text(change_lines(cs).into_iter().map(|c| c.diff), cs.drift().iter().map(ToString::to_string))
}

/// A setup's proposal as shown before it is asked: its changes as a diff, then its commands.
pub(crate) fn setup_text(p: &SetupProposal) -> String {
    let diffs = p.files.iter().map(|f| change_line(&f.change).diff);
    let commands = p.commands.iter().map(|c| format!("$ {}\n", command_line(&c.unit, &format!("{} {}", c.tool, c.op))));
    diffs.chain(commands).collect()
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

/// The person ended the command before it wrote (10.8).
pub(crate) fn cancelled(ctx: &Context<'_>) -> Exit {
    ctx.out.tell("cancelled; nothing written");
    Exit::No
}

/// Asks once for the changes needing a yes (10.7): `--yes` gives it; without a terminal the question is the error
/// line; a no cancels (10.8). `Ok(None)`: go on.
pub(crate) fn confirm(ctx: &Context<'_>, cs: &ChangeSet, yes: bool, verb: &str) -> Result<Option<Exit>, AppError> {
    let shared: Vec<String> =
        cs.changes().iter().filter(|c| c.consent == Consent::Confirm).map(|c| c.path.to_string()).collect();
    if shared.is_empty() || yes {
        return Ok(None);
    }
    let question = format!("{verb} {}?", shared.join(", "));
    // 10.7: the diff of what needs the yes comes first.
    let shown: String = change_lines(cs)
        .into_iter()
        .zip(cs.changes())
        .filter(|(_, c)| c.consent == Consent::Confirm)
        .map(|(l, _)| l.diff)
        .collect();
    ctx.out.print(&shown)?;
    Ok(match accepts(ctx, yes, &question) {
        Some(true) => None,
        Some(false) => Some(cancelled(ctx)),
        None => {
            ctx.out.tell(&format!("{question} Re-run with --yes to confirm non-interactively."));
            Some(Exit::No)
        }
    })
}

/// The lines of the notices a change set leaves for the person (manual includes, blocks left in place).
pub(crate) fn notice_lines(cs: &ChangeSet) -> Vec<String> {
    cs.notices()
        .iter()
        .map(|n| match n {
            Notice::ManualInclude { file, tool, line } => format!("{file}: add {tool}'s include by hand: {line}"),
            Notice::ManualRemoval { file, line } => format!("{file}: take forge's include out by hand: {line}"),
            Notice::BlockLeft(file) => {
                format!("{file}: forge's block markers are gone; the block is left in place, remove it by hand")
            }
        })
        .collect()
}

/// Writes `cs` (stuck changes stop it without `force`, listed with their drift and diff, 10.5).
pub(crate) fn write_changes(
    ctx: &Context<'_>,
    bases: &Bases,
    cs: &ChangeSet,
    force: bool,
) -> Result<Outcome, AppError> {
    let force = if force { Force::Yes } else { Force::No };
    match write(cs, bases, force) {
        Ok(w) => Ok(Outcome::Written(w)),
        Err(WriteError::Stopped { stuck }) => {
            let mut text = String::new();
            for d in cs.drift().iter().filter(|d| stuck.contains(d.file())) {
                text.push_str(&format!("{d}\n"));
            }
            for (line, _) in change_lines(cs).into_iter().zip(cs.changes()).filter(|(_, c)| stuck.contains(&c.path)) {
                text.push_str(&line.diff);
            }
            ctx.out.print(&text)?;
            ctx.out.tell(&WriteError::Stopped { stuck }.to_string());
            Ok(Outcome::Ended(Exit::No))
        }
        Err(e @ (WriteError::Changed { .. } | WriteError::Failed { .. })) => {
            ctx.out.tell(&e.to_string());
            Ok(Outcome::Ended(Exit::No))
        }
        Err(e @ WriteError::Record { .. }) => Err(AppError::Other(e.to_string())),
    }
}
