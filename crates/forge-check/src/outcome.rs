//! What one rule run became (08.27–08.33), and the candidates it gave: values, never a pass plus a note.

use std::time::Duration;

use forge_core::ids::RuleId;
use forge_core::output::{Finding, Note, NoteKind};

/// Why a candidate is the change's (08 Definitions, 08.41–08.49).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// It is in a changed file (by the file it names).
    InChangedFile,
    /// It names only unchanged files: the run policy decides (08.43).
    InUnchangedFile,
    /// New against a run on the base tree.
    CausedElsewhere,
    /// Its producer compared with the base itself.
    SelfAttributed,
    /// It names no file it could be attributed by: it counts as it is.
    Unlocated,
    /// The failure of its producer, no finding of it: a run stopped at its timeout, or a tool's whose output nothing
    /// read. It holds the output, and counts as it is (08.31, 08.46).
    Failure,
    /// The full report: everything counts.
    WholeProject,
}

/// A finding before the run decides what it means (08 Definitions): the finding as it would read, and why it is the
/// change's. Its paths are repository-relative (absolute outside the repository).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// The finding (its rule is the rule whose action gave it, 08.58).
    pub finding: Finding,
    /// Why it is the change's.
    pub origin: Origin,
}

/// Why a rule run did not judge (08.29).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Skip {
    /// Its tool cannot run here: the tool table's note (06.29), said about the rule (06.30).
    Unavailable(Note),
    /// Its rule's machine-fact `when` does not hold; the rule's `unmet` text, if it has one (04.12).
    Unmet(Option<String>),
    /// The run's budget ran out before it finished.
    BudgetSpent(Duration),
    /// Its action could not start.
    CouldNotStart(String),
    /// The type service cannot answer its `where`, and why.
    NeedsTypeService(String),
    /// The packages its `where` needs that its unit's environment does not hold (04.27, 04.86).
    Lacks(Vec<String>),
    /// The change holds files it is due for, and none its operation reads: the operation, as the person knows it, and
    /// what it reads (06.71).
    NothingToRead(String),
    /// Its action skipped itself (a shell command's exit 77, a function's or extension's skip), saying why.
    ByAction(String),
    /// At a change's base, the server shown the base's texts did not answer: the base tree's copy is run instead
    /// (06.156).
    Unserved(String),
}

impl Skip {
    /// The note it gives about `rule` (08.29). A run records it unless [`Skip::is_silent`]; the type service's absence
    /// is recorded once per reason for every rule it skips ([`untyped`]).
    pub fn note(&self, rule: &RuleId) -> Note {
        let note = |kind, text: String| Note::new(kind, text).about(rule);
        match self {
            Skip::Unavailable(n) => n.clone().about(rule),
            Skip::Unmet(None) => note(NoteKind::NotEnforced, "skipped: its condition does not hold".to_owned()),
            Skip::Unmet(Some(text)) | Skip::ByAction(text) => note(NoteKind::NotEnforced, format!("skipped: {text}")),
            Skip::BudgetSpent(after) => not_checked(
                NoteKind::ForgeFailure,
                &format!("the run's time budget ran out after {}s, before this check finished", after.as_secs()),
            )
            .about(rule),
            Skip::CouldNotStart(why) => {
                not_checked(NoteKind::ForgeFailure, &format!("the check could not start ({why})")).about(rule)
            }
            Skip::NothingToRead(why) => not_checked(NoteKind::NotEnforced, why).about(rule),
            Skip::NeedsTypeService(why) => untyped(why, [rule]),
            Skip::Lacks(packages) => note(NoteKind::NotEnforced, format!("not enforced: {}", lacks(packages))),
            Skip::Unserved(why) => forge_tools::ops::unserved_note(why).about(rule),
        }
    }

    /// Whether the run records no note for it: an unmet machine-fact `when` without `unmet` (04.12).
    pub fn is_silent(&self) -> bool {
        matches!(self, Skip::Unmet(None))
    }
}

/// Why an enforcement whose types come from packages not installed in the unit is not in effect there (04.86).
pub fn lacks(packages: &[String]) -> String {
    format!("the type service needs {}, not installed in the project's environment", packages.join(", "))
}

/// The note of what was not checked, and why (08.29): `forge-failure` when Forge could not check it (the budget, a
/// start), `not-enforced` when a service cannot settle it here.
pub(crate) fn not_checked(kind: NoteKind, why: &str) -> Note {
    Note::new(kind, format!("not checked: {why}"))
}

/// The one note of the type service's absence for a reason, about no item, naming the rules it skips (08.29).
pub(crate) fn untyped<'r>(why: &str, rules: impl IntoIterator<Item = &'r RuleId>) -> Note {
    let rules: Vec<&str> = rules.into_iter().map(RuleId::as_str).collect();
    Note::new(
        NoteKind::NotEnforced,
        format!(
            "not enforced: the type service is not available ({why}); the rules whose matches need it are not checked: \
             {}",
            rules.join(", ")
        ),
    )
}

/// What a rule run that ran gave (08.30).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ran {
    /// Nothing to report.
    Clean,
    /// Only warnings: it passes.
    OnlyWarnings,
    /// Candidates only in files Forge owns: it passes.
    OnlyForgeFiles,
    /// Forge failed, as its `forge-failure` note says (08.33): it passes.
    Failed(Note),
    /// Candidates.
    Found(Vec<Candidate>),
    /// Stopped at its own timeout: the candidates it gave until then and the one saying so (08.31). They count; as a
    /// run at the base, it read nothing to compare with (08.43).
    TimedOut(Vec<Candidate>),
}

impl Ran {
    /// Its candidates: none where it passes.
    pub fn candidates(&self) -> &[Candidate] {
        match self {
            Ran::Found(cands) | Ran::TimedOut(cands) => cands,
            Ran::Clean | Ran::OnlyWarnings | Ran::OnlyForgeFiles | Ran::Failed(_) => &[],
        }
    }
}

/// What became of one enforcement (or fix) of one rule in one unit (08 Definitions).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleRun {
    /// Not due in this run: it says nothing (08.27).
    NotDue,
    /// Base-relative in a run with no base (08.28).
    NotApplicable,
    /// It did not judge, and why.
    Skipped(Skip),
    /// It ran.
    Ran(Ran),
}

impl RuleRun {
    /// Whether it counts the rule as checked (08.32).
    pub fn counts_as_checked(&self) -> bool {
        matches!(self, RuleRun::Ran(_))
    }

    /// The candidates it gave (08.30).
    pub fn candidates(&self) -> &[Candidate] {
        match self {
            RuleRun::Ran(ran) => ran.candidates(),
            RuleRun::NotDue | RuleRun::NotApplicable | RuleRun::Skipped(_) => &[],
        }
    }
}

/// One rule run in a run: whose, where, and what became of it, with the notes its action gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleRunRecord {
    /// The rule.
    pub rule: RuleId,
    /// The unit, repository-relative (`""`: the root).
    pub unit: String,
    /// What ran: an enforcement's index in the rule, or its fix.
    pub part: Part,
    /// What became of it.
    pub run: RuleRun,
    /// Notes the action gave (a `forge-failure`, a `machine` note).
    pub notes: Vec<Note>,
}

/// Which part of a rule a rule run is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    /// The rule's fix.
    Fix,
    /// Its enforcement at this index.
    Enforcement(usize),
}
