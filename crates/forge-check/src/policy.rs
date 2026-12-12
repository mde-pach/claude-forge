//! The run policy (spec 08.6) and the phase traits (08.24): every power a run has follows from its trigger through
//! one table, and every difference between phases through another. Nothing else in Forge decides by the kind of
//! run or by the phase (design rules 2, 3, 13, ARCHITECTURE.md).

use std::time::Duration;

use forge_packs::model::items::Phase;
pub use forge_packs::model::items::Step;
pub use forge_sdk::action::{Area, Downloads, Trigger};

/// Whether the phases run as after an edit (their [`PhaseTraits::in_edit`]) or as in any other run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhaseMode {
    /// As after an edit.
    AfterEdit,
    /// As in a full run.
    Full,
}

/// What a run judges as the change (08.6 `change`; 08.36).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Judged {
    /// The files as they are in the working tree.
    WorkTree,
    /// The staged index: unstaged edits are set aside while the run goes, and an interrupt puts them back (08.38).
    StagedIndex,
}

/// Whether `test-edits` judges this run (04.72): runs of the agent's turn in the repository, whose base is the
/// turn's start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestEdits {
    /// It judges.
    Judged,
    /// It finds nothing.
    NotJudged,
}

/// Which rules a run judges with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleSet {
    /// Every active rule.
    AllActive,
    /// Only rules that judge scratch files (`scope.scratch: true`).
    ScratchRules,
}

/// When a step runs in a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepTime {
    /// In order, in this run.
    InOrder,
    /// Not in this run (after an edit, the type check is chapter 09's asynchronous check, 09.66).
    NotRun,
}

/// What happens after a step holding a blocking finding (08.20).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AfterFailure {
    /// The next steps run too.
    GoOn,
    /// The run ends.
    Stop,
}

/// What becomes of an action's rewrites of the judged files (08.34, 08.35).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rewrites {
    /// They stay: they are the agent's change.
    Kept,
    /// Actions that rewrite files do not run.
    NotRun,
    /// Each rewritten file is put back and is a finding naming the command.
    Restored,
}

/// What a run does with a rule's fix (08.39).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fixes {
    /// Applied in place.
    Applied,
    /// Not applied.
    NotApplied,
}

/// Whether rules of severity `advice` run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdviceRules {
    /// They run.
    Run,
    /// They do not.
    Skipped,
}

/// What an error becomes in this run (08.6 `errors`) and what `advice-in-turn` gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    /// It blocks.
    Blocks,
    /// It is advice.
    Advice,
}

/// What becomes of advice in this run (08.6 `advice`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdviceShown {
    /// Shown once per turn: the advice ledger holds what was shown.
    OncePerTurn,
    /// Shown, never blocking.
    ShownNeverBlocks,
    /// Not reported.
    NotReported,
    /// Listed in the report.
    Listed,
}

/// Whether base-relative enforcements judge in this run (08.28).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relative {
    /// They judge the change against its base.
    Judged,
    /// There is no base: they are not applicable.
    NotApplicable,
}

/// What a ratchet `no-increase` match is in a run with no base (08.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RatchetMatches {
    /// Not judged on its own.
    Unlisted,
    /// Each match is listed as advice.
    ListedAsAdvice,
}

/// What becomes of findings that name only unchanged files (08.43).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Elsewhere {
    /// Dropped, with a note.
    DroppedWithNote,
    /// Dropped.
    Dropped,
    /// Compared with a run on the base tree: only what is new counts.
    ComparedWithBase,
    /// All count (no base).
    AllCount,
}

/// What a `base: branch` enforcement compares with (08.15).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchBase {
    /// The run's own base.
    RunBase,
    /// The branch's start.
    BranchStart,
    /// Nothing: there is no base.
    NoBase,
}

/// The most findings one rule run reports (08.51).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cap {
    /// At most this many.
    AtMost(usize),
    /// Every finding.
    Unlimited,
}

/// The run status (08 Definitions).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunStatus {
    /// Nothing blocks and no advice is shown.
    Pass,
    /// A finding blocks.
    Fail,
    /// Only advice is shown.
    AdviceOnly,
    /// The run could not run.
    NotRun,
}

impl RunStatus {
    /// The exit code of `forge check` (08.62, 11.31).
    pub fn exit_code(self) -> i32 {
        match self {
            RunStatus::Pass | RunStatus::AdviceOnly => 0,
            RunStatus::Fail => 1,
            RunStatus::NotRun => 2,
        }
    }
}

/// Everything a run may do (spec 08.6). Built only by [`TriggerPolicy::policy`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunPolicy {
    /// What is judged as the change.
    pub judged: Judged,
    /// Whether test edits are judged.
    pub test_edits: TestEdits,
    /// Which rules judge.
    pub rules: RuleSet,
    /// When each step runs (indexed like [`Step::ORDER`]).
    pub steps: [StepTime; 8],
    /// How the phases run.
    pub phase_mode: PhaseMode,
    /// After a step holding a blocking finding.
    pub after_failure: AfterFailure,
    /// An action that rewrites files.
    pub rewrites: Rewrites,
    /// Fixes.
    pub fixes: Fixes,
    /// Tool downloads.
    pub downloads: Downloads,
    /// Whether `advice` rules run.
    pub advice_rules: AdviceRules,
    /// What `advice-in-turn` gives.
    pub advice_in_turn: Weight,
    /// What an error is.
    pub errors: Weight,
    /// What advice is.
    pub advice: AdviceShown,
    /// Base-relative enforcements.
    pub relative: Relative,
    /// Ratchet `no-increase` matches without a base.
    pub ratchet_matches: RatchetMatches,
    /// Findings only in unchanged files.
    pub elsewhere: Elsewhere,
    /// What a `base: branch` enforcement compares with.
    pub branch_base: BranchBase,
    /// The cap per rule run.
    pub cap: Cap,
    /// The time the run's actions share.
    pub budget: Duration,
    /// A `run` action's timeout when its enforcement gives none (the loader fills it in: 04.76).
    pub default_timeout: Duration,
    /// What an `advice-only` status ends as.
    pub advice_only_ends: RunStatus,
}

impl RunPolicy {
    /// When `step` runs.
    pub fn step(&self, step: Step) -> StepTime {
        Step::ORDER.iter().position(|s| *s == step).map_or(StepTime::NotRun, |i| self.steps[i])
    }

    /// The status a run with `status` ends with (the table's last row).
    pub fn ends(&self, status: RunStatus) -> RunStatus {
        match status {
            RunStatus::AdviceOnly => self.advice_only_ends,
            s => s,
        }
    }
}

/// The policy numbers of 08.6.
const CAP: Cap = Cap::AtMost(15);
const EDIT_BUDGET: Duration = Duration::from_secs(45);
const CHANGE_BUDGET: Duration = Duration::from_secs(300);
const REPORT_BUDGET: Duration = Duration::from_secs(1800);
const ACTION_TIMEOUT: Duration = Duration::from_secs(300);

use StepTime::{InOrder, NotRun};

/// Steps of an after-edit run in the repository or outside it: ratchets, patterns, format, lint (the type check is
/// the asynchronous check after the run, 09.66).
const EDIT_STEPS: [StepTime; 8] = [InOrder, InOrder, InOrder, InOrder, NotRun, NotRun, NotRun, NotRun];
/// Steps of an after-edit run on scratch files: patterns, lint.
const SCRATCH_STEPS: [StepTime; 8] = [NotRun, InOrder, NotRun, InOrder, NotRun, NotRun, NotRun, NotRun];
/// Every step, in order.
const ALL_STEPS: [StepTime; 8] = [InOrder; 8];

/// The one lookup from a trigger to its run policy (ARCHITECTURE invariant 2: `Trigger::policy`).
pub trait TriggerPolicy {
    /// The run policy of this trigger: its column of 08.6.
    fn policy(&self) -> RunPolicy;
}

impl TriggerPolicy for Trigger {
    fn policy(&self) -> RunPolicy {
        let after_edit = |area: Area| {
            let (rules, steps, rewrites, fixes, errors, elsewhere) = match area {
                Area::Repo => (
                    RuleSet::AllActive,
                    EDIT_STEPS,
                    Rewrites::Kept,
                    Fixes::Applied,
                    Weight::Blocks,
                    Elsewhere::DroppedWithNote,
                ),
                Area::Outside => {
                    (RuleSet::AllActive, EDIT_STEPS, Rewrites::Kept, Fixes::Applied, Weight::Advice, Elsewhere::Dropped)
                }
                Area::Scratch => (
                    RuleSet::ScratchRules,
                    SCRATCH_STEPS,
                    Rewrites::NotRun,
                    Fixes::NotApplied,
                    Weight::Blocks,
                    Elsewhere::Dropped,
                ),
            };
            RunPolicy {
                judged: Judged::WorkTree,
                test_edits: if area == Area::Repo { TestEdits::Judged } else { TestEdits::NotJudged },
                rules,
                steps,
                phase_mode: PhaseMode::AfterEdit,
                after_failure: AfterFailure::GoOn,
                rewrites,
                fixes,
                downloads: Downloads::Forbidden,
                advice_rules: AdviceRules::Run,
                advice_in_turn: Weight::Advice,
                errors,
                advice: AdviceShown::OncePerTurn,
                relative: Relative::Judged,
                ratchet_matches: RatchetMatches::Unlisted,
                elsewhere,
                branch_base: BranchBase::RunBase,
                cap: CAP,
                budget: EDIT_BUDGET,
                default_timeout: ACTION_TIMEOUT,
                advice_only_ends: RunStatus::AdviceOnly,
            }
        };
        let change = |advice: AdviceShown, branch_base: BranchBase| RunPolicy {
            judged: Judged::WorkTree,
            test_edits: TestEdits::NotJudged,
            rules: RuleSet::AllActive,
            steps: ALL_STEPS,
            phase_mode: PhaseMode::Full,
            after_failure: AfterFailure::Stop,
            rewrites: Rewrites::Restored,
            fixes: Fixes::NotApplied,
            downloads: Downloads::Allowed,
            advice_rules: AdviceRules::Skipped,
            advice_in_turn: Weight::Blocks,
            errors: Weight::Blocks,
            advice,
            relative: Relative::Judged,
            ratchet_matches: RatchetMatches::Unlisted,
            elsewhere: Elsewhere::ComparedWithBase,
            branch_base,
            cap: CAP,
            budget: CHANGE_BUDGET,
            default_timeout: ACTION_TIMEOUT,
            advice_only_ends: RunStatus::Pass,
        };
        match *self {
            Trigger::AfterEdit { area } => after_edit(area),
            Trigger::TurnEnd => RunPolicy {
                test_edits: TestEdits::Judged,
                rewrites: Rewrites::Kept,
                fixes: Fixes::Applied,
                advice_rules: AdviceRules::Run,
                advice_in_turn: Weight::Advice,
                advice_only_ends: RunStatus::AdviceOnly,
                ..change(AdviceShown::OncePerTurn, BranchBase::BranchStart)
            },
            Trigger::Commit => RunPolicy {
                judged: Judged::StagedIndex,
                ..change(AdviceShown::ShownNeverBlocks, BranchBase::BranchStart)
            },
            Trigger::PullRequest => change(AdviceShown::NotReported, BranchBase::RunBase),
            Trigger::FullReport => RunPolicy {
                after_failure: AfterFailure::GoOn,
                advice_rules: AdviceRules::Run,
                advice: AdviceShown::Listed,
                relative: Relative::NotApplicable,
                ratchet_matches: RatchetMatches::ListedAsAdvice,
                elsewhere: Elsewhere::AllCount,
                cap: Cap::Unlimited,
                budget: REPORT_BUDGET,
                ..change(AdviceShown::Listed, BranchBase::NoBase)
            },
        }
    }
}

/// Which diagnostics of a phase are attributed by the file they name (08.24).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByFile {
    /// Always.
    Yes,
    /// Only when the `whole` action ran.
    WhenWholeRan,
    /// Never: a failure counts as it is (`unlocated`).
    No,
}

/// How a phase's findings in unchanged files are compared with the base (08.43).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaseComparison {
    /// Output lines compared with their digits removed.
    Lines,
    /// Diagnostics compared by their text without location.
    Diagnostics,
    /// Not compared.
    None,
}

/// How a phase runs in an after-edit run, where the run policy runs it at all (08.24, 08.39).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InEdit {
    /// Its `files` action runs silently, in place: its rewrites are the change, its failures say nothing.
    Silently,
    /// Fixes apply first, then its `files` action runs.
    FixesFirst,
    /// As in any other run.
    AsElsewhere,
}

/// What a phase means to a run (08.24).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhaseTraits {
    /// The header of a failure.
    pub header: &'static str,
    /// Whether its diagnostics are attributed by file.
    pub by_file: ByFile,
    /// How findings only elsewhere are compared.
    pub elsewhere: BaseComparison,
    /// How it runs in an after-edit run.
    pub in_edit: InEdit,
    /// Whether its actions run alone, one at a time (they rewrite the files in place).
    pub alone: bool,
    /// The most lines of an excerpt.
    pub excerpt_lines: usize,
}

/// The excerpt lengths of 08.24.
const EXCERPT: usize = 15;
const TEST_EXCERPT: usize = 25;

/// The traits of `phase`: its row of 08.24.
pub fn traits(phase: Phase) -> PhaseTraits {
    let row = |header, by_file, elsewhere, in_edit, excerpt_lines| PhaseTraits {
        header,
        by_file,
        elsewhere,
        in_edit,
        alone: in_edit == InEdit::Silently,
        excerpt_lines,
    };
    match phase {
        Phase::Format => {
            row("The formatting check failed:", ByFile::WhenWholeRan, BaseComparison::Lines, InEdit::Silently, EXCERPT)
        }
        Phase::Lint => row("The lint check failed:", ByFile::Yes, BaseComparison::Lines, InEdit::FixesFirst, EXCERPT),
        Phase::Codegen => {
            row("The generated code is not up to date:", ByFile::No, BaseComparison::None, InEdit::AsElsewhere, EXCERPT)
        }
        Phase::Typecheck => {
            row("The type check failed:", ByFile::Yes, BaseComparison::Diagnostics, InEdit::AsElsewhere, EXCERPT)
        }
        Phase::Migration => {
            row("The migration check failed:", ByFile::No, BaseComparison::None, InEdit::AsElsewhere, EXCERPT)
        }
        Phase::Test => row("Tests failed:", ByFile::No, BaseComparison::None, InEdit::AsElsewhere, TEST_EXCERPT),
    }
}
