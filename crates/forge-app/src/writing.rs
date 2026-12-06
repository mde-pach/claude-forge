//! Writing a change set as apply and remove both do: consent for shared changes (10.7, 10.8, 10.65), stuck
//! changes (10.5, 10.64), the write itself and how it ended (10.12).

use forge_apply::{Bases, ChangeSet, Consent, Force, Notice, WriteError, Written, write};

use crate::context::Context;
use crate::exit::{AppError, Exit};
use crate::port::{Question, Reply, Terminal};
use crate::report::build::change_lines;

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
    let mut out = diffs(cs);
    let drift: Vec<String> = cs.drift().iter().map(ToString::to_string).collect();
    out.push_str(&crate::report::drift_text(&drift));
    out
}

/// Asks once for the changes needing a yes (10.7): `--yes` gives it; without a terminal the question is the error
/// line; a no cancels (10.8). `Ok(None)`: go on.
pub(crate) fn confirm(
    ctx: &Context<'_>,
    cs: &ChangeSet,
    yes: bool,
    verb: &str,
) -> Result<Option<Exit>, AppError> {
    let shared: Vec<String> = cs
        .changes()
        .iter()
        .filter(|c| c.consent == Consent::Confirm)
        .map(|c| c.path.to_string())
        .collect();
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
    match ctx.prompt.terminal() {
        Terminal::Absent => {
            ctx.out.tell(&format!(
                "{question} Re-run with --yes to confirm non-interactively."
            ));
            Ok(Some(Exit::No))
        }
        Terminal::Attended => match ctx.prompt.ask(&Question::YesNo(&question)) {
            Reply::Yes => Ok(None),
            _ => {
                ctx.out.tell("cancelled; nothing written");
                Ok(Some(Exit::No))
            }
        },
    }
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
            for d in cs.drift().iter().filter(|d| {
                stuck
                    .iter()
                    .any(|p| d.to_string().starts_with(&p.to_string()))
            }) {
                text.push_str(&format!("{d}\n"));
            }
            let stuck_cs: Vec<_> = change_lines(cs)
                .into_iter()
                .filter(|c| stuck.iter().any(|p| c.path.starts_with(&p.to_string())))
                .collect();
            for c in stuck_cs {
                text.push_str(&c.diff);
            }
            ctx.out.print(&text)?;
            ctx.out
                .tell("stopped. Re-run with --force to overwrite, or move the files away.");
            Ok(Outcome::Ended(Exit::No))
        }
        Err(e @ (WriteError::Changed { .. } | WriteError::Failed { .. })) => {
            ctx.out.tell(&e.to_string());
            Ok(Outcome::Ended(Exit::No))
        }
        Err(e @ WriteError::Record { .. }) => Err(AppError::Other(e.to_string())),
    }
}
