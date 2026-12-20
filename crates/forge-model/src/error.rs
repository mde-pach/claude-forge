//! forge-model's failures, typed until rendered at the edge.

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
}
