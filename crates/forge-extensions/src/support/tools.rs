//! Running a declared tool: pack code names the operation and what it hands it; the tool's file says the command
//! line and how its output is read (resolution 106), through [`forge_sdk::tools::Tools`].

use forge_sdk::tools::{Passed, ToolAnswer, ToolCall, ToolFinding};

use super::{Call, ExtError};

impl Call<'_> {
    /// Runs `call` and answers what its reader read.
    pub(crate) fn read_tool(&self, call: &ToolCall) -> Result<Vec<ToolFinding>, ExtError> {
        match self.ports.tools.call(call)? {
            ToolAnswer::Read(found) => Ok(found),
            ToolAnswer::Passed(_) => Err(ExtError::NoReader { tool: call.tool.clone(), op: call.op.clone() }),
        }
    }

    /// Runs `call`, an operation without a reader, and answers its output (06.51).
    pub(crate) fn pass_tool(&self, call: &ToolCall) -> Result<Passed, ExtError> {
        match self.ports.tools.call(call)? {
            ToolAnswer::Passed(out) => Ok(out),
            ToolAnswer::Read(_) => Err(ExtError::NoReader { tool: call.tool.clone(), op: call.op.clone() }),
        }
    }
}
