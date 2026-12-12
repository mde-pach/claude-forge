//! The runs the session asks for (after-edit, turn-end), composed over forge-check. Tools resolve per process.

use std::collections::BTreeMap;
use std::path::Path;

use forge_check::{AdviceLedger, Area, Edited, Request, RuleRun, RunResult, RunStatus, Skip};
use forge_core::ids::RuleId;
use forge_core::output::{NoteKind, Severity};
use forge_tools::provision::{NetPolicy, Offline};

use super::planning::Planning;
use crate::check::{Level, ready};
use crate::hook::decide::{Outside, OutsideArea, TurnView};
use crate::hook::error::HookError;
use crate::hook::store::Mirrored;
use crate::hook::turn::{RunSummary, RunVerdict};

/// What a run is asked.
pub(crate) enum Asked<'a> {
    /// After an edit of these repository files.
    AfterEdit(&'a [String]),
    /// After an edit of a file outside the repository (09.60).
    Outside(&'a Outside<'a>),
    /// At the end of the turn.
    TurnEnd,
}

/// The run's request and what it reads of the turn.
pub(crate) struct RunAsk<'a> {
    pub(crate) asked: Asked<'a>,
    pub(crate) turn: TurnView<'a>,
    /// The session's `bases/` directory (the turn base's copies).
    pub(crate) bases: &'a Path,
    /// The session's `mirror/` directory (the outside mirror's copies).
    pub(crate) mirror: &'a Path,
}

/// Runs a check of this project and reads its result as the session does.
pub(crate) fn run(planning: &Planning<'_>, ask: &RunAsk<'_>) -> Result<RunSummary, HookError> {
    let Some(project) = planning.scope.project.as_ref() else {
        return Err(HookError::NoPlan);
    };
    let (config, _) = planning.configs()?;
    let level = Level {
        plan: planning.plan()?,
        decisions: planning.decisions()?,
        settings: &config.settings,
        repo: &project.repo,
        root: project.root.as_path(),
    };
    // 06.96: an after-edit run is on the hot path, it only takes tools from the cache.
    let net = match ask.asked {
        Asked::AfterEdit(_) | Asked::Outside(_) => NetPolicy::CacheOnly(Offline::HotPath),
        Asked::TurnEnd => NetPolicy::Allowed,
    };
    let turn = ask.turn.base.map(|b| b.turn_start(ask.bases));
    let request = match ask.asked {
        Asked::Outside(file) => Request::AfterEdit {
            area: match file.area {
                OutsideArea::Scratch => Area::Scratch,
                OutsideArea::Elsewhere => Area::Outside,
            },
            files: vec![Edited {
                path: file.path.to_string_lossy().into_owned(),
                previous: match file.previous {
                    Some(Mirrored::Copied { copy }) => Some(ask.mirror.join(copy)),
                    Some(Mirrored::Absent | Mirrored::NotCopied) | None => None,
                },
            }],
            turn: None,
        },
        Asked::AfterEdit(files) => Request::AfterEdit {
            area: Area::Repo,
            files: files.iter().map(|f| Edited { path: f.clone(), previous: None }).collect(),
            turn,
        },
        Asked::TurnEnd => Request::TurnEnd { turn },
    };
    let result = ready(&planning.ctx, &level, net, |c| c.run_in(&request, None, ask.turn.approved, ask.turn.advice))?;
    Ok(summary(&result))
}

/// A run result as the session reads it: errors first, each judged file's lines, the advice shown.
fn summary(r: &RunResult) -> RunSummary {
    let verdict = match r.status {
        RunStatus::Fail => RunVerdict::Fails,
        RunStatus::AdviceOnly => RunVerdict::Advises,
        RunStatus::Pass | RunStatus::NotRun => RunVerdict::Passes,
    };
    let mut findings: Vec<_> = r.output.findings.iter().collect();
    findings.sort_by_key(|f| f.severity);
    // A rule's hint is read once, after its last finding (04.18); a finding without a path is held under "".
    let last_of = |rule: &RuleId| findings.iter().rposition(|f| &f.rule == rule);
    let mut by_file: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut advice = AdviceLedger::new();
    let mut lines = Vec::new();
    for (i, f) in findings.iter().enumerate() {
        let mut said = vec![f.agent_text()];
        if let Some((_, hint)) = r.hints.iter().find(|(rule, _)| rule == &f.rule)
            && last_of(&f.rule) == Some(i)
        {
            said.push(hint.clone());
        }
        by_file.entry(f.paths().next().unwrap_or_default().to_owned()).or_default().extend(said.iter().cloned());
        lines.extend(said);
        if f.severity == Severity::Advice {
            advice.add(f);
        }
    }
    let text = lines.join("\n");
    let (notes, formatted) = (r.output.notes.clone(), r.formatted.clone());
    RunSummary { verdict, text, by_file, advice, notes, formatted, enforced: enforced(r) }
}

/// Each rule the run was due to judge, and why it did not when it did not (09.63): its tool cannot run here, its
/// machine condition does not hold, it could not start, its type service did not answer, or its tool failed. A rule
/// with several parts is not enforced when one of them is not.
fn enforced(r: &RunResult) -> BTreeMap<String, Option<String>> {
    let mut out: BTreeMap<String, Option<String>> = BTreeMap::new();
    for rec in &r.rule_runs {
        let why = match &rec.run {
            RuleRun::NotDue | RuleRun::NotApplicable => continue,
            RuleRun::Skipped(Skip::ByAction(_) | Skip::BudgetSpent(_) | Skip::Unserved(_) | Skip::Unmet(None)) => {
                continue;
            }
            RuleRun::Skipped(skip) => skip.note(&rec.rule).map(|n| n.text),
            RuleRun::Ran(_) => rec.notes.iter().find(|n| n.kind == NoteKind::ForgeFailure).map(|n| n.text.clone()),
        };
        let entry = out.entry(rec.rule.to_string()).or_default();
        if entry.is_none() {
            *entry = why;
        }
    }
    out
}
