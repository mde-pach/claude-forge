//! forge-model's failures, typed until rendered at the edge.

use forge_core::ids::SetupId;

/// Why the project facts could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FactsError {
    /// A manifest of a `strict` dependency source does not parse at the root unit (03.28), or a workspace
    /// declaration names a glob that does not compile.
    #[error("{file}: {message}")]
    Manifest {
        /// The repository path of the file.
        file: String,
        /// Why.
        message: String,
    },
    /// A section the catalog validated does not read as its consumer reads it: a disagreement between the schema
    /// and this crate, reported rather than guessed around.
    #[error("{what}: {message}")]
    Section {
        /// The section's kind.
        what: &'static str,
        /// Why.
        message: String,
    },
}

/// Why `forge.yaml`'s decisions cannot be applied to the catalog.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DecisionError {
    /// A setup's own entry decides it `personal` (07.19): setups bind the project or nobody.
    #[error("forge.yaml: /decisions/{0}: a setup is decided project or off, never personal")]
    PersonalSetup(SetupId),
}
