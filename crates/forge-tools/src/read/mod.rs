//! Readers (06.70–06.83): how one operation's output becomes findings. A [`Reader`] is forge-packs' typed
//! `read.<op>` section; [`read`] reads one run's output into [`Hit`]s (or a typed skip with its note), and a hit
//! becomes a core [`Finding`] of the rule that ran it.
//!
//! What a reader decides about the run around it (which files it gets, `each`, `writes`, copies, the base,
//! `shared`, attribution) is carried out by the run (forge-check, chapter 08).

pub mod diagnostics;
pub mod json;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use fancy_regex::Regex;
use forge_core::ids::{RuleId, ToolId};
use forge_core::output::{Finding, Location, Note, NoteKind, NoteSubject, Position, Severity};
pub use forge_packs::model::tool_diagnostics::Diagnostics;
pub use forge_packs::model::tool_reader::{
    ArgsFrom, Attribute, BaseCopy, Each, FailsOn, FilesFrom, Format, LinePattern, LineRead, LineRole, Locating, NoBase,
    Reader, ReportFile, Written, WrittenFrom,
};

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
        let first = both.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("no output").to_owned();
        let mut fields = BTreeMap::new();
        fields.insert("why".to_owned(), first);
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
}

impl ReadContext<'_> {
    fn note(&self, kind: NoteKind, text: String) -> Note {
        Note::new(kind, text).about(NoteSubject::Tool(self.tool.clone()))
    }

    fn render(&self, template: &str, fields: &BTreeMap<String, String>) -> String {
        let tool = self.tool.to_string();
        let file = self.file.unwrap_or_default();
        let dir = self.dir.unwrap_or_default();
        render(template, &|n| match n {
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

/// `{name}` placeholders filled by `value`; a placeholder `value` gives `None` for is kept as written.
pub fn render(template: &str, value: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let end = after.find(['}', '{', ' ', '\n', '\t']).filter(|e| after.as_bytes()[*e] == b'}' && *e > 0);
        match end.and_then(|e| value(&after[..e]).map(|v| (e, v))) {
            Some((e, v)) => {
                out.push_str(&v);
                rest = &after[e + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn fields_of(re: &Regex, text: &str) -> Option<BTreeMap<String, String>> {
    let c = re.captures(text).ok()??;
    let mut f = BTreeMap::new();
    for name in re.capture_names().flatten() {
        if let Some(m) = c.name(name) {
            f.insert(name.to_owned(), m.as_str().to_owned());
        }
    }
    Some(f)
}

fn plain(fields: &BTreeMap<String, String>) -> impl Fn(&str) -> Option<String> + '_ {
    move |n| Some(fields.get(n).cloned().unwrap_or_default())
}

/// The fields of a GitHub annotation line (`::error file=…,line=…,title=…::message`): `level`, each `key=value`,
/// `message`, and `path`, `column`, `code` for `file`, `col`, `title`.
fn annotation(l: &str) -> Option<BTreeMap<String, String>> {
    let rest = l.strip_prefix("::")?;
    let (level, rest) = rest.split_once(' ')?;
    if !matches!(level, "error" | "warning" | "notice") {
        return None;
    }
    let (meta, msg) = rest.split_once("::").unwrap_or((rest, ""));
    let mut f = BTreeMap::new();
    f.insert("level".to_owned(), level.to_owned());
    for kv in meta.split(',') {
        if let Some((k, v)) = kv.split_once('=') {
            f.insert(k.trim().to_owned(), v.trim().to_owned());
        }
    }
    for (from, to) in [("file", "path"), ("col", "column"), ("title", "code")] {
        if let Some(v) = f.get(from).cloned() {
            f.entry(to.to_owned()).or_insert(v);
        }
    }
    f.insert("message".to_owned(), msg.to_owned());
    Some(f)
}

/// The 1-based line of the repository file `path` that first holds `needle` in quotes.
fn line_quoting(root: &Path, path: &str, needle: &str) -> Option<u32> {
    let text = std::fs::read_to_string(root.join(path)).ok()?;
    let quoted = [format!("\"{needle}\""), format!("'{needle}'"), format!("`{needle}`")];
    let i = text.lines().position(|l| quoted.iter().any(|q| l.contains(q.as_str())))?;
    u32::try_from(i + 1).ok()
}

/// Reads a report's text (or the output) with a reader's line part (06.75–06.79). `Err` when a JSON report
/// cannot be read.
pub fn read_items(
    r: &LineRead,
    locating: Locating,
    text: &str,
    status: i32,
    ctx: &ReadContext<'_>,
) -> Result<Vec<Hit>, String> {
    let prefixes = ctx.prefixes();
    let mut hits = Vec::new();
    let emit = |fields: BTreeMap<String, String>, p: Option<&LinePattern>, hits: &mut Vec<Hit>| {
        if let Some(h) = make_hit(r, locating, ctx, fields, p) {
            hits.push(h);
        }
    };
    if r.format == Format::Json {
        let Some(spec) = &r.json else {
            return Ok(Vec::new());
        };
        let doc = json::document(text, &spec.items)?;
        let clean = |v: &str| ctx.clean(&prefixes, v);
        let line_of = |p: &str, needle: &str| line_quoting(ctx.root, p, needle);
        for item in json::items(&doc, spec, &clean, &line_of) {
            let mut fields = item.fields;
            if let Some(path) = fields.get("path").cloned() {
                fields.insert("path".to_owned(), ctx.repo_path(&prefixes, &path));
            }
            fields.insert("status".to_owned(), status.to_string());
            let matched = if r.lines.is_empty() { Some((fields, None)) } else { matched(&r.lines, fields) };
            let Some((fields, p)) = matched else { continue };
            let before = hits.len();
            emit(fields, p, &mut hits);
            if let Some(h) = hits.get_mut(before) {
                if h.line == Some(0) {
                    h.line = None;
                }
                h.lists = item.lists;
            }
        }
        return Ok(hits);
    }
    let mut pending: Option<(BTreeMap<String, String>, &LinePattern)> = None;
    for raw in text.lines() {
        if ctx.diagnostics.is_some_and(|d| d.is_summary(raw)) {
            continue;
        }
        let mut fields: BTreeMap<String, String> = BTreeMap::new();
        let subject = match r.format {
            Format::Annotations => {
                let Some(a) = annotation(raw) else { continue };
                fields = a;
                fields.get("message").cloned().unwrap_or_default()
            }
            Format::Lines | Format::Json => raw.to_owned(),
        };
        let Some((p, got)) = r.lines.iter().find_map(|p| fields_of(p.pattern.regex(), &subject).map(|f| (p, f))) else {
            if locating.unmatched && !raw.trim().is_empty() {
                hits.push(Hit::whole(ctx.clean(&prefixes, raw)));
            }
            continue;
        };
        fields.extend(got);
        let sets: Vec<(String, String)> = p.sets.iter().map(|(k, t)| (k.clone(), render(t, &plain(&fields)))).collect();
        fields.extend(sets);
        if let Some(path) = fields.get("path").cloned() {
            fields.insert("path".to_owned(), ctx.repo_path(&prefixes, &path));
        }
        for (k, v) in fields.iter_mut() {
            if k != "path" {
                *v = ctx.clean(&prefixes, v);
            }
        }
        fields.insert("status".to_owned(), status.to_string());
        match p.role() {
            LineRole::End => {
                if let Some((f, pp)) = pending.take() {
                    emit(f, Some(pp), &mut hits);
                }
            }
            LineRole::Start => {
                if let Some((f, pp)) = pending.take() {
                    emit(f, Some(pp), &mut hits);
                }
                pending = Some((fields, p));
            }
            LineRole::Adds => {
                if let Some((pf, _)) = pending.as_mut() {
                    for (k, v) in fields {
                        pf.entry(k).or_insert(v);
                    }
                }
            }
            LineRole::Finding => emit(fields, Some(p), &mut hits),
        }
    }
    if let Some((f, pp)) = pending.take() {
        emit(f, Some(pp), &mut hits);
    }
    Ok(hits)
}

/// A JSON item's patterns (06.76): each `adds` pattern matching its `on` text adds the fields it lacks; the first
/// other pattern that matches gives the finding.
fn matched(
    patterns: &[LinePattern],
    mut fields: BTreeMap<String, String>,
) -> Option<(BTreeMap<String, String>, Option<&LinePattern>)> {
    for p in patterns {
        let on = render(p.on.as_deref().unwrap_or("{message}"), &plain(&fields));
        let Some(mut got) = fields_of(p.pattern.regex(), &on) else {
            continue;
        };
        let mut both = fields.clone();
        both.extend(got.clone());
        for (k, t) in &p.sets {
            got.insert(k.clone(), render(t, &plain(&both)));
        }
        if p.role() == LineRole::Adds {
            for (k, v) in got {
                fields.entry(k).or_insert(v);
            }
            continue;
        }
        fields.extend(got);
        return Some((fields, Some(p)));
    }
    None
}

fn make_hit(
    r: &LineRead,
    locating: Locating,
    ctx: &ReadContext<'_>,
    mut fields: BTreeMap<String, String>,
    p: Option<&LinePattern>,
) -> Option<Hit> {
    let severity = match &r.severity {
        Some(sev) => sev.of(fields.get(&sev.field).map_or("", String::as_str))?,
        None => Severity::Error,
    };
    if locating.zero_based {
        for k in ["line", "column"] {
            if let Some(n) = fields.get(k).and_then(|v| v.parse::<u32>().ok()) {
                fields.insert(k.to_owned(), (n + 1).to_string());
            }
        }
    }
    let mut path = fields.get("path").filter(|p| !p.is_empty()).cloned();
    if path.is_none() && locating.on_file {
        path = ctx.file.map(str::to_owned);
    }
    let line = path.as_ref().and_then(|_| fields.get("line").and_then(|l| l.parse::<u32>().ok()));
    let column = line.and_then(|_| fields.get("column").and_then(|c| c.parse::<u32>().ok()));
    let says = p.and_then(|p| p.says.as_deref()).unwrap_or("{message}");
    let mut message = ctx.render(says, &fields);
    if path.is_none()
        && let Some(d) = ctx.dir.filter(|d| !d.is_empty())
    {
        message = format!("{d}: {message}");
    }
    Some(Hit {
        path,
        line,
        column,
        code: fields.get("code").filter(|c| !c.is_empty()).cloned(),
        message,
        severity,
        fields,
        lists: BTreeMap::new(),
        once: if p.is_some_and(|p| p.once) { Once::First } else { Once::Each },
    })
}
