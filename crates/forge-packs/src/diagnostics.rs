//! How a tool's output names files and failures (§16.5 `diagnostics`), for the checks that read a
//! run's output as diagnostics rather than through a reader: the lint, typecheck and format runs
//! whose failures are placed on the files they name (§10.4), and the excerpt of a failed run
//! (a test run's). The engine knows one form itself, `path:line[:column]` (and `--> ` before it);
//! every other form is a tool's, declared by its adapter:
//!
//! - `lines`: a line that names a file (`Would reformat: <path>`), a location of another form
//!   (`<path>(<line>,<column>)`), a file's diagnostics listed below it (ESLint's `stylish`), or a
//!   failing test's file;
//! - `excerpt`: the lines a failed run's excerpt shows first: the summary, then each failure's;
//! - `fixes`: the summary of what a fix run fixed, file by file (ruff's `--show-fixes`).

use std::sync::{Arc, LazyLock};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::adapter::Adapters;

/// An adapter's `diagnostics`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Diagnostics {
    /// The forms of the lines that name a file, tried in order after the engine's
    /// `path:line[:column]`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<DiagLine>,
    /// The lines a failed run's excerpt shows first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<Excerpt>,
    /// A line saying an import was not resolved: when a dependency the project declares
    /// provides the module, the environment lacks it (a note, §10.4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unresolved: Option<Unresolved>,
    /// The summary a fix run prints of what it fixed: the codes it fixed in each file, which the
    /// note on a file the fix changed names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixes: Option<Fixes>,
    /// The diagnostics whose message is on the lines below their own (Biome's `  × <text>` under
    /// `<path>:<line>:<column> <category>  FIXABLE  ━━━`): each is read as one line,
    /// `<its line>: <message>`, and the lines below it are dropped.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub messages: Vec<MessageForm>,
    /// Regular expressions (Rust's syntax, on the line without colour codes): the lines a run
    /// prints about the whole run, not about one finding (ruff's `Found 2 errors.`, Biome's
    /// `Checked 12 files in 3ms.`, a launcher's `error: "tsc" exited with code 2`). They are
    /// dropped from the findings, not added to the last one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub totals: Vec<String>,
}

/// A diagnostic whose message is below its line (Rust's syntax).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MessageForm {
    /// The end of a diagnostic's line that heads its block (`'\s+(FIXABLE\s+)?━+\s*$'`); what
    /// it matches is noise, removed from the line. The block is the blank and indented lines
    /// below it, up to the next such line.
    #[schemars(length(min = 1))]
    pub heading: String,
    /// The block's line holding the message, group `text` (`'^\s+[×!] (?P<text>\S.*)$'`); the
    /// first that matches is taken.
    #[schemars(length(min = 1))]
    pub text: String,
    /// A block line saying the block is a notice, not a diagnostic (Biome's `  i <text>` in a
    /// block with no `×` or `!` line: a configuration's schema version, a suggestion): such a
    /// block is dropped. Rust's syntax.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub info: Option<String>,
}

/// A fix run's summary (Rust's syntax, on whole lines): it starts at a line matching `start` and
/// ends at an empty line; in it, a line matching `file` names the file (group `path`) the lines
/// matching `code` below it are about (group `code`, one fixed code each).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Fixes {
    /// The line the summary starts at (`'^Fixed (.* )?error'`).
    #[schemars(length(min = 1))]
    pub start: String,
    /// A line naming a file, group `path` (`'^- (?P<path>.*):$'`).
    #[schemars(length(min = 1))]
    pub file: String,
    /// A line naming a code fixed in that file, group `code`.
    #[schemars(length(min = 1))]
    pub code: String,
}

/// An unresolved import's line (Rust's syntax, anywhere in the line), its group `module`; the
/// module's providers are `ecosystem`'s declared dependencies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Unresolved {
    /// A regular expression with a group `module` (ty's `Cannot resolve imported module`).
    #[schemars(length(min = 1))]
    pub pattern: String,
    /// The ecosystem id (`pypi`).
    pub ecosystem: String,
    /// A module starting with this is relative: never a dependency's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relative: Option<String>,
}

impl Unresolved {
    /// `pattern`, compiled once per process.
    pub fn regex(&self) -> Option<&'static regex::Regex> {
        use std::collections::HashMap;
        use std::sync::Mutex;
        static CACHE: LazyLock<Mutex<HashMap<String, Option<&'static regex::Regex>>>> =
            LazyLock::new(Mutex::default);
        let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        *cache.entry(self.pattern.clone()).or_insert_with(|| {
            regex::Regex::new(&self.pattern)
                .ok()
                .map(|r| &*Box::leak(Box::new(r)))
        })
    }
}

/// A form of line that names a file: a regular expression (Rust's syntax, on the line without
/// colour codes, from its start) whose group `path` is the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiagLine {
    /// The line (without `header`: it names the file, group `path`); with `header`, a
    /// diagnostic of the file the header named, reported as `<path>:<the line, unindented>`.
    #[schemars(length(min = 1))]
    pub pattern: String,
    /// A line naming a file alone (group `path`), its diagnostics on the indented lines below it
    /// that match `pattern`; any other line that is not indented ends it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<String>,
    /// The match is a location (groups `path`, `line`, and `column`): what follows it is the
    /// diagnostic's text, as after `path:line:column`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub location: bool,
    /// The line is an error, whatever its words (a formatter's file list).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub error: bool,
    /// It names a failing test's file: no diagnostic, only a path a workspace package's run
    /// prints relative to the package.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub test: bool,
    /// What a line naming a file and saying nothing else about it means (`[warn] <path>`:
    /// `This file is not formatted as Prettier writes it.`): the finding's text there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// The lines a failed run's excerpt shows first: the run's summary, then each failure's lines.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Excerpt {
    /// Regular expressions: a matching line is the run's summary (`=== 2 failed ===`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub summary: Vec<String>,
    /// A failure's lines, the first form that matches a line taking it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<FailureLine>,
}

/// A form of a failure's line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FailureLine {
    /// A regular expression on the line (`'^ *FAIL  '`).
    #[schemars(length(min = 1))]
    pub pattern: String,
    /// The line begins a failure: the counts of this tool's `most` start again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub section: bool,
    /// At most this many such lines per failure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1))]
    pub most: Option<usize>,
    /// The line opens a block of the failure's lines, of which only some are shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<Block>,
}

/// A failure's block: from the line after the one that opened it to a line matching `until` (or
/// a summary line, or another block's start). Of its lines that `skip` does not match, the first
/// and those matching `keep` are shown, `lines` at most; then the first matching `frame` and not
/// `frame_not`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Block {
    /// A regular expression on the line that ends the block (`'⎯'`).
    pub until: String,
    /// A regular expression on lines passed over (source excerpts, blank lines).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skip: Option<String>,
    /// At most this many lines shown.
    #[schemars(range(min = 1))]
    pub lines: usize,
    /// A regular expression on the lines shown besides the first (`'Error|[Ee]xpected'`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep: Option<String>,
    /// A regular expression on the stack frame line shown last (`'❯'`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<String>,
    /// A regular expression a shown frame must not match (`node_modules`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_not: Option<String>,
}

impl Diagnostics {
    /// What is wrong with it beyond its fields' types: its patterns parse, and those that name a
    /// file have a group `path` (a location's, `line` too).
    pub fn check(&self) -> Result<(), String> {
        let re = |what: &str, p: &str| {
            regex::Regex::new(p)
                .map_err(|e| format!("diagnostics: {what} {p:?} does not parse: {e}"))
        };
        let group = |what: &str, p: &str, g: &str| -> Result<(), String> {
            if re(what, p)?.capture_names().flatten().any(|n| n == g) {
                Ok(())
            } else {
                Err(format!("diagnostics: {what} {p:?} has no group {g}"))
            }
        };
        for l in &self.lines {
            match &l.header {
                Some(h) => {
                    group("header", h, "path")?;
                    re("pattern", &l.pattern)?;
                    if l.location || l.test {
                        return Err(
                            "diagnostics: a header's lines are neither a location nor a test's"
                                .into(),
                        );
                    }
                }
                None => group("pattern", &l.pattern, "path")?,
            }
            if l.location {
                group("pattern", &l.pattern, "line")?;
            }
            if l.test && (l.location || l.error) {
                return Err(format!(
                    "diagnostics: {:?}: a test's line is neither a location nor an error",
                    l.pattern
                ));
            }
        }
        for m in &self.messages {
            re("messages heading", &m.heading)?;
            group("messages text", &m.text, "text")?;
        }
        if let Some(u) = &self.unresolved {
            group("unresolved", &u.pattern, "module")?;
        }
        if let Some(f) = &self.fixes {
            re("fixes start", &f.start)?;
            group("fixes file", &f.file, "path")?;
            group("fixes code", &f.code, "code")?;
        }
        if let Some(e) = &self.excerpt {
            for s in &e.summary {
                re("excerpt summary", s)?;
            }
            for f in &e.failures {
                re("excerpt failure", &f.pattern)?;
                if let Some(b) = &f.block {
                    for p in [
                        Some(&b.until),
                        b.skip.as_ref(),
                        b.keep.as_ref(),
                        b.frame.as_ref(),
                        b.frame_not.as_ref(),
                    ]
                    .into_iter()
                    .flatten()
                    {
                        re("excerpt block", p)?;
                    }
                }
            }
        }
        Ok(())
    }
}

/// The `diagnostics` of every adapter of a repository (the built-in ones', less those a local
/// adapter replaces, and the local ones'), by tool name. The built-in ones are read from the
/// build's index, without parsing their adapters.
pub fn of(adapters: &Adapters) -> Arc<Vec<(String, Diagnostics)>> {
    static BUILTIN: LazyLock<Arc<Vec<(String, Diagnostics)>>> = LazyLock::new(|| {
        Arc::new(
            crate::adapter::builtin_index()
                .iter()
                .filter_map(|b| {
                    let d: Diagnostics = serde_json::from_str(b.diagnostics?).ok()?;
                    Some((b.tool.to_string(), d))
                })
                .collect(),
        )
    });
    if adapters.builtin_only() {
        return BUILTIN.clone();
    }
    let local: Vec<_> = adapters.local_adapters().collect();
    let mut out: Vec<(String, Diagnostics)> = BUILTIN
        .iter()
        .filter(|(t, _)| !local.iter().any(|a| a.tool == *t))
        .cloned()
        .collect();
    out.extend(
        local
            .iter()
            .filter_map(|a| a.diagnostics.clone().map(|d| (a.tool.clone(), d))),
    );
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Arc::new(out)
}
