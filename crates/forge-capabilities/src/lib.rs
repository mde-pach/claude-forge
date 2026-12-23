//! Layer 4 of Forge: capabilities (spec 05 "Capabilities", 09 where they are delivered, 11.11–11.12).
//!
//! A capability reaches the agent only when the task needs it. Two gates, each with one owner:
//! **active** (the plan, read by [`Capabilities::gather`]) and **relevant** (the [`CapabilitySelector`] port, at a
//! trigger). It never enforces.
//!
//! - [`triggers`]: the embedded capability triggers; [`Triggers::fire`] reads a hook call into requests.
//! - [`digest`]: what the selector reads about the task ([`Digest`]).
//! - [`selector`]: the port, its one implementation [`ModelSelector`] (the configured protocol over HTTP), and the
//!   typed call and answer.
//! - [`config`]: the selector configuration (shipped, or `<config>/selector.yaml`) and the disclosure.
//! - [`store`]: this machine's consent and key (`<state>/user/selector/`).
//! - [`select`]: thresholds and decisions; [`deliver`]: inject and on-demand texts within the budget.
//! - [`session`]: [`at_trigger`], what a hook gives at a trigger, over the session's [`MemoryStore`]; [`loads`].
//! - [`log`]: the capability log; [`use_cmd`]: `forge use`.

#![warn(missing_docs)]

pub mod config;
pub mod deliver;
pub mod digest;
pub mod error;
pub mod gates;
pub mod log;
pub mod select;
pub mod selector;
pub mod session;
pub mod store;
pub mod triggers;
pub mod use_cmd;

pub use config::SelectorConfig;
pub use deliver::{Delivery, DeliveryBudget, deliver};
pub use digest::{Digest, DigestLimits, LastTurn, Places, RawAction, RawTarget, is_claude_code_message};
pub use error::{ConfigError, SelectorError, StoreError};
pub use gates::{ActiveCapability, Capabilities};
pub use log::{CapabilityLog, Counts, LogEntry};
pub use select::{DEFAULT_THRESHOLD, Decision, Verdict};
pub use selector::{CapabilitySelector, ModelSelector, SelectorAnswer, SelectorCall};
pub use session::{
    CapabilityEffect, CapabilityMemory, MemoryStore, SelectorHere, TriggerOutcome, TriggerScope, at_trigger, loads,
};
pub use store::{OffReason, SelectorKey, SelectorState, SelectorStore};
pub use triggers::{HookCall, Triggers};
pub use use_cmd::{NotAvailable, use_capability};
