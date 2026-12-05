//! Layer 4 of Forge: the only writer of the files Forge owns (spec 10, PLAN §2 "Apply").
//!
//! ```text
//! Desired (from the Plan + decisions + this machine) × Actual (the files) × Record ─► diff ─► ChangeSet
//!     ChangeSet: Change{Ownership, Audience, Consent} … + Drift + the record that results
//!     write(ChangeSet) ─► files, then the record          remove = diff(Desired::empty) then write
//! ```
//!
//! - [`place`]: levels' bases, artifact paths, key paths, settings files, record locations.
//! - [`artifact`]: the desired state's artifacts, [`Ownership`], [`Audience`], [`Consent`].
//! - [`desired`]: the desired state built from a [`forge_model::Plan`] ([`desired::build`]): norms files, settings
//!   and hook entries, MCP entries, tool layers and include lines, personal layers, the commit-time check, the
//!   reviewer definition, and the record's version keys.
//! - [`actual`]: the files as they are.
//! - [`record`]: the shared and machine records, read and rendered (the launcher reads the first key, `forge`).
//! - [`diff()`]: the one diff into a [`ChangeSet`] with typed [`Drift`].
//! - [`write()`]: the one writer.
//! - [`setup`]: setups proposed and accepted (their edits written by the same writer, never recorded).

#![warn(missing_docs)]

pub mod actual;
pub mod artifact;
pub mod change;
pub mod desired;
pub mod diff;
pub mod edit;
pub mod place;
pub mod record;
pub mod setup;
pub mod write;

pub use actual::Actual;
pub use artifact::{Audience, Consent, Desired, Ownership, Proposal};
pub use change::{After, Change, ChangeSet, Drift, Edit, Notice};
pub use desired::{Built, Inputs, build};
pub use diff::diff;
pub use place::{ArtifactPath, Bases, KeyPath, Root};
pub use record::{Meta, Record, RecordError, Stores};
pub use write::{Force, WriteError, Written, write};
