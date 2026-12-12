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
use forge_core::output::{Finding, Location, Note, NoteKind, NoteSubject, Position, Severity};
pub use forge_packs::model::tool_diagnostics::Diagnostics;
pub use forge_packs::model::tool_reader::{
    ArgsFrom, Attribute, BaseCopy, Each, FailsOn, FilesFrom, Format, LinePattern, LineRead, LineRole, Locating, NoBase,
    Reader, ReportFile, Written, WrittenFrom,
};
use forge_packs::model::values::Pattern;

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
        return ReadOutcome::Skipped(ctx.note(NoteKind::Machine, ctx.render(&s.says, &BTreeMap::new())));
    }
    let could_not = || {
        let declared = ctx.errors.map(|p| move |l: &str| p.is_match(l));
        let why = forge_core::failure::reason(
            &out.stdout,
            &out.stderr,
            declared.as_ref().map(|f| f as &dyn Fn(&str) -> bool),
        );
        let mut fields = BTreeMap::new();
        fields.insert("why".to_owned(), why);
        fields.insert("status".to_owned(), status.to_string());
        let kind = match reader.fails_on {
            FailsOn::Forge => NoteKind::ForgeFailure,
            FailsOn::Machine => NoteKind::Machine,
        };
        let says = reader.fails.as_deref().unwrap_or("{tool} could not run ({why})");
        ReadOutcome::Skipped(ctx.note(kind, ctx.render(says, &fields)))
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
    /// The tool's declared error lines (`errors.lines`, 06.73).
    pub errors: Option<&'a Pattern>,
}

impl ReadContext<'_> {
    fn note(&self, kind: NoteKind, text: String) -> Note {
        Note::new(kind, text).about(NoteSubject::Tool(self.tool.clone()))
    }

    fn render(&self, template: &str, fields: &BTreeMap<String, String>) -> String {
        let tool = self.tool.to_string();
        let file = self.file.unwrap_or_default();
        let dir = self.dir.unwrap_or_default();
        forge_core::template::render(template, |n| match n {
            "tool" => Some(tool.clone()),
            "file" if !fields.contains_key("file") => Some(file.to_owned()),
            "dir" if !fields.contains_key("dir") => Some(dir.to_owned()),
            n => fields.get(n).cloned().or(Some(String::new())),
        })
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
    /// it relative to that.
    fn repo_path(&self, prefixes: &[(String, bool)], raw: &str) -> String {
        let in_repo = prefixes.iter().any(|(p, repo)| *repo && raw.starts_with(p.as_str()));
        let mut q = self.clean(prefixes, raw);
        while let Some(r) = q.strip_prefix("./") {
            q = r.to_owned();
        }
        match self.dir.filter(|d| !d.is_empty() && !in_repo && !Path::new(&q).is_absolute()) {
            Some(d) => format!("{d}/{q}"),
            None => q,
        }
    }
}
