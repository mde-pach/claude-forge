//! Layer 2 of Forge: the command model and the policy deciders (spec 04 "Policies", 06 command models, 09.41).
//!
//! - [`model`]: forge-packs' command models (`commands/<cmd>.yaml`), found by command name in [`CommandModels`].
//! - [`line`]: a Bash command line parsed into the simple commands it runs ([`Line`]), following wrappers, runners,
//!   pipelines, substitutions and nested shells as the models say. Never fails.
//! - [`Guard`]: the active policies, compiled as they were read; [`Guard::judge`] judges a tool call, [`Judged::count`] counts it in
//!   the agent's behaviour states, [`Judged::verdicts`] gives every policy's verdict. Built-in deciders are pure functions of the
//!   parsed line; what they need from the project and the machine comes through the caller's [`Surroundings`].
//! - [`Act`]: what a call does, with the files it names and what it does to each ([`File`]): told once per call.
//! - [`precedence`]: the one function combining answers (deny > ask > no opinion; 04.90).
//!
//! Pure: no file system, process, environment or clock. The caller passes the moment and the lookups.

#![warn(missing_docs)]

mod answer;
mod behaviour;
mod context;
mod decider;
mod guard;
pub mod line;
mod matcher;
pub mod model;
mod permission;
mod touch;

pub use answer::{Answer, Decision, Origin, Reason, Verdict, precedence};
pub use behaviour::{BehaviourState, Moment, QuietUntil, ToolCall};
pub use context::{Context, Surroundings, TurnChanges};
pub use decider::{Install, builtins, installs};
pub use guard::{BehaviourStates, Guard, Judged, Permissions};
pub use line::{Line, SimpleCommand};
pub use model::{CommandModels, Does};
pub use touch::{Act, Deed, File, Named, Touch};
