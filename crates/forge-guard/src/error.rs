//! What can go wrong while the guard is built. Judging a call never fails: a command line that does not parse is
//! read by the plain tokenizer (spec 04.108).

use forge_core::glob::GlobError;
use forge_core::ids::{CommandId, RuleId};

/// A command model, policy or matcher that cannot be compiled.
#[derive(Debug, thiserror::Error)]
pub enum GuardError {
    /// Two command models claim the same command name (one of them through `aliases`).
    #[error("command models {first} and {second} both name the command {name}")]
    Alias {
        /// The name both claim.
        name: String,
        /// The first model.
        first: CommandId,
        /// The second model.
        second: CommandId,
    },
    /// A policy's matcher, behaviour or permission does not compile.
    #[error("policy {policy}: {problem}")]
    Policy {
        /// The policy.
        policy: RuleId,
        /// What does not compile.
        problem: Problem,
    },
}

/// What in a permission rule does not compile.
#[derive(Debug, thiserror::Error)]
pub enum Problem {
    /// A glob does not compile (it never silently matches nothing).
    #[error("{at}: {source}")]
    Glob {
        /// Where.
        at: String,
        /// Why.
        source: GlobError,
    },
    /// A permission rule is not `Tool` or `Tool(specifier)`.
    #[error("{at}: {rule:?} is not a permission rule (`Tool` or `Tool(specifier)`)")]
    Permission {
        /// Where.
        at: String,
        /// The rule as written.
        rule: String,
    },
}
