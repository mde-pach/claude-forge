//! Bytes written as the project's formatter would leave them (10.13, resolution 118). A tool whose tool file
//! declares the operation [`FORMAT_OP`] (standard input in, the formatted bytes out, `{file}` naming the path) is a
//! formatter; which formatter covers a path is the caller's to say (the plan's active rules), as [`Covering`]s.

use std::path::PathBuf;

use forge_packs::ids::OpName;
use forge_packs::model::support::OpFiles;

use crate::ops::{OpCall, OpInputs, OpOutcome, bind_resolved};
use crate::resolve::ResolvedTool;
use crate::runner::ToolRunner;
use crate::spec::{InputMode, ToolSpec, ToolSpecs};

/// The operation that formats bytes: it reads them on standard input, prints them formatted, and takes one
/// `{file}`, the path they are written at.
pub const FORMAT_OP: &str = "format";

/// The `format` operation's name.
pub fn format_op() -> Option<OpName> {
    OpName::parse(FORMAT_OP).ok()
}

/// Whether the tool formats bytes: it declares the `format` operation.
pub fn formats(spec: &ToolSpec) -> bool {
    format_op().is_some_and(|op| spec.ops.contains_key(&op))
}

/// Why a tool's `format` operation is refused at load: it must read standard input and take one file.
pub(crate) fn format_shape(spec: &ToolSpec) -> Option<String> {
    let decl = spec.ops.get(&format_op()?)?;
    (decl.input != InputMode::Stdin || decl.files != OpFiles::One).then(|| {
        format!(
            "{FORMAT_OP}: it reads standard input and takes one file (`stdin: true`, `files: one`)"
        )
    })
}

/// Writing bytes as the project's formatter would leave them.
pub trait Format {
    /// `bytes`, to be written at `path` (repository-relative), as the active formatter covering `path` leaves them;
    /// the bytes unchanged when none covers it, or it fails, or prints nothing.
    fn format(&self, bytes: &[u8], path: &str) -> Vec<u8>;
}

/// No formatter: the bytes as given (`forge remove`, the user level, a caller without a runner).
#[derive(Debug, Clone, Copy, Default)]
pub struct Unformatted;

impl Format for Unformatted {
    fn format(&self, bytes: &[u8], _: &str) -> Vec<u8> {
        bytes.to_vec()
    }
}

/// One active formatter: the resolved tool, the unit it runs in, and the paths it covers there.
pub struct Covering<'a> {
    /// The tool, as resolved in the unit; it declares `format`.
    pub tool: ResolvedTool,
    /// The unit's directory: absolute, where it runs.
    pub dir: PathBuf,
    /// The unit's repository-relative directory (`""` for the root): `{file}` is relative to it.
    pub unit: String,
    /// Whether it covers a repository-relative path.
    pub covers: Box<dyn Fn(&str) -> bool + 'a>,
}

/// The project's active formatters, the first covering a path formatting it.
pub struct Formatters<'a, 'w> {
    specs: &'w ToolSpecs,
    runner: ToolRunner<'w>,
    covering: Vec<Covering<'a>>,
}

impl<'a, 'w> Formatters<'a, 'w> {
    /// The formatters `covering`, in order, run through `runner`.
    pub fn new(
        specs: &'w ToolSpecs,
        runner: ToolRunner<'w>,
        covering: Vec<Covering<'a>>,
    ) -> Formatters<'a, 'w> {
        Formatters {
            specs,
            runner,
            covering,
        }
    }
}

impl Format for Formatters<'_, '_> {
    fn format(&self, bytes: &[u8], path: &str) -> Vec<u8> {
        let unchanged = || bytes.to_vec();
        let Some(c) = self.covering.iter().find(|c| (c.covers)(path)) else {
            return unchanged();
        };
        let Some(op) = format_op() else {
            return unchanged();
        };
        let call = OpCall {
            tool: c.tool.tool.clone(),
            op,
            args: Vec::new(),
        };
        let Ok(bound) = bind_resolved(self.specs, c.tool.clone(), &call) else {
            return unchanged();
        };
        let file = match c.unit.as_str() {
            "" => path,
            unit => path
                .strip_prefix(unit)
                .and_then(|r| r.strip_prefix('/'))
                .unwrap_or(path),
        };
        let inputs = OpInputs {
            files: vec![file.to_owned()],
            stdin: Some(bytes.to_vec()),
            cwd: Some(c.dir.clone()),
            ..OpInputs::default()
        };
        match bound.run(&self.runner, &inputs) {
            OpOutcome::Ran(out) if out.code() == Some(0) && !out.stdout.is_empty() => {
                out.stdout.into_bytes()
            }
            OpOutcome::Ran(_) | OpOutcome::Usage(_) | OpOutcome::Failed(_) => unchanged(),
        }
    }
}
