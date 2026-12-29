//! Bytes written as the project's formatter would leave them (10.13). A tool whose tool file
//! declares an operation with `formats: stdin` (standard input in, the formatted bytes out, `{file}` naming the
//! path) is a formatter; which formatter covers a path is the caller's to say (the plan's active rules), as
//! [`Covering`]s.

use std::path::{Path, PathBuf};

use forge_packs::model::support::Formats;

use crate::ops::{OpCall, OpInputs, bind_resolved};
use crate::resolve::ResolvedTool;
use crate::runner::ToolRunner;
use forge_packs::Catalog;

/// Writing bytes as the project's formatter would leave them.
pub trait Format {
    /// `bytes`, to be written at `path` (repository-relative), as the active formatter covering `path` leaves them;
    /// the bytes unchanged when none covers it, or it fails, or prints nothing.
    fn format(&self, bytes: &[u8], path: &str) -> Vec<u8>;

    /// `text` as [`Format::format`] leaves it at `path`: as given where that is not text.
    fn format_text(&self, text: String, path: &str) -> String {
        String::from_utf8(self.format(text.as_bytes(), path)).unwrap_or(text)
    }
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
    /// The tool, as resolved in the unit; it is a formatter.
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
    catalog: &'w Catalog,
    runner: ToolRunner<'w>,
    covering: Vec<Covering<'a>>,
}

impl<'a, 'w> Formatters<'a, 'w> {
    /// The formatters `covering`, in order, run through `runner`.
    pub fn new(catalog: &'w Catalog, runner: ToolRunner<'w>, covering: Vec<Covering<'a>>) -> Formatters<'a, 'w> {
        Formatters { catalog, runner, covering }
    }
}

impl Format for Formatters<'_, '_> {
    fn format(&self, bytes: &[u8], path: &str) -> Vec<u8> {
        let unchanged = || bytes.to_vec();
        let Some(c) = self.covering.iter().find(|c| (c.covers)(path)) else {
            return unchanged();
        };
        let Some(op) = self.catalog.tool(&c.tool.tool).and_then(|s| s.formats(Formats::Stdin)).cloned() else {
            return unchanged();
        };
        // 06.177: the formatter leaves it out
        let root = c.dir.ancestors().nth(Path::new(&c.unit).components().count());
        let given =
            |root| crate::config::given(self.catalog.tool(&c.tool.tool)?, root, &c.unit, vec![path.to_owned()]).pop();
        if root.and_then(given).is_none() {
            return unchanged();
        }
        let call = OpCall { tool: c.tool.tool.clone(), op, args: Vec::new() };
        let Ok(bound) = bind_resolved(self.catalog, c.tool.clone(), &call) else {
            return unchanged();
        };
        let file = match c.unit.as_str() {
            "" => path,
            unit => path.strip_prefix(unit).and_then(|r| r.strip_prefix('/')).unwrap_or(path),
        };
        let inputs = OpInputs {
            files: vec![file.to_owned()],
            stdin: Some(bytes.to_vec()),
            cwd: Some(c.dir.clone()),
            unit: Some(c.unit.clone()),
            ..OpInputs::default()
        };
        match bound.run(&self.runner, &inputs).output() {
            Ok(out) if out.code() == Some(0) && !out.stdout.is_empty() => out.stdout.into_bytes(),
            Ok(_) | Err(_) => unchanged(),
        }
    }
}
