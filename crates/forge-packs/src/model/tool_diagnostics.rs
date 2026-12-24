//! A tool's diagnostics forms (spec 06 `diagnostics`, 06.78–06.82): how its plain output names files, locations,
//! summaries, fixes and unresolved imports. The same type is the file's schema and the model, its patterns
//! compiled once.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use forge_core::template::Template;

use crate::ids::EcosystemId;
use crate::model::tool_reader::FieldHole;
use crate::model::values::Pattern;

/// One form of a line that says what the tool found: about the file its `path` group names, else about the whole run.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DiagLine {
    /// The pattern.
    pub pattern: Pattern,
    /// The message, over the pattern's groups; its `message` group, else the whole line, when absent.
    pub message: Option<Template<FieldHole>>,
    /// With `header`: the header line's form, its `path` the file of the `pattern` lines below it.
    pub header: Option<Pattern>,
}

/// An unresolved-import line (06.82).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Unresolved {
    /// The line (its `module` group).
    pub(crate) pattern: Pattern,
    /// The ecosystem whose declared dependencies may provide it.
    #[schemars(with = "String")]
    pub ecosystem: EcosystemId,
    /// A pattern of module names that are relative imports, never dependencies.
    pub(crate) relative: Option<Pattern>,
}

/// A fix summary (06.81).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Fixes {
    /// The line that starts it.
    pub(crate) start: Pattern,
    /// A line naming a file (`path` group).
    pub(crate) file: Pattern,
    /// A line naming a code fixed in that file (`code` group).
    pub(crate) code: Pattern,
}

/// The `diagnostics` section.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Diagnostics {
    /// Line forms.
    #[serde(default)]
    pub lines: Vec<DiagLine>,
    /// Summary lines (06.78).
    #[serde(default)]
    pub(crate) summary: Vec<Pattern>,
    /// Unresolved imports.
    pub unresolved: Option<Unresolved>,
    /// Fix summaries.
    pub(crate) fixes: Option<Fixes>,
}

/// The groups a line's pattern gives a finding from; its message may name any of its pattern.
const OF_A_LINE: &[&str] = &["path", "line", "column", "code", "message"];

impl Diagnostics {
    /// The names that say nothing here, each with where it is written: a message's that is no group of its pattern, and a
    /// pattern's groups that neither the finding nor the message reads.
    pub(crate) fn unknown(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for (i, l) in self.lines.iter().enumerate() {
            let at = |key: &str| format!("/lines/{i}/{key}");
            let named: Vec<&str> = l.message.iter().flat_map(Template::holes).map(FieldHole::as_str).collect();
            let groups: Vec<&str> = l.pattern.groups().collect();
            let missing = named.iter().filter(|n| !groups.contains(n)).map(|n| (at("message"), format!("{{{n}}}")));
            out.extend(missing);
            let unread = groups.iter().filter(|g| !OF_A_LINE.contains(g) && !named.contains(g));
            out.extend(unread.map(|g| (at("pattern"), format!("the group {g}"))));
            let header = l.header.iter().flat_map(Pattern::groups).filter(|g| *g != "path");
            out.extend(header.map(|g| (at("header"), format!("the group {g}"))));
        }
        let one = |p: &Pattern, at: &str, group: &str| {
            let of = |g: &str| (at.to_owned(), format!("the group {g}"));
            p.groups().filter(|g| *g != group).map(of).collect::<Vec<_>>()
        };
        if let Some(u) = &self.unresolved {
            out.extend(one(&u.pattern, "/unresolved/pattern", "module"));
        }
        if let Some(f) = &self.fixes {
            out.extend(one(&f.file, "/fixes/file", "path"));
            out.extend(one(&f.code, "/fixes/code", "code"));
        }
        out
    }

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
            if let Some(path) = f.file.named(line, "path") {
                out.push((path.to_owned(), Vec::new()));
            } else if let (Some(code), Some(last)) = (f.code.named(line, "code"), out.last_mut()) {
                last.1.push(code.to_owned());
            }
        }
        out
    }
}

impl Unresolved {
    /// The module a diagnostic says cannot be imported (06.82), its text read alone, then as `[<code>] <message>`; a
    /// relative import gives nothing.
    pub fn module(&self, code: Option<&str>, message: &str) -> Option<String> {
        let named = |line: &str| self.pattern.named(line, "module").map(str::to_owned);
        let module = named(message).or_else(|| named(&format!("[{}] {message}", code?)))?;
        (!self.relative.as_ref().is_some_and(|r| r.is_match(&module))).then_some(module)
    }
}
