//! Layer 4 of Forge: runs (spec chapter 08).
//!
//! A run starts from a [`Request`] (its trigger and inputs). The trigger fixes the run's powers through one table,
//! [`TriggerPolicy::policy`]; the change and its base come from git ([`Coverage`]); each enforcement kind has its
//! executor; the candidates are attributed to the change, then [`Dispositions::settle`] decides, in one fixed order,
//! what each becomes; the run status and exit code follow. [`Check::run`] is the one entry point, for forge-hooks
//! (after an edit, at turn end) and for forge-app / forge-cli (`forge check`, `--changed`, `--since`, `--all`).
#![warn(missing_docs)]

mod base_tree;
mod change;
mod error;
mod exec;
mod functions;
mod interrupt;
mod manifest;
mod outcome;
mod policy;
mod run;
mod scratch;
mod settle;
mod tools;
mod types;
mod writes;

pub use change::{AtTurnStart, Base, Change, Coverage, EditPart, Edited, Lines, Request, TurnStart};
pub use error::CheckError;
pub use exec::astgrep::AstGrammars;
pub use exec::{EngineFunctions, NoEngineFunctions};
pub use functions::{ApprovedTests, Engine, TestBlocks, TestEdit, TestEditKind};
pub use interrupt::{Cleanup, Hold};
pub use outcome::{Candidate, Origin, Part, Ran, RuleRun, RuleRunRecord, Skip};
pub use policy::{
    AdviceRules, AdviceShown, AfterFailure, Area, BaseComparison, BranchBase, ByFile, Cap, Downloads, Elsewhere, Fixes,
    InEdit, PhaseMode, PhaseTraits, RatchetMatches, Relative, Rewrites, RuleSet, RunPolicy, RunStatus, Step, StepTime,
    Trigger, TriggerPolicy, Weight, traits,
};
pub use run::{Check, RunResult};
pub use settle::{AdviceLedger, Disposition, Dispositions, RunCandidates, Settled, Settlement};
pub use tools::{ToolBench, Tools, UnitViews};
