//! How one operation's output becomes findings (06.70–06.83): [`read`] reads one run with the operation's `findings`,
//! the one reader of a rule's run, of pack code's, of an audit's and of a server's answer; a [`Hit`] becomes a core
//! [`Finding`] of the rule that ran it. What surrounds the run (its files, its directory, the base) is the caller's.

pub mod json;

use std::collections::BTreeSet;
use std::ops::Range;
use std::path::{Path, PathBuf};

use forge_core::file_uri::path_of;
use forge_core::fs::written_since;
use forge_core::glob;
use forge_core::ids::{RuleId, ToolId};
use forge_core::output::{Finding, Location, Note, NoteKind, Position, Severity};
use forge_core::pattern::{self, Fixed};
use forge_packs::model::reading::{Fields, blocks, read_lines, unix};
use forge_packs::model::support::failure;
use forge_packs::model::tool_findings::{Findings, NotReady, NotReadyHole};
use forge_packs::model::values::Pattern;

use crate::ops::BoundOp;
use crate::output::{ToolOutput, strip_ansi};

/// How the URI of a file starts.
const SCHEME: &str = "file://";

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
    let note = |kind: NoteKind, text: String| {
        let note = Note::new(kind, text);
        match ctx.tool {
            Some(tool) => note.about(tool),
            None => note,
        }
    };
    let both = out.both();
    let why = || failure(ctx.errors, &out.stdout, &out.stderr);
    if !ok && let Some(n) = ctx.not_ready.iter().find(|n| n.matches.is_match(&both)) {
        let says = n.says.fill(|h| match h {
            NotReadyHole::Tool => ctx.name().into(),
            NotReadyHole::File => ctx.file.unwrap_or_default().into(),
            NotReadyHole::Dir => ctx.dir.unwrap_or_default().into(),
            NotReadyHole::Why => why().into(),
        });
        return ReadOutcome::Skipped(note(NoteKind::Machine, says));
    }
    let reports = match &findings.report {
        Some(report) => ctx.reports(report, out),
        None => vec![(String::new(), both)],
    };
    let exits = findings.exits.as_ref();
    let (mut read, mut unread) = (Vec::new(), Vec::new());
    if ok || exits.is_none_or(|e| e.found.contains(&status)) {
        for (name, text) in &reports {
            match read_of.all(text) {
                Ok(found) => read.extend(found),
                Err(why) if name.is_empty() => unread.push(why),
                Err(why) => unread.push(format!("{name}: {why}")),
            }
        }
        // a status that is not `ok`, with nothing read of the forms it has, is that of a run that could not run (06.73)
        if ok || exits.is_some() && !(findings.reads_a_form() && read.is_empty()) {
            read_of.unsaid(&mut read, ok || !unread.is_empty());
        }
    }
    let hits: Vec<Hit> = read.into_iter().filter_map(|(hit, counts)| counts.then_some(hit)).collect();
    let unread = (!unread.is_empty()).then(|| unread.join("; "));
    let not_read = |why| format!("not checked: {}'s report could not be read: {why}", ctx.name());
    if ok || !hits.is_empty() {
        let unread = unread.map(|why| note(NoteKind::ForgeFailure, not_read(why)));
        return match unread {
            Some(note) if hits.is_empty() => ReadOutcome::Skipped(note),
            unread => ReadOutcome::Hits(hits, unread),
        };
    }
    if exits.is_none() {
        return ReadOutcome::Unread;
    }
    let at = match (ctx.file, ctx.dir.filter(|d| !d.is_empty())) {
        (Some(file), _) => format!(" on {file}"),
        (None, Some(dir)) => format!(" in {dir}"),
        (None, None) => String::new(),
    };
    // a file of its report that cannot be read is named, after what the tool says
    let unread = unread.filter(|_| findings.report.is_some());
    let said = Some(why()).filter(|_| unread.is_none() || !out.both().trim().is_empty());
    let why = said.into_iter().chain(unread).collect::<Vec<_>>().join(" | ");
    let text = format!("not checked: {} could not run{at} (exit {status}: {why})", ctx.name());
    ReadOutcome::Skipped(note(NoteKind::ForgeFailure, text))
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
                hits.extend(items.into_iter().map(|fields| self.hit(fields, "")));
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
        read.filter_map(|(at, found)| Some(self.hit(found.into_iter().next()?, line(at)))).collect()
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
        if self.findings.counts_from == 0 {
            for k in ["line", "column"] {
                if let Some(n) = number(&fields, k) {
                    fields.insert(k.to_owned(), (n + 1).to_string());
                }
            }
        }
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

/// What reading one run's output needs to know about the run.
#[derive(Debug, Clone)]
pub struct ReadContext<'a> {
    /// The tool that ran (after substitution), for `{tool}` and the notes; `None`: a rule's shell command.
    pub tool: Option<&'a ToolId>,
    /// The repository root.
    pub root: &'a Path,
    /// Forge's copy and base directories (paths under them are the repository's).
    pub copies: &'a [PathBuf],
    /// The files whose copies the run changed, as it was given them (06.175).
    pub changed: &'a [&'a str],
    /// The run's scratch directory (paths under it are Forge's own), where a tool leaves its `report`.
    pub scratch: Option<&'a Path>,
    /// The run's working directory, when it is a unit or one of its directories, repository-relative.
    pub dir: Option<&'a str>,
    /// The file of a run on one file, repository-relative: what a finding that names none is about.
    pub file: Option<&'a str>,
    /// How the tool's failure reads (`errors`, 06.73).
    pub errors: Option<&'a Pattern>,
    /// What says that it could not judge (`not_ready`).
    pub not_ready: &'a [NotReady],
}

impl<'a> ReadContext<'a> {
    /// What a run of `bound` over the repository at `root` says itself: made nowhere, of no file, until the caller
    /// says.
    pub fn of(bound: &'a BoundOp, root: &'a Path) -> ReadContext<'a> {
        ReadContext {
            tool: Some(&bound.resolved().tool),
            root,
            copies: &[],
            changed: &[],
            scratch: None,
            dir: None,
            file: None,
            errors: bound.spec().errors.as_ref(),
            not_ready: &bound.decl().not_ready,
        }
    }
}

impl ReadContext<'_> {
    /// What ran, as a note names it.
    fn name(&self) -> &str {
        self.tool.map_or("the shell command", ToolId::as_str)
    }

    /// The files `report` names that the run `out` is of wrote (06.170), each with its text: a name in its scratch
    /// directory, a path from where it ran, in the repository or in Forge's copy of it. A file named whole is there:
    /// without it, an empty text.
    fn reports(&self, report: &str, out: &ToolOutput) -> Vec<(String, String)> {
        let dir = self.dir.unwrap_or_default();
        let from: BTreeSet<PathBuf> = match report.contains('/') {
            true => self.copies.iter().map(PathBuf::as_path).chain([self.root]).map(|tree| tree.join(dir)).collect(),
            false => self.scratch.map(Path::to_path_buf).into_iter().collect(),
        };
        let found: BTreeSet<PathBuf> = from.iter().flat_map(|dir| glob::expand(dir, report)).collect();
        let written = |file: &PathBuf| out.began.is_some_and(|began| written_since(file, began));
        let prefixes = self.prefixes();
        let read = |file: PathBuf| {
            let text = strip_ansi(&forge_core::fs::read_lossy(&file)?);
            Some((self.clean(&prefixes, &file.to_string_lossy()), text))
        };
        let read: Vec<_> = found.into_iter().filter(written).filter_map(read).collect();
        if read.is_empty() && !glob::has_wildcard(report) { vec![(report.to_owned(), String::new())] } else { read }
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
    /// it relative to that. One that names no file as it is written is read as a URI, without its `file://` and with
    /// its `%20` decoded. A path that names no repository path (outside it) stays as the tool printed it.
    fn repo_path(&self, prefixes: &[(String, bool)], raw: &str) -> String {
        let path = self.named_path(prefixes, raw);
        if !raw.contains('%') && !raw.starts_with(SCHEME) || self.root.join(&path).exists() {
            return path;
        }
        let uri = if raw.starts_with(SCHEME) { raw.to_owned() } else { format!("{SCHEME}{raw}") };
        let read = self.named_path(prefixes, &path_of(&uri).to_string_lossy());
        if raw.starts_with(SCHEME) || self.root.join(&read).exists() { read } else { path }
    }

    fn named_path(&self, prefixes: &[(String, bool)], raw: &str) -> String {
        let in_repo = prefixes.iter().any(|(p, repo)| *repo && raw.starts_with(p.as_str()));
        let q = self.clean(prefixes, raw);
        let dir = if in_repo { "" } else { self.dir.unwrap_or_default() };
        forge_core::relpath::join(dir, &q).unwrap_or(q)
    }
}
