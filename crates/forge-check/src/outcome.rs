//! What one rule run became (08.27–08.33), and the candidates it gave: values, never a pass plus a note.

use std::time::Duration;

use forge_core::ids::RuleId;
use forge_core::output::{Finding, Note, NoteKind, NoteSubject};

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
    /// Its pattern does not compile.
    DoesNotCompile(String),
    /// The type service cannot answer its `where`, and why.
    NeedsTypeService(String),
    /// Its action skipped itself (a shell command's exit 77, a function's or extension's skip), saying why.
    ByAction(String),
    /// At a change's base, the server shown the base's texts did not answer: the base tree's copy is run instead
    /// (06.156).
    Unserved(String),
}

impl Skip {
    /// The note it gives, if any (08.29).
    pub fn note(&self, rule: &RuleId) -> Option<Note> {
        let about = NoteSubject::Rule(rule.clone());
        let note = |kind, text: String| Some(Note::new(kind, text).about(about.clone()));
        match self {
            Skip::Unavailable(n) => Some(n.clone().about(about)),
            Skip::Unmet(None) => None,
            Skip::Unmet(Some(text)) => note(NoteKind::NotEnforced, format!("skipped: {text}")),
            Skip::BudgetSpent(after) => note(
                NoteKind::ForgeFailure,
                format!(
                    "not checked: the run's time budget ran out after {}s, before this check finished",
                    after.as_secs()
                ),
            ),
            Skip::CouldNotStart(why) => {
                note(NoteKind::ForgeFailure, format!("not checked: the check could not start ({why})"))
            }
            Skip::DoesNotCompile(why) => note(NoteKind::ForgeFailure, format!("not checked: {why}")),
            Skip::NeedsTypeService(why) => note(
                NoteKind::NotEnforced,
                format!("not enforced: its matches need the type service, which is not available ({why})"),
            ),
            Skip::ByAction(why) => note(NoteKind::NotEnforced, format!("skipped: {why}")),
            Skip::Unserved(why) => note(NoteKind::ForgeFailure, format!("not checked at the base: {why}")),
        }
    }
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
    /// Candidates.
    Found(Vec<Candidate>),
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
    /// Notes the action gave (a `forge-failure`, a reader's `machine` note).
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
