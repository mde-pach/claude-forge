//! Running a declared tool from pack code (resolution 106): pack code names an operation of the tool's file and
//! what it hands it; the tool's file says the command line (06.33–06.42) and how its output is read (its reader,
//! 06.70–06.79). Pack code never builds a tool's argv or parses its diagnostics by hand.
//!
//! The port is [`Tools`]; forge-tools implements it over the run's tool table, and the composition root hands it
//! to pack code in [`crate::Ports`].

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

use crate::action::{ActionRequest, Note, Severity};
use crate::error::{SdkError, Slot};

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
    /// The codes a reader's written files name (`{code}`, one line per code).
    pub codes: Vec<String>,
    /// `{file}` / `{files}`: paths relative to where it runs, or absolute under the request's `tmp`.
    pub files: Vec<String>,
    /// `{base}`: a tree of the base the code laid out under the request's `tmp`.
    pub base: Option<PathBuf>,
    /// Where it runs.
    pub dir: RunDir,
    /// Its standard input, for an operation that reads it.
    pub stdin: Option<Vec<u8>>,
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
            stdin: None,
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

    /// With this standard input.
    pub fn stdin(mut self, bytes: impl Into<Vec<u8>>) -> ToolCall {
        self.stdin = Some(bytes.into());
        self
    }
}

/// A finding the operation's reader read.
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
    /// The message the reader made.
    pub message: String,
    /// How much it weighs, per the reader's `severity`.
    pub severity: Severity,
    /// Every field the reader read (a JSON item's fields, a pattern's groups).
    pub fields: BTreeMap<String, String>,
}

impl ToolFinding {
    /// The field `name`, empty when the reader read none.
    pub fn field(&self, name: &str) -> &str {
        self.fields.get(name).map_or("", String::as_str)
    }
}

/// The output of an operation without a reader, passed through (06.51): what the tool produced is data for the
/// code (rendered SQL, rendered manifests, a report no reader form reads).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passed {
    /// Its exit code; `None` when a signal or the timeout ended it.
    pub exit: Option<i32>,
    /// Its standard output.
    pub stdout: String,
    /// Its standard error.
    pub stderr: String,
}

impl Passed {
    /// Whether it exited with one of `codes`.
    pub fn exited_with(&self, codes: &[i32]) -> bool {
        self.exit.is_some_and(|c| codes.contains(&c))
    }

    /// Its last non-empty line of output, standard error first: what a failure says.
    pub fn last_line(&self) -> &str {
        [&self.stderr, &self.stdout]
            .into_iter()
            .find_map(|t| t.lines().rev().map(str::trim).find(|l| !l.is_empty()))
            .unwrap_or("no output")
    }
}

/// What a tool call gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolAnswer {
    /// The operation's reader read its output: the findings (possibly none).
    Read(Vec<ToolFinding>),
    /// The operation has no reader: its output.
    Passed(Passed),
    /// It did not run, or ran without a result to read: the note for the person (an unavailable tool, a release
    /// that cannot do the operation, a usage error, a reader's skip or failure).
    Skipped(Note),
}

/// The port pack code runs declared tools through.
pub trait Tools: fmt::Debug {
    /// Runs `call` for `req`: the tool must be one `req` declares, the operation one its tool file declares.
    fn call(&self, req: &ActionRequest, call: &ToolCall) -> Result<ToolAnswer, SdkError>;
}

/// The port of a call that runs no tool (a setup action, an ecosystem's code): every call is refused.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoTools;

impl Tools for NoTools {
    fn call(&self, _: &ActionRequest, call: &ToolCall) -> Result<ToolAnswer, SdkError> {
        Err(SdkError::Undeclared { slot: Slot::Tool, name: call.tool.clone() })
    }
}
