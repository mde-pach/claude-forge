//! The disposition of every candidate (08.50–08.53): one function, one fixed order. Nothing else decides whether a
//! finding blocks, is advice, is accepted, is out of scope, is not the change's, was already said, or is past the
//! cap; the run status is computed after, never patched.

use std::collections::{BTreeSet, HashSet};

use forge_core::ids::RuleId;
use forge_core::output::{Finding, Severity};
use forge_model::Accepts;
use forge_packs::model::items::{Action, Severity as RuleSeverity};
use serde::{Deserialize, Serialize};

use crate::exec::{Job, Work};
use crate::outcome::{Candidate, Origin};
use crate::policy::{AdviceShown, Cap, RunPolicy, RunStatus, Weight};

/// The advice shown in the current turn, by rule and message without its location (08.52): one advice is said
/// once per turn, wherever it is found again. Owned by the turn (chapter 09); a run reads it and
/// says what it added.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdviceLedger(BTreeSet<(RuleId, String)>);

impl AdviceLedger {
    /// An empty ledger.
    pub fn new() -> AdviceLedger {
        AdviceLedger::default()
    }

    /// Whether this advice was shown this turn.
    pub fn holds(&self, finding: &Finding) -> bool {
        self.0.contains(&(finding.rule.clone(), finding.message.clone()))
    }

    /// Records this advice as shown.
    pub fn add(&mut self, finding: &Finding) {
        self.0.insert((finding.rule.clone(), finding.message.clone()));
    }

    /// Adds everything `other` holds.
    pub fn extend(&mut self, other: &AdviceLedger) {
        self.0.extend(other.0.iter().cloned());
    }

    /// Whether it holds nothing.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// What a candidate becomes (08 Definitions).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Disposition {
    /// It blocks.
    Blocks,
    /// It is shown as advice.
    Advice,
    /// An accept entry holds it: dropped (07.32).
    Accepted,
    /// It is about a file out of its rule's scope.
    OutOfScope,
    /// It is not the change's.
    NotTheChange,
    /// Advice the run policy does not report.
    NotReported,
    /// Advice the ledger already holds.
    AlreadySaid,
    /// Past its rule run's cap.
    BeyondCap,
}

impl Disposition {
    /// Whether the agent reads it.
    pub fn shown(&self) -> bool {
        matches!(self, Disposition::Blocks | Disposition::Advice)
    }
}

/// The candidates of one rule run, settled together (the cap is per rule run).
#[derive(Debug, Clone)]
pub struct RunCandidates {
    /// Its rule's severity.
    pub severity: RuleSeverity,
    /// Whether they are about the config the unit reads, which is the unit's wherever it is (04.50): its rule's scope,
    /// the files of the unit, drops none.
    pub of_unit_config: bool,
    /// Whether its action takes some codes of a run other rules share (06.72): each is given what the tool says of a
    /// file it could not check.
    pub takes_codes: bool,
    /// Its candidates, in the order they were found.
    pub candidates: Vec<Candidate>,
}

impl RunCandidates {
    /// The candidates of `job`: one about no file says which unit it is about (08.50), unless that is the repository's
    /// root or its message names it.
    pub(crate) fn of(job: &Job<'_>, candidates: &[Candidate]) -> RunCandidates {
        let dir = job.unit.dir.as_str();
        let mut candidates = candidates.to_vec();
        let about_no_file = candidates.iter_mut().map(|c| &mut c.finding).filter(|f| f.location.is_none());
        for f in about_no_file.filter(|f| !dir.is_empty() && !names(&f.message, dir)) {
            f.message = format!("{dir}: {}", f.message);
        }
        let of_unit_config = matches!(job.work, Work::Keys(k) if k.unit_config().is_some());
        let takes_codes = |a: &Action| matches!(a, Action::Tool { takes, .. } if takes.codes.is_some());
        let takes_codes = matches!(job.work, Work::Run { check, .. } if check.actions().any(takes_codes));
        RunCandidates { severity: job.rule.severity, of_unit_config, takes_codes, candidates }
    }

    /// Whether a finding of it says that a file could not be checked, as the other rules of the run are told too.
    fn unread(&self, finding: &Finding) -> bool {
        self.takes_codes && finding.code.is_none() && finding.location.is_some()
    }
}

/// Whether `text` holds the directory `dir` as a path, or the start of one.
fn names(text: &str, dir: &str) -> bool {
    let of_a_path = |c: char| c.is_alphanumeric() || ['/', '-', '_', '.'].contains(&c);
    text.match_indices(dir).any(|(i, _)| {
        let after = text[i + dir.len()..].chars().next();
        !text[..i].ends_with(of_a_path) && after.is_none_or(|c| c == '/' || c == '.' || !of_a_path(c))
    })
}

/// One settled candidate: the finding as the agent reads it (severity after the policy, the cap's count added) and
/// its disposition.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Settled {
    /// The finding.
    pub finding: Finding,
    /// What it became.
    pub disposition: Disposition,
}

/// What settling gave.
#[derive(Debug, Clone, Default)]
pub struct Settlement {
    /// Every candidate, settled, in run order.
    pub settled: Vec<Settled>,
    /// The advice this run showed that the ledger did not hold.
    pub shown_advice: AdviceLedger,
}

impl Settlement {
    /// The findings the agent reads, in run order.
    pub fn shown(&self) -> impl Iterator<Item = &Finding> {
        self.settled.iter().filter(|s| s.disposition.shown()).map(|s| &s.finding)
    }

    /// The run status (08.53), before the run policy maps `advice-only`.
    pub fn status(&self) -> RunStatus {
        if self.settled.iter().any(|s| s.disposition == Disposition::Blocks) {
            RunStatus::Fail
        } else if self.settled.iter().any(|s| s.disposition == Disposition::Advice) {
            RunStatus::AdviceOnly
        } else {
            RunStatus::Pass
        }
    }
}

/// Everything the disposition reads: the run policy, the accept entries, the ledger, and each rule's scope.
pub struct Dispositions<'a> {
    /// The run's policy.
    pub policy: &'a RunPolicy,
    /// `forge.yaml`'s accept entries.
    pub accepts: Accepts<'a>,
    /// The advice already shown this turn.
    pub ledger: &'a AdviceLedger,
    /// Whether a path is in a rule's scope (04.10).
    pub in_scope: &'a dyn Fn(&RuleId, &str) -> bool,
}

impl std::fmt::Debug for Dispositions<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Dispositions").field("policy", self.policy).finish_non_exhaustive()
    }
}

impl Dispositions<'_> {
    /// Settles every candidate of every rule run, in this order: scope, attribution, accept, severity by policy,
    /// once, cap (08.50). What a run settles about a file as an earlier one did (two units under one config) is said
    /// once; so is a file the tool of several rules could not check, by the first rule it blocks for, else the first
    /// that shows it.
    pub fn settle(&self, runs: Vec<RunCandidates>) -> Settlement {
        let mut out = Settlement::default();
        let mut said: HashSet<Settled> = HashSet::new();
        let place = |f: &Finding| (f.location.clone(), f.message.clone());
        let blocking = |run: &RunCandidates| -> Vec<_> {
            let unread = run.candidates.iter().filter(|c| run.unread(&c.finding));
            let settled = unread.map(|c| self.one((run.severity, run.of_unit_config), c.clone(), &out.shown_advice));
            settled.filter(|(_, d)| *d == Disposition::Blocks).map(|(f, _)| place(&f)).collect()
        };
        let blocked: HashSet<_> = runs.iter().flat_map(blocking).collect();
        let mut unread_said = HashSet::new();
        for run in runs {
            let mut kept = 0usize;
            let mut capped: Vec<Settled> = Vec::new();
            for c in &run.candidates {
                let (finding, disposition) = self.one((run.severity, run.of_unit_config), c.clone(), &out.shown_advice);
                if disposition.shown() && run.unread(&finding) {
                    let blocks_elsewhere = disposition == Disposition::Advice && blocked.contains(&place(&finding));
                    if blocks_elsewhere || !unread_said.insert(place(&finding)) {
                        continue;
                    }
                }
                let mut settled = Settled { finding, disposition };
                if settled.finding.location.is_some() && said.contains(&settled) {
                    continue;
                }
                if settled.disposition.shown() {
                    match self.policy.cap {
                        Cap::AtMost(n) if kept >= n => settled.disposition = Disposition::BeyondCap,
                        _ => kept += 1,
                    }
                }
                capped.push(settled);
            }
            said.extend(capped.iter().cloned());
            Self::count_beyond(&mut capped);
            for s in &capped {
                if s.disposition == Disposition::Advice && self.policy.advice == AdviceShown::OncePerTurn {
                    out.shown_advice.add(&s.finding);
                }
            }
            out.settled.extend(capped);
        }
        out
    }

    fn one(
        &self,
        (severity, of_unit_config): (RuleSeverity, bool),
        c: Candidate,
        shown: &AdviceLedger,
    ) -> (Finding, Disposition) {
        let Candidate { mut finding, origin } = c;
        // (1) scope
        let paths: Vec<String> = finding.paths().map(str::to_owned).collect();
        if !of_unit_config && !paths.is_empty() && !paths.iter().any(|p| (self.in_scope)(&finding.rule, p)) {
            return (finding, Disposition::OutOfScope);
        }
        // (2) attribution
        if origin == Origin::InUnchangedFile {
            return (finding, Disposition::NotTheChange);
        }
        // (3) accept
        if self.accepts.holding(&finding).is_some() {
            return (finding, Disposition::Accepted);
        }
        // (4) severity by policy
        let weight = match (severity, finding.severity) {
            (RuleSeverity::Advice, _) | (RuleSeverity::Error, Severity::Advice) => Weight::Advice,
            (RuleSeverity::AdviceInTurn, Severity::Error) => self.policy.advice_in_turn,
            (RuleSeverity::AdviceInTurn, Severity::Advice) => Weight::Advice,
            (RuleSeverity::Error, Severity::Error) => self.policy.errors,
        };
        if weight == Weight::Blocks {
            finding.severity = Severity::Error;
            return (finding, Disposition::Blocks);
        }
        finding.severity = Severity::Advice;
        let disposition = match self.policy.advice {
            AdviceShown::NotReported => Disposition::NotReported,
            // (5) once
            AdviceShown::OncePerTurn if self.ledger.holds(&finding) || shown.holds(&finding) => {
                Disposition::AlreadySaid
            }
            AdviceShown::OncePerTurn | AdviceShown::ShownNeverBlocks | AdviceShown::Listed => Disposition::Advice,
        };
        (finding, disposition)
    }

    /// The last shown finding with a location carries `... and <n> more` for the findings past the cap (08.51).
    fn count_beyond(run: &mut [Settled]) {
        let beyond = run.iter().filter(|s| s.disposition == Disposition::BeyondCap).count();
        if beyond == 0 {
            return;
        }
        if let Some(last) = run.iter_mut().rev().find(|s| s.disposition.shown() && s.finding.location.is_some()) {
            last.finding.message.push_str(&format!("\n... and {beyond} more"));
        }
    }
}
