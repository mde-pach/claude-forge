//! A tool's diagnostics forms (spec 06 `diagnostics`, 06.78–06.82): how its plain output names files, locations,
//! summaries, fixes and unresolved imports. The same type is the file's schema and the model, its patterns
//! compiled once.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::tool_reader::{pattern, pattern_opt, patterns};
use crate::model::values::Pattern;

/// One form of a line that names a file (its `path` group).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiagLine {
    /// The pattern.
    #[serde(deserialize_with = "pattern")]
    #[schemars(with = "String")]
    pub pattern: Pattern,
    /// The message template; the rest of the line when absent.
    pub message: Option<String>,
    /// With `header`: the header line's form, its `path` the file of the `pattern` lines below it.
    #[serde(default, deserialize_with = "pattern_opt")]
    #[schemars(with = "Option<String>")]
    pub header: Option<Pattern>,
}

/// An unresolved-import line (06.82).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Unresolved {
    /// The line (its `module` group).
    #[serde(deserialize_with = "pattern")]
    #[schemars(with = "String")]
    pub pattern: Pattern,
    /// The ecosystem whose declared dependencies may provide it.
    pub ecosystem: String,
    /// A pattern of module names that are relative imports, never dependencies.
    #[serde(default, deserialize_with = "pattern_opt")]
    #[schemars(with = "Option<String>")]
    pub relative: Option<Pattern>,
}

/// A fix summary (06.81).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Fixes {
    /// The line that starts it.
    #[serde(deserialize_with = "pattern")]
    #[schemars(with = "String")]
    pub start: Pattern,
    /// A line naming a file (`path` group).
    #[serde(deserialize_with = "pattern")]
    #[schemars(with = "String")]
    pub file: Pattern,
    /// A line naming a code fixed in that file (`code` group).
    #[serde(deserialize_with = "pattern")]
    #[schemars(with = "String")]
    pub code: Pattern,
}

/// The `diagnostics` section.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Diagnostics {
    /// Line forms.
    #[serde(default)]
    pub lines: Vec<DiagLine>,
    /// Summary lines (06.78).
    #[serde(default, deserialize_with = "patterns")]
    #[schemars(with = "Vec<String>")]
    pub summary: Vec<Pattern>,
    /// Unresolved imports.
    pub unresolved: Option<Unresolved>,
    /// Fix summaries.
    pub fixes: Option<Fixes>,
}

impl Diagnostics {
    /// Whether `line` is a summary line of this tool (06.78).
    pub fn is_summary(&self, line: &str) -> bool {
        self.summary.iter().any(|r| r.is_match(line))
    }

    /// The files a fix run changed and the codes it fixed in each (06.81).
    pub fn fixed(&self, output: &str) -> Vec<(String, Vec<String>)> {
        let Some(f) = &self.fixes else {
            return Vec::new();
        };
        let mut out: Vec<(String, Vec<String>)> = Vec::new();
        let mut started = false;
        for line in output.lines() {
            if !started {
                started = f.start.is_match(line);
                continue;
            }
            if let Ok(Some(c)) = f.file.regex().captures(line)
                && let Some(p) = c.name("path")
            {
                out.push((p.as_str().to_owned(), Vec::new()));
            } else if let Ok(Some(c)) = f.code.regex().captures(line)
                && let (Some(code), Some(last)) = (c.name("code"), out.last_mut())
            {
                last.1.push(code.as_str().to_owned());
            }
        }
        out
    }
}

impl Unresolved {
    /// The module a diagnostic says cannot be imported (06.82), its text read alone, then as `[<code>] <message>`; a
    /// relative import gives nothing.
    pub fn module(&self, code: Option<&str>, message: &str) -> Option<String> {
        let named = |line: &str| Some(self.pattern.regex().captures(line).ok()??.name("module")?.as_str().to_owned());
        let module = named(message).or_else(|| named(&format!("[{}] {message}", code?)))?;
        (!self.relative.as_ref().is_some_and(|r| r.is_match(&module))).then_some(module)
    }
}
