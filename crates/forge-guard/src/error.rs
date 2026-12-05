//! What can go wrong while the guard is built. Judging a call never fails: a command line that does not parse is
//! read by the plain tokenizer (spec 04.108).

use forge_core::glob::GlobError;
use forge_core::ids::{CommandId, RuleId};

/// A command model, policy or matcher that cannot be compiled.
#[derive(Debug, thiserror::Error)]
pub enum GuardError {
    /// A command model's JSON does not have the shape of `commands/<cmd>.yaml` (spec 06 Formats).
    #[error("command model {command}: {source}")]
    Model {
        /// The model.
        command: CommandId,
        /// Why it does not read.
        source: serde_json::Error,
    },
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
    /// A name a command model holds is not a valid name (a fact).
    #[error("command model {command}: {message}")]
    Name {
        /// The model.
        command: CommandId,
        /// What is wrong.
        message: String,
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

/// What in a policy does not compile.
#[derive(Debug, thiserror::Error)]
pub enum Problem {
    /// A section does not have its format's shape.
    #[error("{at}: {source}")]
    Shape {
        /// Where, as a JSON pointer into the section.
        at: String,
        /// Why.
        source: serde_json::Error,
    },
    /// A regular expression does not compile.
    #[error("{at}: the regular expression {pattern:?} does not compile: {source}")]
    Regex {
        /// Where.
        at: String,
        /// The expression.
        pattern: String,
        /// Why.
        source: regex::Error,
    },
    /// A glob does not compile (it never silently matches nothing).
    #[error("{at}: {source}")]
    Glob {
        /// Where.
        at: String,
        /// Why.
        source: GlobError,
    },
    /// A role name in `files` is not a valid role name.
    #[error("{at}: {message}")]
    Role {
        /// Where.
        at: String,
        /// Why.
        message: String,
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
