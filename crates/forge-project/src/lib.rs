//! Layer 5 of Forge: the Project, the one place the stages are assembled (ARCHITECTURE.md, invariant 9).
//!
//! A [`Project`] holds what its stages are built from ([`Inputs`]: the level, the repository root and id, the
//! packs, `forge.yaml` and the personal file) and the catalog, loaded once. [`Project::with`] opens the scope the
//! other stages live in: the [`Stages`] it hands the use case build the decisions, the project facts and the plan at
//! most once (the plan borrows the facts and the catalog, so they share that scope). Each caller opens its Project
//! one way, by a named constructor: a command, a pack tool, a hook, a pack test case.
//!
//! The use cases above see the stages' types through [`packs`] and [`model`], never their builders:
//! `Catalog::load`, `ProjectFacts::gather`, `Plan::build`, `Decisions::new` and the readers of `forge.yaml` are
//! called only here (clippy `disallowed_methods`, `clippy.toml`).
#![warn(missing_docs)]

mod error;
mod inputs;
mod project;
mod stages;

pub use error::ProjectError;
pub use inputs::{Inputs, PERSONAL_FILE, PROJECT_FILE, UnknownId, repository};
pub use project::Project;
pub use stages::{Stages, ToolAnswer};

/// The packs' types (forge-packs), as the use cases read them.
pub mod packs {
    pub use forge_packs::{
        Atom, Catalog, CodeKind, CodeRef, Condition, EvalTime, FileRef, Issue, IssueLevel, Issues, Node, Origin,
        PersonalConfig, ProjectConfig, Run, Site, ids, issues, model,
    };
}

/// The project facts', the activation's, the decisions' and the plan's types (forge-model), as the use cases read
/// them.
pub mod model {
    pub use forge_model::{
        Accepts, Activation, Audience, Binding, Cause, ConditionInputs, Decisions, Declaration, Dependency,
        EcosystemCode, Effect, EffectiveRole, EnforcementHere, EnvSeen, FactCause, FactNote, FactOrigin, FactValue,
        FactsError, Gate, Held, Identity, Inactive, Inactivity, Judge, KeptMemory, KeyFound, LineAnswer, Machine,
        Moment, NotInEffect, PackState, PatternSource, PerUnit, PersonSays, Placement, Plan, PlanState,
        PlannedCapability, PlannedCatalogue, PlannedNorm, PlannedPolicy, PlannedRule, PlannedSetup, PlannedToolOff,
        ProjectFacts, ProjectSays, ReadFile, Reason, Replacement, RepoFiles, RolePattern, Roles, RuleInUnit, ScopePath,
        Seen, SwitchedOff, ToolConfigs, Trace, Truth, Unit, UnitDeps, UnitId, UnitKind, UnitScope, Units, Verdict,
        VersionSource, Where, is_forges_own,
    };

    /// What run atoms read from this machine.
    pub mod ports {
        pub use forge_model::ports::{Machine, ThisMachine};
    }
}
