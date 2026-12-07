//! Running a declared tool: pack code names the operation and what it hands it; the tool's file says the command
//! line and how its output is read (resolution 106), through [`forge_sdk::tools::Tools`].

use forge_sdk::tools::{Passed, ToolAnswer, ToolCall, ToolFinding};

use super::{Call, ExtError};

impl Call<'_> {
    /// Runs `call` and answers what its reader read; a skip (an unavailable release, a usage error, a run the
    /// reader could not read) is [`ExtError::Skipped`].
    pub(crate) fn read_tool(&self, call: &ToolCall) -> Result<Vec<ToolFinding>, ExtError> {
        match self.ports.tools.call(self.req, call)? {
            ToolAnswer::Read(found) => Ok(found),
            ToolAnswer::Skipped(note) => Err(ExtError::Skipped(note)),
            ToolAnswer::Passed(_) => Err(ExtError::NoReader { tool: call.tool.clone(), op: call.op.clone() }),
        }
    }

    /// Runs `call`, an operation without a reader, and answers its output (06.51); a skip is
    /// [`ExtError::Skipped`].
    pub(crate) fn pass_tool(&self, call: &ToolCall) -> Result<Passed, ExtError> {
        match self.ports.tools.call(self.req, call)? {
            ToolAnswer::Passed(out) => Ok(out),
            ToolAnswer::Skipped(note) => Err(ExtError::Skipped(note)),
            ToolAnswer::Read(_) => Err(ExtError::NoReader { tool: call.tool.clone(), op: call.op.clone() }),
        }
    }
}
