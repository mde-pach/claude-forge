//! Layer 2 of Forge: what applies where, as values (spec 02, 03, 07).
//!
//! ```text
//! Catalog ─► ProjectFacts ─► Activation ─► Plan
//! ```
//!
//! - [`ports`]: what the caller reads for this crate, once, at the edge: repository files ([`ReadFile`]), this
//!   machine for run atoms ([`Machine`]), and the ecosystem pack code ([`EcosystemCode`]).
//! - [`ProjectFacts`]: files ([`RepoFiles`]), [`Units`], dependencies, effective file [`Roles`], libraries,
//!   publishing evidence and facts — machine facts left [`FactValue::Unknown`] at plan time.
//! - [`Judge`]: the one evaluator of every [`Condition`](forge_packs::Condition), three-valued ([`Truth`]), each
//!   evaluation a [`Verdict`] whose [`Reason`] tree reports render.
//! - [`Activation`]: where each pack is active and why (nesting, `packs.add`/`remove`).
//! - [`Decisions`]: `forge.yaml` and the personal file: each item's [`Binding`] and [`Audience`]; [`Accepts`].
//! - [`Plan`]: every rule, policy, norm, capability, setup and `tool_off` placed; rules compiled per unit (gate,
//!   scope, enforcements in effect).
//!
//! Pure over its inputs: no environment, process or clock; files are read only through the ports.

#![warn(missing_docs)]

mod activation;
mod decisions;
mod deps;
mod doc;
mod error;
mod eval;
mod facts;
mod files;
mod memory;
mod patterns;
mod plan;
pub mod ports;
mod questions;
mod roles;
mod units;

pub use activation::{Activation, Cause, Inactive, PackState};
pub use decisions::{AcceptBy, Accepts, Audience, Binding, Decisions, PersonSays, ProjectSays};
pub use deps::{
    Declaration, Dependency, FactNote, UnitDeps, VersionSource, declarations, declared_in, normalise, reads_file,
};
pub use error::FactsError;
pub use eval::{EnvSeen, Judge, KeyFound, Moment, PerUnit, PlanState, Reason, Seen, Truth, Verdict};
pub use facts::{FactCause, FactOrigin, FactValue, ProjectFacts};
pub use files::{RepoFiles, is_forges_own};
pub use memory::{KeptMemory, LineAnswer, MemoryFile, RepoMemory};
pub use patterns::{By, PathPattern, PathRules, Places, Vendored};
pub use plan::{
    Effect, EnforcementHere, Gate, Held, Inactivity, NotInEffect, Placement, Plan, PlannedCapability, PlannedCatalogue,
    PlannedNorm, PlannedPolicy, PlannedRule, PlannedSetup, PlannedToolOff, Replacement, RuleInUnit, SavedScope,
    ScopePath, SwitchedOff, UnitScope,
};
pub use ports::{EcosystemCode, EveryToolConfigured, Machine, ReadFile, ToolConfigs};
pub use questions::Answers;
pub use roles::{EffectiveRole, PatternSource, RolePattern, Roles};
pub use units::{Unit, UnitId, UnitKind, Units, Where};
