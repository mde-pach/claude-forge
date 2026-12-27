//! The runs the session asks for (after-edit, turn-end), composed over forge-check. Tools resolve per process.

use std::collections::BTreeMap;

use forge_check::{Area, CheckError, Edited, Request, RuleRun, RunResult, RunStatus, Skip};
use forge_core::output::NoteKind;

use super::Live;
use crate::check::ready;
use crate::hook::decide::Outside;
use crate::hook::error::HookError;
use crate::hook::store::Mirrored;
use crate::hook::turn::{RunSummary, Turn};

/// What a run is asked.
pub(crate) enum Asked<'a> {
    /// After an edit of these repository files.
    AfterEdit(&'a [String]),
    /// After an edit of a file outside the repository (09.60).
    Outside(&'a Outside<'a>),
    /// At the end of the turn.
    TurnEnd,
}

/// Runs a check of this project on what `asked` names, and reads its result as the session does. The tool table
/// downloads as the hook's trigger allows (06.96: an after-edit run takes tools from the cache).
pub(crate) fn run(live: &Live<'_>, asked: Asked<'_>, turn: &Turn) -> Result<RunSummary, HookError> {
    let Some(project) = live.scope.project.as_ref() else {
        return Err(HookError::NoPlan);
    };
    let base = turn.base().cloned();
    let request = match asked {
        Asked::Outside(file) => Request::AfterEdit {
            area: file.area,
            files: vec![Edited {
                path: file.path.to_string_lossy().into_owned(),
                previous: match file.previous {
                    Some(Mirrored::Copied { copy }) => Some(live.scope.store.mirror_dir().join(copy)),
                    Some(Mirrored::Absent | Mirrored::NotCopied) | None => None,
                },
            }],
            turn: None,
        },
        Asked::AfterEdit(files) => Request::AfterEdit {
            area: Area::Repo,
            files: files.iter().map(|f| Edited { path: f.clone(), previous: None }).collect(),
            turn: base,
        },
        Asked::TurnEnd => Request::TurnEnd { turn: base },
    };
    let summary = ready(&live.ctx, live.stages, &project.root, |c| {
        let result = c.run_in(&request, None, &turn.approved(), &turn.advice())?;
        let unreached = c.unreached(&request, &result);
        Ok::<_, CheckError>(summary(result, unreached))
    })??;
    Ok(summary)
}

/// A run result as the session reads it, errors first.
fn summary(r: RunResult, unreached: Option<String>) -> RunSummary {
    let enforced = enforced(&r);
    let mut findings = r.output.findings;
    findings.sort_by_key(|f| f.severity);
    RunSummary {
        fails: r.status == RunStatus::Fail,
        written: Vec::new(),
        findings,
        hints: r.hints,
        notes: r.output.notes,
        formatted: r.formatted,
        enforced,
        unreached,
    }
}

/// Each rule the run was due to judge, and why it did not when it did not (09.63): its tool cannot run here, its
/// machine condition does not hold, it could not start, its type service did not answer, or its tool failed. A rule
/// with several parts is not enforced when one of them is not.
fn enforced(r: &RunResult) -> BTreeMap<String, Option<String>> {
    let mut out: BTreeMap<String, Option<String>> = BTreeMap::new();
    for rec in &r.rule_runs {
        let why = match &rec.run {
            RuleRun::NotDue | RuleRun::NotApplicable => continue,
            RuleRun::Skipped(
                Skip::ByAction(_)
                | Skip::NothingToRead(_)
                | Skip::BudgetSpent(_)
                | Skip::Unserved(_)
                | Skip::Unmet(None),
            ) => continue,
            RuleRun::Skipped(skip) => Some(skip.note(&rec.rule).text),
            RuleRun::Ran(_) => rec.notes.iter().find(|n| n.kind == NoteKind::ForgeFailure).map(|n| n.text.clone()),
        };
        let entry = out.entry(rec.rule.to_string()).or_default();
        if entry.is_none() {
            *entry = why;
        }
    }
    out
}
