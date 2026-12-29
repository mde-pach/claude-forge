//! How one operation's output becomes findings (06.70–06.83): [`read`] reads one run with the operation's `findings`,
//! the one reader of a rule's run, of pack code's, of an audit's and of a server's answer; a [`Hit`] becomes a core
//! [`Finding`] of the rule that ran it. What surrounds the run (its files, its directory, the base) is the caller's.

mod context;
pub mod json;

use std::ops::Range;
use std::path::Path;

use forge_core::ids::RuleId;
use forge_core::output::{Finding, Location, Note, NoteKind, Position, Severity};
use forge_core::pattern::{self, Fixed};
use forge_packs::model::reading::{Fields, blocks, read_lines, unix};
use forge_packs::model::support::failure;
use forge_packs::model::tool_findings::{Findings, NotReadyHole};

use crate::ops::BoundOp;
use crate::output::ToolOutput;
use context::SCHEME;

pub use context::ReadContext;

/// The GNU form of a finding's line (`gnu: true`): `path:line[:column][:] message`.
static GNU: Fixed =
    pattern::fixed(r"^(?P<path>[^\s:]+\.[^\s:]+):(?P<line>[0-9]+)(?::(?P<column>[0-9]+))?:?\s*(?P<message>.*)$");

/// Reads one run of what says its `findings` (06.73–06.79): what its exit status means, then the findings of its
/// report, its output or its server's answer.
pub fn read(findings: &Findings, out: &ToolOutput, ctx: &ReadContext<'_>) -> ReadOutcome {
    let status = out.code().unwrap_or(-1);
    let read_of = Reading { findings, status, ctx, prefixes: ctx.prefixes() };
    if let Some(answered) = &out.answered {
        let hits = answered.iter().map(|fields| read_of.hit(fields.clone(), ""));
        return ReadOutcome::Hits(hits.filter_map(|(hit, counts)| counts.then_some(hit)).collect(), None);
    }
    let ok = findings.exits.as_ref().map_or(status == 0, |e| e.ok.contains(&status));
    if !ok && let Some(says) = read_of.not_ready(out) {
        return ReadOutcome::Skipped(ctx.note(NoteKind::Machine, says));
    }
    let (read, unread) = read_of.reports(out, ok);
    let hits: Vec<Hit> = read.into_iter().filter_map(|(hit, counts)| counts.then_some(hit)).collect();
    let unread = (!unread.is_empty()).then(|| unread.join("; "));
    if ok || !hits.is_empty() {
        let not_read = |why| format!("not checked: {}'s report could not be read: {why}", ctx.name());
        return match unread.map(|why| ctx.note(NoteKind::ForgeFailure, not_read(why))) {
            Some(note) if hits.is_empty() => ReadOutcome::Skipped(note),
            unread => ReadOutcome::Hits(hits, unread),
        };
    }
    if findings.exits.is_none() {
        return ReadOutcome::Unread;
    }
    ReadOutcome::Skipped(ctx.note(NoteKind::ForgeFailure, read_of.could_not_run(out, unread)))
}

/// The codes the output of `bound`'s operation lists, as its `findings` read them; `None` when it could not say.
pub fn codes(bound: &BoundOp, out: &ToolOutput, root: &Path) -> Option<Vec<String>> {
    match read(bound.decl().findings.as_deref()?, out, &ReadContext::of(bound, root)) {
        ReadOutcome::Hits(hits, None) => Some(hits.into_iter().filter_map(|h| h.code).collect()),
        ReadOutcome::Hits(_, Some(_)) | ReadOutcome::Unread | ReadOutcome::Skipped(_) => None,
    }
}

/// One read of a run.
struct Reading<'a> {
    findings: &'a Findings,
    status: i32,
    ctx: &'a ReadContext<'a>,
    prefixes: Vec<(String, bool)>,
}

impl Reading<'_> {
    /// What the tool's `not_ready` says of an output that tells it could not judge.
    fn not_ready(&self, out: &ToolOutput) -> Option<String> {
        let (ctx, both) = (self.ctx, out.both());
        let told = ctx.not_ready.iter().find(|n| n.matches.is_match(&both))?;
        Some(told.says.fill(|h| match h {
            NotReadyHole::Tool => ctx.name().into(),
            NotReadyHole::File => ctx.file.unwrap_or_default().into(),
            NotReadyHole::Dir => ctx.dir.unwrap_or_default().into(),
            NotReadyHole::Why => failure(ctx.errors, &out.stdout, &out.stderr).into(),
        }))
    }

    /// Every finding of the run's reports, or of its output, as [`Self::hit`] gives it, and why each that could not be
    /// read could not; none when its status says that the run could not run.
    fn reports(&self, out: &ToolOutput, ok: bool) -> (Vec<(Hit, bool)>, Vec<String>) {
        let exits = self.findings.exits.as_ref();
        let (mut read, mut unread) = (Vec::new(), Vec::new());
        if !ok && exits.is_some_and(|e| !e.found.contains(&self.status)) {
            return (read, unread);
        }
        let reports = match &self.findings.report {
            Some(report) => self.ctx.reports(report, out),
            None => vec![(String::new(), out.both())],
        };
        for (name, text) in &reports {
            match self.all(text) {
                Ok(found) => read.extend(found),
                Err(why) if name.is_empty() => unread.push(why),
                Err(why) => unread.push(format!("{name}: {why}")),
            }
        }
        // a status that is not `ok`, with nothing read of the forms it has, is that of a run that could not run (06.73)
        if ok || exits.is_some() && !(self.findings.reads_a_form() && read.is_empty()) {
            self.unsaid(&mut read, ok || !unread.is_empty());
        }
        (read, unread)
    }

    /// What says that the run could not run; `unread`: why a report of it could not be read.
    fn could_not_run(&self, out: &ToolOutput, unread: Option<String>) -> String {
        let ctx = self.ctx;
        let at = match (ctx.file, ctx.dir.filter(|d| !d.is_empty())) {
            (Some(file), _) => format!(" on {file}"),
            (None, Some(dir)) => format!(" in {dir}"),
            (None, None) => String::new(),
        };
        // a file of its report that cannot be read is named, after what the tool says
        let unread = unread.filter(|_| self.findings.report.is_some());
        let said =
            (unread.is_none() || !out.both().trim().is_empty()).then(|| failure(ctx.errors, &out.stdout, &out.stderr));
        let why = said.into_iter().chain(unread).collect::<Vec<_>>().join(" | ");
        format!("not checked: {} could not run{at} (exit {}: {why})", ctx.name(), self.status)
    }

    /// Adds to what was `read` what the output does not say (06.175): each file whose copy the run changed and no finding
    /// names, whatever its level, and, when there is none at all, a status that says only that it found something
    /// (`quiet`: it says nothing).
    fn unsaid(&self, read: &mut Vec<(Hit, bool)>, quiet: bool) {
        // it has no level to weigh it by: it blocks
        let found = |fields: Fields| (Hit { unread: false, ..self.weighing(Severity::Error, fields, "") }, true);
        for file in self.ctx.changed {
            let hit = found([("path".to_owned(), (*file).to_owned())].into());
            if !read.iter().any(|(h, _)| h.path == hit.0.path) {
                read.push(hit);
            }
        }
        if read.is_empty() && !quiet {
            read.push(found(Fields::new()));
        }
    }

    /// Every finding of `text`, as [`Self::hit`] gives it: of its document, then of the lines beside them; `Err`: it
    /// holds no document to read.
    fn all(&self, text: &str) -> Result<Vec<(Hit, bool)>, String> {
        let Findings { json, within, .. } = self.findings;
        let fields = self.findings.in_order().unwrap_or_default();
        let text = &*unix(text);
        let mut hits = Vec::new();
        for part in blocks(text, within.as_ref()) {
            if !json.is_empty() {
                let items = json::items(&json::document(&text[part.clone()], json)?, json, &fields);
                hits.extend(items.into_iter().map(|fields| self.hit(self.counted_from_1(fields), "")));
            }
            hits.extend(self.lines(text, part));
        }
        Ok(hits)
    }

    /// The findings of the lines of `text` in `part`: each line's by the first form that matches from it, else by the
    /// GNU form.
    fn lines(&self, text: &str, part: Range<usize>) -> Vec<(Hit, bool)> {
        let gnu = |line: &str| {
            let c = GNU.captures(line).filter(|_| self.findings.gnu)?;
            let groups = ["path", "line", "column", "message"].into_iter();
            Some(groups.filter_map(|k| Some((k.to_owned(), c.name(k)?.as_str().to_owned()))).collect())
        };
        let read = read_lines(&self.findings.lines, text, part, gnu).into_iter();
        let line = |at: usize| text[at..].lines().next().unwrap_or_default();
        read.filter_map(|(at, found)| Some(self.hit(self.counted_from_1(found.into_iter().next()?), line(at))))
            .collect()
    }

    /// The `fields` read in what the tool prints, their line and column counted from 1 (06.78).
    fn counted_from_1(&self, mut fields: Fields) -> Fields {
        for name in ["line", "column"] {
            if let Some(value) = fields.get_mut(name).filter(|_| self.findings.counts_from == 0)
                && let Ok(n) = value.parse::<u32>()
            {
                *value = (n + 1).to_string();
            }
        }
        fields
    }

    /// The finding these `fields` make, read on the line `raw`, and whether it counts: one whose level is none does
    /// not (06.79).
    fn hit(&self, fields: Fields, raw: &str) -> (Hit, bool) {
        let severity = self.findings.severity(&fields, self.status);
        (self.weighing(severity.unwrap_or(Severity::Advice), fields, raw), severity.is_some())
    }

    /// The finding of `severity` these `fields` make, read on the line `raw`.
    fn weighing(&self, severity: Severity, mut fields: Fields, raw: &str) -> Hit {
        if let (Some(dir), Some(path)) = (fields.remove("dir"), fields.get_mut("path"))
            && !path.contains(SCHEME)
            && !path.starts_with('/')
        {
            *path = format!("{}/{path}", dir.trim_end_matches('/'));
        }
        for (name, value) in &mut fields {
            *value = match name.as_str() {
                "path" => self.ctx.repo_path(&self.prefixes, value),
                _ => self.ctx.clean(&self.prefixes, value),
            };
        }
        let number = |fields: &Fields, k: &str| fields.get(k).and_then(|v| v.parse::<u32>().ok());
        let path = fields.get("path").filter(|p| !p.is_empty()).cloned().or_else(|| self.ctx.file.map(str::to_owned));
        let line = path.as_ref().and_then(|_| number(&fields, "line")).filter(|line| *line != 0);
        let column = line.and_then(|_| number(&fields, "column"));
        let message = self.findings.text(&fields, raw);
        let message = match self.ctx.dir.filter(|d| !d.is_empty()) {
            Some(d) if path.is_none() => format!("{d}: {message}"),
            _ => message,
        };
        let code = fields.get("code").filter(|c| !c.is_empty()).cloned();
        let unread = self.findings.unread(&fields);
        Hit { path, line, column, code, message, unread, severity, fields }
    }
}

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
    /// Whether it says that the tool could not read the file (06.72).
    pub unread: bool,
    /// Whether it blocks.
    pub severity: Severity,
    /// Every field read.
    pub fields: Fields,
}

impl Hit {
    /// What a comparison with the base finds it by (06.83): the fields `same_as` names, or its file and its message
    /// when the tool could not read it.
    pub fn key(&self, same_as: &[String]) -> String {
        if self.unread {
            return format!("{}\t{}", self.path.as_deref().unwrap_or_default(), self.message);
        }
        let field = |name: &String| match self.fields.get(name) {
            Some(read) => read.as_str(),
            None if name == "message" => self.message.as_str(),
            None => "",
        };
        same_as.iter().map(field).collect::<Vec<_>>().join("\t")
    }

    /// The finding of `rule` it is.
    pub fn finding(&self, rule: RuleId) -> Finding {
        let location = self.path.as_ref().map(|p| Location {
            path: p.clone(),
            position: self.line.map(|line| Position { line, column: self.column }),
        });
        let mut finding = Finding::new(rule, self.severity, self.message.clone());
        finding.unread = self.unread;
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

/// What reading a run gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadOutcome {
    /// Findings (possibly none), and which of its reports could not be read beside them.
    Hits(Vec<Hit>, Option<Note>),
    /// Its status fails the check, and nothing in its output was read as a finding: the output is what it says.
    Unread,
    /// It could not check: the note, never a finding.
    Skipped(Note),
}
