//! Layer 2 of Forge: the command model and the policy deciders (spec 04 "Policies", 06 command models, 09.41).
//!
//! - [`model`]: command models (`commands/<cmd>.yaml`) read once from their validated JSON into [`CommandModels`].
//! - [`line`]: a Bash command line parsed into the simple commands it runs ([`Line`]), following wrappers, runners,
//!   pipelines, substitutions and nested shells as the models say. Never fails.
//! - [`Guard`]: the active policies compiled once; [`Guard::decide`] gives every policy's verdict on a tool call and
//!   the combined [`Answer`], with the behaviour states to record. Built-in deciders are pure functions of the
//!   parsed line; what they need from the project and the machine comes through the caller's [`Surroundings`].
//! - [`precedence`]: the one function combining answers (deny > ask > no opinion; 04.90).
//! - [`sandbox()`]: the sandbox settings the policies give on this machine.
//! - [`PermissionRule`]: a Claude Code permission rule, read as Claude Code reads it (04.96).
//!
//! Pure: no file system, process, environment or clock. The caller passes the moment and the lookups.

#![warn(missing_docs)]

mod answer;
mod behaviour;
mod context;
mod decider;
mod error;
mod guard;
pub mod line;
mod matcher;
pub mod model;
mod permission;
mod sandbox;

pub use answer::{Answer, Decision, Origin, Reason, Verdict, precedence};
pub use behaviour::{Act, BehaviourState, Moment, QuietUntil, ToolCall};
pub use context::{Context, Surroundings, TurnChanges};
pub use decider::{Install, installs};
pub use error::{GuardError, Problem};
pub use guard::{BehaviourCounts, BehaviourEffect, CallDecision, FreshSession, Guard, Permissions};
pub use line::{Line, SimpleCommand};
pub use matcher::CommandMatcher;
pub use model::{CommandModels, Does};
pub use permission::{FileTool, PermissionCall, PermissionRule};
pub use sandbox::{LeftOut, SandboxSetting, SandboxSettings, SandboxValues, sandbox};
