//! The failures pack code meets through the SDK. Pack code turns them into a skip or a `forge-failure` note
//! (spec 08.60); it never fails a run by its own failure.

use std::path::PathBuf;

/// What an action request holds only when the action declared it (spec 08.57).
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::Display)]
#[strum(serialize_all = "lowercase")]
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

/// A failure met through the SDK.
#[derive(Debug, thiserror::Error)]
pub enum SdkError {
    /// The code asked for a role, fact, data or tool its code entry does not declare (spec 08.57).
    #[error("asks for the {slot} {name}, which its code entry does not declare")]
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
    /// The code is of a kind that runs no tool (02.45).
    #[error("asks to run {tool}, and a {kind} runs no tool")]
    RunsNoTool {
        /// The kind.
        kind: forge_packs::CodeKind,
        /// The tool.
        tool: String,
    },
    /// A declared tool that cannot run here, or whose run gave no result: its note (06.29, 08.60).
    #[error("{0}")]
    ToolUnavailable(forge_core::output::Note),
}
