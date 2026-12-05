//! The failures pack code meets through the SDK. Pack code turns them into a skip or a `forge-failure` note
//! (spec 08.60); it never fails a run by its own failure.

use std::path::PathBuf;

/// What an action request holds only when the action declared it (spec 08.57).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    /// A file role.
    Role,
    /// A unit fact.
    Fact,
    /// A data name.
    Data,
    /// A tool.
    Tool,
}

impl Slot {
    /// The slot as a message names it.
    pub fn as_str(self) -> &'static str {
        match self {
            Slot::Role => "role",
            Slot::Fact => "fact",
            Slot::Data => "data",
            Slot::Tool => "tool",
        }
    }
}

/// A failure met through the SDK.
#[derive(Debug, thiserror::Error)]
pub enum SdkError {
    /// The code asked for a role, fact, data or tool its code entry does not declare (spec 08.57).
    #[error("asks for the {} {name}, which its code entry does not declare", .slot.as_str())]
    Undeclared {
        /// What was asked for.
        slot: Slot,
        /// Its name.
        name: String,
    },
    /// Declared data that does not have the shape the code reads.
    #[error("the data {name} does not have the shape its code reads: {message}")]
    DataShape {
        /// The data name.
        name: String,
        /// Why.
        message: String,
    },
    /// A path that leaves the directory a [`crate::files::FileView`] reads.
    #[error("{0:?} is outside the directory read")]
    Escapes(String),
    /// A file or directory that could not be read.
    #[error("could not read {}: {source}", .path.display())]
    Io {
        /// The path.
        path: PathBuf,
        /// The error.
        source: std::io::Error,
    },
    /// A request or response that is not the contract's JSON.
    #[error("not a valid {what}: {source}")]
    Json {
        /// What was read or written.
        what: &'static str,
        /// The error.
        source: serde_json::Error,
    },
    /// A glob pack code wrote that does not compile.
    #[error(transparent)]
    Glob(forge_core::glob::GlobError),
    /// A tool the request gives as unavailable.
    #[error("the tool {tool} is unavailable: {why}")]
    ToolUnavailable {
        /// The tool.
        tool: String,
        /// Why.
        why: String,
    },
}
