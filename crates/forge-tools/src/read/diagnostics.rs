//! Diagnostics forms (06.78–06.82): how a tool's plain output names files, locations, summaries, fixes and
//! unresolved imports. They read an operation that has no reader (06.80), with exactly the forms of the tools
//! the enforcement calls; the location form `path:line[:column]` always applies.

use std::sync::OnceLock;

use fancy_regex::Regex;
use forge_core::ids::ToolId;
use forge_packs::model::Section;
use serde::Deserialize;
use serde_json::Value;

use super::Hit;
use crate::spec::SpecError;

#[derive(Deserialize, Default)]
struct DiagnosticsWire {
    lines: Option<Vec<DiagLineWire>>,
    messages: Option<Vec<MessageWire>>,
    summary: Option<Vec<String>>,
    excerpt: Option<Value>,
    unresolved: Option<UnresolvedWire>,
    fixes: Option<FixesWire>,
}

#[derive(Deserialize)]
struct DiagLineWire {
    pattern: String,
    message: Option<String>,
    error: Option<bool>,
    location: Option<bool>,
    header: Option<String>,
    test: Option<bool>,
}

#[derive(Deserialize)]
struct MessageWire {
    heading: String,
    text: String,
    info: Option<String>,
}

#[derive(Deserialize)]
struct UnresolvedWire {
    pattern: String,
    ecosystem: String,
    relative: Option<String>,
}

#[derive(Deserialize)]
struct FixesWire {
    start: String,
    file: String,
    code: String,
}

/// What a diagnostics line names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineKind {
    /// A finding in a file (the default).
    Finding,
    /// An error, whatever its own level says (`error: true`).
    Error,
    /// Only a location, attached to the message around it (`location: true`).
    Location,
    /// A header naming the file of the lines below it (`header: <group>`).
    Header(String),
    /// A failing test (`test: true`).
    Test,
}

/// One form of a line that names a file (its `path` group).
#[derive(Debug, Clone)]
pub struct DiagLine {
    /// The pattern.
    pub pattern: Regex,
    /// The message template; the rest of the line when absent.
    pub message: Option<String>,
    /// What it names.
    pub kind: LineKind,
    /// With `header`: the header line's form, its `path` the file of the `pattern` lines below it.
    pub header: Option<Regex>,
}

/// A diagnostic whose message sits below its own line.
#[derive(Debug, Clone)]
pub struct MessageForm {
    /// The heading line.
    pub heading: Regex,
    /// The text lines.
    pub text: Regex,
    /// An info line, when the form has one.
    pub info: Option<Regex>,
}

/// An unresolved-import line (06.82).
#[derive(Debug, Clone)]
pub struct Unresolved {
    /// The line (its `module` group).
    pub pattern: Regex,
    /// The ecosystem whose declared dependencies may provide it.
    pub ecosystem: String,
    /// A pattern of module names that are relative imports, never dependencies.
    pub relative: Option<Regex>,
}

/// A fix summary (06.81).
#[derive(Debug, Clone)]
pub struct Fixes {
    /// The line that starts it.
    pub start: Regex,
    /// A line naming a file (`path` group).
    pub file: Regex,
    /// A line naming a code fixed in that file (`code` group).
    pub code: Regex,
}

/// The `diagnostics` section.
#[derive(Debug, Clone, Default)]
pub struct DiagnosticsSpec {
    /// Line forms.
    pub lines: Vec<DiagLine>,
    /// Message forms.
    pub messages: Vec<MessageForm>,
    /// Summary lines (06.78).
    pub summary: Vec<Regex>,
    /// How a phase's failure output is excerpted (chapter 08's to apply), as validated.
    pub excerpt: Option<Value>,
    /// Unresolved imports.
    pub unresolved: Option<Unresolved>,
    /// Fix summaries.
    pub fixes: Option<Fixes>,
}

fn compile(tool: &ToolId, p: &str) -> Result<Regex, SpecError> {
    Regex::new(p).map_err(|e| SpecError {
        tool: tool.clone(),
        section: "diagnostics",
        why: e.to_string(),
    })
}

impl DiagnosticsSpec {
    pub(crate) fn parse(tool: &ToolId, s: &Section) -> Result<DiagnosticsSpec, SpecError> {
        let w: DiagnosticsWire = crate::spec::section(tool, "diagnostics", s)?.unwrap_or_default();
        let mut lines = Vec::new();
        for l in w.lines.unwrap_or_default() {
            let header = l.header.as_deref().map(|h| compile(tool, h)).transpose()?;
            let kind = match (l.header, l.error, l.location, l.test) {
                (Some(h), ..) => LineKind::Header(h),
                (None, Some(true), ..) => LineKind::Error,
                (None, _, Some(true), _) => LineKind::Location,
                (None, _, _, Some(true)) => LineKind::Test,
                _ => LineKind::Finding,
            };
            lines.push(DiagLine {
                pattern: compile(tool, &l.pattern)?,
                message: l.message,
                kind,
                header,
            });
        }
        let mut messages = Vec::new();
        for m in w.messages.unwrap_or_default() {
            messages.push(MessageForm {
                heading: compile(tool, &m.heading)?,
                text: compile(tool, &m.text)?,
                info: m.info.map(|i| compile(tool, &i)).transpose()?,
            });
        }
        let summary = w
            .summary
            .unwrap_or_default()
            .iter()
            .map(|p| compile(tool, p))
            .collect::<Result<_, _>>()?;
        let unresolved = match w.unresolved {
            Some(u) => Some(Unresolved {
                pattern: compile(tool, &u.pattern)?,
                ecosystem: u.ecosystem,
                relative: u.relative.map(|r| compile(tool, &r)).transpose()?,
            }),
            None => None,
        };
        let fixes = match w.fixes {
            Some(f) => Some(Fixes {
                start: compile(tool, &f.start)?,
                file: compile(tool, &f.file)?,
                code: compile(tool, &f.code)?,
            }),
            None => None,
        };
        Ok(DiagnosticsSpec {
            lines,
            messages,
            summary,
            excerpt: w.excerpt,
            unresolved,
            fixes,
        })
    }

    /// Whether `line` is a summary line of this tool (06.78).
    pub fn is_summary(&self, line: &str) -> bool {
        self.summary
            .iter()
            .any(|r| r.is_match(line).unwrap_or(false))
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
                started = f.start.is_match(line).unwrap_or(false);
                continue;
            }
            if let Ok(Some(c)) = f.file.captures(line)
                && let Some(p) = c.name("path")
            {
                out.push((p.as_str().to_owned(), Vec::new()));
            } else if let Ok(Some(c)) = f.code.captures(line)
                && let (Some(code), Some(last)) = (c.name("code"), out.last_mut())
            {
                last.1.push(code.as_str().to_owned());
            }
        }
        out
    }

    /// The module an unresolved-import line names and the ecosystem that may provide it (06.82); a relative
    /// import gives nothing.
    pub fn unresolved(&self, line: &str) -> Option<(String, &str)> {
        let u = self.unresolved.as_ref()?;
        let c = u.pattern.captures(line).ok()??;
        let module = c.name("module")?.as_str().to_owned();
        if u.relative
            .as_ref()
            .is_some_and(|r| r.is_match(&module).unwrap_or(false))
        {
            return None;
        }
        Some((module, u.ecosystem.as_str()))
    }
}

/// The location form that always applies (06.80): `path:line[:column][:] message`.
fn location_form() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(?P<path>[^\s:]+\.[^\s:]+):(?P<line>[0-9]+)(?::(?P<column>[0-9]+))?:?\s*(?P<message>.*)$").ok()
    })
    .as_ref()
}

fn hit_of(c: &fancy_regex::Captures<'_, str>, message: Option<&str>, raw: &str) -> Option<Hit> {
    let path = c.name("path")?.as_str().to_owned();
    let line = c.name("line").and_then(|m| m.as_str().parse().ok());
    let column = c.name("column").and_then(|m| m.as_str().parse().ok());
    let code = c.name("code").map(|m| m.as_str().to_owned());
    let text = match message {
        Some(t) => t.to_owned(),
        None => c
            .name("message")
            .map_or_else(|| raw.trim().to_owned(), |m| m.as_str().trim().to_owned()),
    };
    Some(Hit::located(path, line, column, code, text))
}

/// Reads the output of an operation that has no reader (06.80) with `forms` (the tools the enforcement calls):
/// summary lines dropped (a run that printed only summary lines keeps them as one finding, 06.78), each line
/// matched against the tools' line forms, then the location form. Lines nothing matches are left to the phase's
/// excerpt (chapter 08).
pub fn read_plain(forms: &[&DiagnosticsSpec], text: &str) -> Vec<Hit> {
    let mut hits = Vec::new();
    let mut summaries = Vec::new();
    let mut other = false;
    // the file the last header line named, for the grouped lines below it
    let mut under: Option<String> = None;
    for raw in text.lines() {
        if raw.trim().is_empty() {
            continue;
        }
        if forms.iter().any(|f| f.is_summary(raw)) {
            summaries.push(raw.trim().to_owned());
            continue;
        }
        other = true;
        let grouped = forms
            .iter()
            .flat_map(|f| f.lines.iter())
            .filter_map(|l| l.header.as_ref().map(|h| (h, l)));
        let mut header_line = false;
        let mut in_group = None;
        for (h, l) in grouped {
            if let Ok(Some(c)) = h.captures(raw)
                && let Some(p) = c.name("path")
            {
                under = Some(p.as_str().to_owned());
                header_line = true;
                break;
            }
            if let (Some(path), Ok(Some(c))) = (under.as_ref(), l.pattern.captures(raw)) {
                let line = c.name("line").and_then(|m| m.as_str().parse().ok());
                let column = c.name("column").and_then(|m| m.as_str().parse().ok());
                let code = c.name("code").map(|m| m.as_str().to_owned());
                let text = match &l.message {
                    Some(t) => t.clone(),
                    None => c
                        .name("message")
                        .map_or_else(|| raw.trim().to_owned(), |m| m.as_str().trim().to_owned()),
                };
                in_group = Some(Hit::located(path.clone(), line, column, code, text));
                break;
            }
        }
        if header_line {
            continue;
        }
        if let Some(hit) = in_group {
            hits.push(hit);
            continue;
        }
        let own = forms
            .iter()
            .flat_map(|f| f.lines.iter())
            .filter(|l| l.header.is_none())
            .find_map(|l| {
                let c = l.pattern.captures(raw).ok()??;
                matches!(l.kind, LineKind::Finding | LineKind::Error | LineKind::Test)
                    .then(|| hit_of(&c, l.message.as_deref(), raw))
                    .flatten()
            });
        let hit = own.or_else(|| {
            let c = location_form()?.captures(raw).ok()??;
            hit_of(&c, None, raw)
        });
        hits.extend(hit);
    }
    if !other && !summaries.is_empty() {
        hits.push(Hit::whole(summaries.join("\n")));
    }
    hits
}
