//! Layer 4 of Forge: runs (spec chapter 08).
//!
//! A run starts from a [`Request`] (its trigger and inputs). The trigger fixes the run's powers through one table,
//! [`TriggerPolicy::policy`]; the change and its base come from git ([`Coverage`]); each enforcement kind has its
//! executor; the candidates are attributed to the change, then [`Dispositions::settle`] decides, in one fixed order,
//! what each becomes; the run status and exit code follow. [`Check::run`] is the one entry point, for the hooks
//! (after an edit, at turn end) and for forge-app / forge-cli (`forge check`, `--changed`, `--since`, `--all`).
#![warn(missing_docs)]

mod base_tree;
pub mod catalogue;
mod change;
mod error;
mod exec;
mod functions;
mod host;
mod manifest;
mod outcome;
mod policy;
mod run;
mod scratch;
mod settle;
mod tools;
mod turn;
mod writes;

pub use change::{Base, Change, Coverage, Edited, Lines, Request};
pub use error::CheckError;
pub use exec::action::command_line;
pub use exec::astgrep::AstGrammars;
pub use functions::{ApprovedTests, TestBlocks, TestEdit, TestEditKind, register};
pub use host::{CheckCall, Function, Held, PackCode};
pub use outcome::{Candidate, Origin, Part, Ran, RuleRun, RuleRunRecord, Skip, lacks};
pub use policy::{
    AdviceRules, AdviceShown, AfterFailure, Area, BaseComparison, BranchBase, ByFile, Cap, Downloads, Elsewhere, Fixes,
    InEdit, PhaseMode, PhaseTraits, Relative, Rewrites, RuleSet, RunPolicy, RunStatus, Step, StepTime, Trigger,
    TriggerPolicy, Weight, traits,
};
pub use run::{Check, RunResult};
pub use scratch::Scratch;
pub use settle::{AdviceLedger, Disposition, Dispositions, RunCandidates, Settled, Settlement};
pub use tools::{ToolBench, Tools, UnitViews};
pub use turn::{Before, OTHER_WORKTREES, TreeState, TurnFiles, TurnStart};
