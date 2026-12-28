//! Layer 5 of Forge: the Project, the one place the stages are assembled (ARCHITECTURE.md, invariant 9).
//!
//! A [`Project`] holds what its stages are built from (the level, the [`Repository`], the packs, `forge.yaml` and
//! the personal file) and the catalog, loaded once. [`Project::with`] opens the scope the
//! other stages live in: the [`Stages`] it hands the use case build the decisions, the project facts and the plan at
//! most once (the plan borrows the facts and the catalog, so they share that scope). Each caller opens its Project
//! one way, by a named constructor: a command, a pack tool, a hook, a pack test case.
//!
//! The use cases above see the stages' types through [`packs`] and [`model`], never their builders:
//! `Catalog::load`, `ProjectFacts::gather`, `Plan::build`, `Decisions::new`/`none` and the readers of
//! `forge.yaml` are called only here (clippy `disallowed_methods`, `clippy.toml`).
#![warn(missing_docs)]

mod error;
mod host;
mod inputs;
mod project;
mod runtime;
mod snapshot;
mod stages;

pub use error::ProjectError;
pub use host::{PackHost, SetupGround};
pub use inputs::{PERSONAL_FILE, PROJECT_FILE, Repository, UnknownId, nearest_project};
pub use project::Project;
pub use runtime::Runtime;
pub use snapshot::{Exposed, LayerGiven, PackNorms, PersonalLayer, Session, Snapshot};
pub use stages::{ProjectServer, Stages};

/// The packs' types (forge-packs) the use cases read, by name.
pub mod packs {
    pub use forge_packs::{Catalog, CodeKind, CodeRef, Issue, IssueLevel, Origin, ProjectConfig};

    /// What the guard and the hooks read of them.
    pub mod hook {
        pub use forge_packs::hook::{KnownServer, ServerTool};
    }

    /// Ids.
    pub mod ids {
        pub use forge_packs::ids::{ActionId, CodeName, Decidable, EcosystemId, FactName, OpName, PackId, RoleName};
    }

    /// The items and what they are made of.
    pub mod model {
        pub use forge_packs::model::{Owner, Provenance};

        /// Pack code.
        pub mod code {
            pub use forge_packs::model::code::Builtin;

            /// The code kinds as types.
            pub mod kind {
                pub use forge_packs::model::code::kind::{Modules, Probe, SetupAction};
            }
        }

        /// Conditions.
        pub mod condition {
            pub use forge_packs::model::condition::{Atom, Condition, Run};
        }

        /// Ecosystems.
        pub mod ecosystem {
            pub use forge_packs::model::ecosystem::{Ecosystem, EnvEntry, Listing, TestManifest};
        }

        /// Environments.
        pub mod environment {
            pub use forge_packs::model::environment::{
                DirWay, Environment, ManifestSays, PackageManifest, PathInWay, Way,
            };
        }

        /// What is asked of a file.
        pub mod file_test {
            pub use forge_packs::model::file_test::FileTest;
        }

        /// Rules, policies, setups, catalogues and their parts.
        pub mod items {
            pub use forge_packs::model::items::{
                Action, CallsStep, Capability, Catalogue, CatalogueCase, Enforcement, Executable, Level, Phase, Policy,
                PolicyCase, Rule, RuleCase, Setup, Severity, ToolCheck, type_tools,
            };
        }

        /// The one notation of a package.
        pub mod package {
            pub use forge_packs::model::package::PackageOf;
        }

        /// Permission rules.
        pub mod permission {
            pub use forge_packs::model::permission::{FileTool, tool_and_specifier};
        }

        /// `forge.yaml`'s decisions.
        pub mod project {
            pub use forge_packs::model::project::{Decision, PersonalDecision};
        }

        /// Roles, tools and sources.
        pub mod support {
            pub use forge_packs::model::support::{AskedRun, Operation, OperationOf, RoleMarker, Source, Tool};
        }

        /// What a tool's audit runs.
        pub mod tool_audit {
            pub use forge_packs::model::tool_audit::{ExampleConfig, ExampleFileHole, ExampleTextHole};
        }

        /// What a tool serves.
        pub mod tool_serve {
            pub use forge_packs::model::tool_serve::{Mcp, McpEdit, McpFileHole};
        }

        /// Values.
        pub mod values {
            pub use forge_packs::model::values::{LiteralPath, Pattern, Polarity};
        }
    }
}

/// The project facts', the decisions' and the plan's types (forge-model) the use cases read, by name.
pub mod model {
    pub use forge_model::{
        AcceptBy, Audience, Binding, By, Cause, Decisions, Effect, EnforcementHere, FactValue, Gate, Inactive,
        Inactivity, Judge, NotInEffect, PackState, PerUnit, PersonSays, Placement, Places, Plan, PlannedItem,
        PlannedRule, ProjectFacts, ProjectSays, Reason, RuleInUnit, ScopePath, Truth, UnitId, UnitScope, Units,
        Verdict, Where, atom_text, declarations_in, is_forges_own, listed_in, named_in, normalise,
    };

    /// What run atoms read from this machine.
    pub mod ports {
        pub use forge_model::ports::{EcosystemCode, InstalledHere, Machine, ThisMachine};
    }
}
