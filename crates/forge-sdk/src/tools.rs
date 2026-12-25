//! Running a declared tool from pack code: pack code names an operation of the tool's file and
//! what it hands it; the tool's file says the command line (06.33–06.42) and how its output is read (its `findings`,
//! 06.70–06.79). Pack code never builds a tool's argv or parses its diagnostics by hand.
//!
//! The port is [`Tools`]; forge-tools implements it over the run's tool table, and the composition root hands it
//! to pack code in [`crate::Ports`].

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

use forge_packs::CodeKind;

use crate::action::Severity;
use crate::error::SdkError;

/// Where an operation runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunDir {
    /// A directory of the unit, unit-relative (`""`: the unit). Paths the tool prints are read as the unit's.
    Unit(String),
    /// A directory of the call's own (under the request's `tmp`), holding a tree the code laid out (a copy of the
    /// unit at its base). Paths the tool prints are read relative to it.
    Own(PathBuf),
}

/// One run of a declared tool's operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCall {
    /// The tool, one of the code entry's `tools`.
    pub tool: String,
    /// The operation, one of the tool's `operations`.
    pub op: String,
    /// The arguments: the first `params` fill `{1}`…`{N}`, the rest `{args}` (06.39).
    pub args: Vec<String>,
    /// The only codes the call takes findings of; what the operation prepares names each (`{code}`, a line per code).
    pub codes: Vec<String>,
    /// `{file}` / `{files}`: paths relative to where it runs, or absolute under the request's `tmp`.
    pub files: Vec<String>,
    /// `{base}`: a tree of the base the code laid out under the request's `tmp`.
    pub base: Option<PathBuf>,
    /// Where it runs.
    pub dir: RunDir,
}

impl ToolCall {
    /// The operation `op` of the tool `tool`, run in the unit with nothing handed to it.
    pub fn new(tool: &str, op: &str) -> ToolCall {
        ToolCall {
            tool: tool.to_owned(),
            op: op.to_owned(),
            args: Vec::new(),
            codes: Vec::new(),
            files: Vec::new(),
            base: None,
            dir: RunDir::Unit(String::new()),
        }
    }

    /// With these arguments.
    pub fn args<S: Into<String>>(mut self, args: impl IntoIterator<Item = S>) -> ToolCall {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    /// With these codes.
    pub fn codes<S: Into<String>>(mut self, codes: impl IntoIterator<Item = S>) -> ToolCall {
        self.codes.extend(codes.into_iter().map(Into::into));
        self
    }

    /// With these files.
    pub fn files<S: Into<String>>(mut self, files: impl IntoIterator<Item = S>) -> ToolCall {
        self.files.extend(files.into_iter().map(Into::into));
        self
    }

    /// With this base tree.
    pub fn base(mut self, base: impl Into<PathBuf>) -> ToolCall {
        self.base = Some(base.into());
        self
    }

    /// Run there.
    pub fn dir(mut self, dir: RunDir) -> ToolCall {
        self.dir = dir;
        self
    }
}

/// A finding read in the operation's output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolFinding {
    /// Its file, unit-relative (relative to the call's own directory for [`RunDir::Own`]); `None`: about no file.
    pub file: Option<String>,
    /// Its line, from 1.
    pub line: Option<u32>,
    /// Its column.
    pub column: Option<u32>,
    /// The tool's code.
    pub code: Option<String>,
    /// Its message.
    pub message: String,
    /// Whether it says that the tool could not read the file, whatever codes the call asks for.
    pub unread: bool,
    /// How much it weighs, per the operation's `levels`.
    pub severity: Severity,
    /// Every field read (a JSON item's fields, a pattern's groups).
    pub fields: BTreeMap<String, String>,
}

impl ToolFinding {
    /// The field `name`, empty when none was read.
    pub fn field(&self, name: &str) -> &str {
        self.fields.get(name).map_or("", String::as_str)
    }
}

/// The output of an operation without `findings`, passed through (06.51): what the tool produced is data for the
/// code (rendered SQL, rendered manifests, a report no form reads).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passed {
    /// Its exit code; `None` when a signal or the timeout ended it.
    pub exit: Option<i32>,
    /// Its standard output.
    pub stdout: String,
    /// Its standard error.
    pub stderr: String,
    /// Why it failed, as its output says (06.73), when it did.
    pub reason: String,
}

impl Passed {
    /// Whether it exited with one of `codes`.
    pub fn exited_with(&self, codes: &[i32]) -> bool {
        self.exit.is_some_and(|c| codes.contains(&c))
    }

    /// What a failure says: the tool's declared error lines, or its error output's last lines (06.73).
    pub fn failure(&self) -> &str {
        &self.reason
    }
}

/// What a tool call gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolAnswer {
    /// Its output, read: the findings (possibly none).
    Read(Vec<ToolFinding>),
    /// The operation says no findings: its output.
    Passed(Passed),
}

/// The port pack code runs declared tools through.
pub trait Tools: fmt::Debug {
    /// Runs `call` for the request the port was given with: the tool must be one it declares, the operation one its
    /// tool file declares. One that did not run, or ran without a result to read (an unavailable tool, a release that
    /// cannot do the operation, a usage error, a run not ready or failed), is [`SdkError::ToolUnavailable`].
    fn call(&self, call: &ToolCall) -> Result<ToolAnswer, SdkError>;
}

/// The port of a code kind that runs no tool (02.45: a probe, a prepare, a sandbox value, a type service): every call
/// is refused, saying so.
#[derive(Debug, Clone, Copy)]
pub struct Refused(pub CodeKind);

impl Tools for Refused {
    fn call(&self, call: &ToolCall) -> Result<ToolAnswer, SdkError> {
        Err(SdkError::RunsNoTool { kind: self.0, tool: call.tool.clone() })
    }
}
