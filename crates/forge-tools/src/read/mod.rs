//! Readers (06.70–06.83): how one operation's output becomes findings. A [`Reader`] is forge-packs' typed
//! `read.<op>` section; [`read`] reads one run's output into [`Hit`]s (or a typed skip with its note), and a hit
//! becomes a core [`Finding`] of the rule that ran it.
//!
//! What a reader decides about the run around it (which files it gets, `each`, `writes`, copies, the base,
//! `shared`, attribution) is carried out by the run (forge-check, chapter 08).

pub mod diagnostics;
pub mod json;
mod lines;

pub use lines::read_items;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use forge_core::ids::{RuleId, ToolId};
use forge_core::output::{Finding, Location, Note, NoteKind, Position, Severity};
use forge_core::template::Template;
use forge_packs::model::support::Errors;
pub use forge_packs::model::tool_diagnostics::Diagnostics;
pub use forge_packs::model::tool_reader::{
    ArgsFrom, Attribute, BaseCopy, CannotHole, Each, FailsOn, FilesFrom, Format, LinePattern, LineRead, LineRole,
    Locating, NoBase, Reader, ReportFile, Written, WrittenFrom,
};
use forge_packs::model::tool_reader::{FailsHole, FieldHole, SkipHole};

use crate::output::ToolOutput;

/// Whether a finding is reported by every enforcement or by the first that reads it (`once`, 06.72).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Once {
    /// Every enforcement.
    Each,
    /// The first.
    First,
}

/// Reads one run's output (06.73–06.79): the exit status classified, skips, then the lines or the JSON report.
pub fn read(reader: &Reader, out: &ToolOutput, ctx: &ReadContext<'_>) -> ReadOutcome {
    let both = out.both();
    let status = out.code().unwrap_or(-1);
    let ok = reader.exit.ok.contains(&status);
    let found = reader.exit.found.contains(&status);
    if !ok && let Some(s) = reader.skips.iter().find(|s| s.pattern.is_match(&both)) {
        return ReadOutcome::Skipped(ctx.note(
            NoteKind::Machine,
            s.says.fill(|h| match h {
                SkipHole::Tool => ctx.tool.as_str().into(),
                SkipHole::File => ctx.file.unwrap_or_default().into(),
                SkipHole::Dir => ctx.dir.unwrap_or_default().into(),
            }),
        ));
    }
    let could_not = || {
        let why = Errors::failure(ctx.errors, &out.stdout, &out.stderr);
        let kind = match reader.fails_on {
            FailsOn::Forge => NoteKind::ForgeFailure,
            FailsOn::Machine => NoteKind::Machine,
        };
        let says = reader.fails.as_ref().map(|t| {
            t.fill(|h| match h {
                FailsHole::Tool => ctx.tool.as_str().into(),
                FailsHole::File => ctx.file.unwrap_or_default().into(),
                FailsHole::Dir => ctx.dir.unwrap_or_default().into(),
                FailsHole::Why => why.as_str().into(),
                FailsHole::Status => status.to_string().into(),
            })
        });
        ReadOutcome::Skipped(ctx.note(kind, says.unwrap_or_else(|| format!("{} could not run ({why})", ctx.tool))))
    };
    if !ok && !found {
        return could_not();
    }
    let text = match (&reader.report, ctx.report) {
        (ReportFile::Output, _) => both.clone(),
        (_, Some(r)) => crate::output::strip_ansi(r),
        (_, None) => String::new(),
    };
    let hits =
        match read_items(&reader.read, reader.locating, &text, status, ctx) {
            Ok(h) => h,
            Err(why) => {
                return ReadOutcome::Skipped(ctx.note(
                    NoteKind::ForgeFailure,
                    format!("not checked: {}'s report could not be read: {why}", ctx.tool),
                ));
            }
        };
    if found && hits.is_empty() {
        return could_not();
    }
    ReadOutcome::Hits(hits)
}

// ---------------------------------------------------------------------------------------------------------------
// Reading

/// A finding read from a tool, before it is a rule's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// Its repository-relative path; `None`: about no file.
    pub path: Option<String>,
    /// Its line; `None` with a path: about the whole file.
    pub line: Option<u32>,
    /// Its column.
    pub column: Option<u32>,
    /// The tool's code.
    pub code: Option<String>,
    /// Its message.
    pub message: String,
    /// Whether it blocks.
    pub severity: Severity,
    /// Every field read (for attribution keys).
    pub fields: BTreeMap<String, String>,
    /// The values of list fields.
    pub lists: BTreeMap<String, Vec<String>>,
    /// Whether only the first enforcement reports it.
    pub once: Once,
}

impl Hit {
    /// A located error.
    pub fn located(path: String, line: Option<u32>, column: Option<u32>, code: Option<String>, message: String) -> Hit {
        Hit {
            path: Some(path),
            line,
            column,
            code,
            message,
            severity: Severity::Error,
            fields: BTreeMap::new(),
            lists: BTreeMap::new(),
            once: Once::Each,
        }
    }

    /// An error about no file.
    pub fn whole(message: String) -> Hit {
        Hit {
            path: None,
            line: None,
            column: None,
            code: None,
            message,
            severity: Severity::Error,
            fields: BTreeMap::new(),
            lists: BTreeMap::new(),
            once: Once::Each,
        }
    }

    /// The key its attribution compares (06.83): `key` over the fields read, else its own.
    pub fn key(&self, key: &Template<FieldHole>) -> String {
        key.fill(|h| match (h.as_str(), self.fields.get(h.as_str())) {
            (_, Some(read)) => read.as_str().into(),
            ("path" | "file", None) => self.path.as_deref().unwrap_or_default().into(),
            ("code", None) => self.code.as_deref().unwrap_or_default().into(),
            ("message", None) => self.message.as_str().into(),
            (_, None) => "".into(),
        })
    }

    /// The finding of `rule` it is.
    pub fn finding(&self, rule: RuleId) -> Finding {
        let location = self.path.as_ref().map(|p| Location {
            path: p.clone(),
            position: self.line.map(|line| Position { line, column: self.column }),
        });
        let finding = Finding::new(rule, self.severity, self.message.clone());
        let finding = match location {
            Some(l) => finding.at(l),
            None => finding,
        };
        match &self.code {
            Some(c) => finding.with_code(c.clone()),
            None => finding,
        }
    }
}

/// What a reader gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadOutcome {
    /// Findings (possibly none).
    Hits(Vec<Hit>),
    /// A typed skip: the reader's note, never a finding.
    Skipped(Note),
}

/// What reading one run's output needs to know about the run.
#[derive(Debug, Clone)]
pub struct ReadContext<'a> {
    /// The tool that ran (after substitution), for `{tool}` and the notes.
    pub tool: &'a ToolId,
    /// The repository root.
    pub root: &'a Path,
    /// Forge's copy and base directories (paths under them are the repository's).
    pub copies: &'a [PathBuf],
    /// The run's scratch directory (paths under it are Forge's own).
    pub scratch: Option<&'a Path>,
    /// The run's working directory, when it is a unit or `each: dir` directory, repository-relative.
    pub dir: Option<&'a str>,
    /// The file of an `each: file` run, repository-relative.
    pub file: Option<&'a str>,
    /// The report file's text, for a reader with `report`.
    pub report: Option<&'a str>,
    /// The diagnostics forms whose summary lines are dropped (06.78).
    pub diagnostics: Option<&'a Diagnostics>,
    /// How the tool's failure reads (`errors`, 06.73).
    pub errors: Option<&'a Errors>,
}

impl ReadContext<'_> {
    fn note(&self, kind: NoteKind, text: String) -> Note {
        Note::new(kind, text).about(self.tool)
    }

    /// A template over the fields read: `{tool}` is the tool that ran; `{file}` and `{dir}`, unless read, the run's.
    fn fill(&self, template: &Template<FieldHole>, fields: &BTreeMap<String, String>) -> String {
        template.fill(|h| match (h.as_str(), fields.get(h.as_str())) {
            ("tool", _) => self.tool.as_str().into(),
            (_, Some(read)) => read.as_str().into(),
            ("file", None) => self.file.unwrap_or_default().into(),
            ("dir", None) => self.dir.unwrap_or_default().into(),
            (_, None) => "".into(),
        })
    }

    /// A finding's text: the template's, or without one the message read.
    fn text(&self, template: Option<&Template<FieldHole>>, fields: &BTreeMap<String, String>) -> String {
        template.map_or_else(|| fields.get("message").cloned().unwrap_or_default(), |t| self.fill(t, fields))
    }

    /// The prefixes a tool prints before paths, longest first, each with whether it is the repository's.
    fn prefixes(&self) -> Vec<(String, bool)> {
        let mut out: Vec<(String, bool)> = Vec::new();
        let mut add = |p: &Path, repo: bool| {
            let canonical = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
            for q in [p.to_path_buf(), canonical] {
                let s = format!("{}/", q.display());
                if s.len() > 1 && !out.iter().any(|(x, _)| *x == s) {
                    out.push((s, repo));
                }
            }
        };
        for c in self.copies {
            add(c, true);
        }
        if let Some(s) = self.scratch {
            add(s, false);
        }
        add(self.root, true);
        out.sort_by_key(|(s, _)| std::cmp::Reverse(s.len()));
        out
    }

    /// A value without Forge's and the repository's directories (06.77).
    fn clean(&self, prefixes: &[(String, bool)], v: &str) -> String {
        let mut v = v.to_owned();
        for (p, _) in prefixes {
            v = v.replace(p.as_str(), "");
        }
        v.trim().to_owned()
    }

    /// A path as the repository's (06.77): relative to it; relative to the run's directory when the tool printed
    /// it relative to that. A path that names no repository path (outside it) stays as the tool printed it.
    fn repo_path(&self, prefixes: &[(String, bool)], raw: &str) -> String {
        let in_repo = prefixes.iter().any(|(p, repo)| *repo && raw.starts_with(p.as_str()));
        let q = self.clean(prefixes, raw);
        let dir = if in_repo { "" } else { self.dir.unwrap_or_default() };
        forge_core::relpath::join(dir, &q).unwrap_or(q)
    }
}
