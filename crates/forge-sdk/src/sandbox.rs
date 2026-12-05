//! The contract of a `sandbox-value` (spec 04.117): a value of this machine a sandbox policy names as `"{<name>}"`,
//! found when apply plans the settings.

use std::path::PathBuf;

use crate::data::DataSet;
use crate::error::SdkError;
use crate::ports::Ports;

/// What a sandbox value is called with: the data its code entry declares.
#[derive(Debug, Clone)]
pub struct SandboxRequest {
    /// The declared data.
    pub data: DataSet,
}

/// What a sandbox value found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SandboxValue {
    /// The paths the value stands for.
    Found(Vec<PathBuf>),
    /// This machine has none; the warning says why (the entry is left out).
    Missing(String),
}

/// A `sandbox-value`'s code.
pub type SandboxValueFn = fn(&SandboxRequest, &Ports<'_>) -> Result<SandboxValue, SdkError>;
