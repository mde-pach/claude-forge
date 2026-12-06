//! Structural edits of the files apply shares with the project: tool configs (through forge-tools' dialects) and
//! hook managers' files; settings JSON(C) is edited by forge-core's `JsonDoc`. Each keeps what is not Forge's
//! exactly as written.

pub mod block;
pub(crate) mod config;
