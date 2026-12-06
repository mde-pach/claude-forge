//! Readers (06.70–06.83): how one operation's output becomes findings. A [`ReaderSpec`] is the typed `read.<op>`
//! section; [`ReaderSpec::read`] reads one run's output into [`Hit`]s (or a typed skip with its note), and a hit
//! becomes a core [`Finding`] of the rule that ran it.
//!
//! What a reader decides about the run around it (which files it gets, `each`, `writes`, copies, the base,
//! `shared`, attribution) is typed here and carried out by the run (forge-check, chapter 08).

pub mod diagnostics;
pub mod json;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use fancy_regex::Regex;
use forge_core::ids::{RuleId, ToolId};
use forge_core::output::{Finding, Location, Note, NoteKind, NoteSubject, Position, Severity};
use forge_packs::ids::DataName;
use forge_packs::model::condition::{Condition, Run};
use forge_packs::model::support::Reader;
use serde::Deserialize;

use crate::output::ToolOutput;
use crate::spec::SpecError;
use diagnostics::DiagnosticsSpec;
use json::{JsonRead, JsonReadWire};

// ---------------------------------------------------------------------------------------------------------------
// The spec

#[derive(Deserialize)]
struct ReaderWire {
    args: Option<String>,
    files: Option<String>,
    role: Option<String>,
    names: Option<Vec<String>>,
    unformatted: Option<bool>,
    all: Option<Vec<String>>,
    each: Option<String>,
    writes: Option<BTreeMap<String, WrittenWire>>,
    copies: Option<CopiesWire>,
    base: Option<BaseWire>,
    report: Option<serde_json::Value>,
    cannot: Option<Vec<CannotWire>>,
    shared: Option<bool>,
    first: Option<FirstWire>,
    exit: Option<ExitWire>,
    fails: Option<String>,
    fails_on: Option<String>,
    skips: Option<Vec<SkipWire>>,
    format: Option<String>,
    json: Option<JsonReadWire>,
    lines: Option<Vec<LineWire>>,
    unmatched: Option<bool>,
    on_file: Option<bool>,
    zero_based: Option<bool>,
    severity: Option<SeverityWire>,
    keep: Option<String>,
    own_files: Option<bool>,
    hint: Option<String>,
    attribute: Option<AttributeWire>,
    // `when` is the Catalog's compiled condition.
    #[serde(rename = "when")]
    _when: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct WrittenWire {
    file: String,
    text: Option<String>,
    data: Option<String>,
    blocks: Option<BlocksWire>,
}

#[derive(Deserialize)]
struct BlocksWire {
    files: Vec<String>,
    keep: Vec<String>,
}

#[derive(Deserialize)]
struct CopiesWire {
    neutralise: Option<BTreeMap<String, String>>,
}

#[derive(Deserialize)]
struct BaseWire {
    files: Option<Vec<String>>,
    tree: Option<bool>,
}

#[derive(Deserialize)]
struct CannotWire {
    names: Vec<String>,
    says: String,
}

#[derive(Deserialize)]
struct FirstWire {
    op: String,
    says: String,
}

#[derive(Deserialize)]
struct ExitWire {
    ok: Option<Vec<i32>>,
    found: Option<Vec<i32>>,
}

#[derive(Deserialize)]
struct SkipWire {
    on: Option<String>,
    pattern: String,
    says: String,
}

#[derive(Deserialize)]
struct LineWire {
    on: Option<String>,
    pattern: String,
    says: Option<String>,
    start: Option<bool>,
    adds: Option<bool>,
    end: Option<bool>,
    once: Option<bool>,
    sets: Option<BTreeMap<String, String>>,
    output: Option<bool>,
}

#[derive(Deserialize)]
struct SeverityWire {
    field: Option<String>,
    error: Option<Vec<String>>,
    advice: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct AttributeWire {
    key: String,
    about: Option<Vec<String>>,
    rerun: Option<bool>,
    touched: Option<bool>,
    no_base: Option<String>,
    all: Option<bool>,
    swap: Option<BTreeMap<String, String>>,
}

/// What the reader appends to the operation's arguments (`args`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgsFrom {
    /// Nothing.
    Nothing,
    /// The files it gets.
    Files,
    /// The codes of the rules that call it.
    Codes,
}

/// Which files the reader gets (`files`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilesFrom {
    /// The files the caller gives.
    Given,
    /// The files in the rule's scope.
    Scope,
    /// The change's files.
    Change,
    /// None.
    None,
    /// The top-level files named by `names`.
    Top,
}

/// How often the operation runs (`each`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Each {
    /// Once.
    Run,
    /// Once per file.
    File,
    /// Once per directory.
    Dir,
}

/// What a written file holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WrittenFrom {
    /// This text.
    Text(String),
    /// A `data/<name>.yaml` key's value.
    Data(String),
    /// Blocks kept from the project's files.
    Blocks {
        /// The files, the first that exists.
        files: Vec<String>,
        /// The keys kept.
        keep: Vec<String>,
    },
    /// Nothing but its name.
    Empty,
}

/// A file Forge writes for the run, named by a placeholder (`writes.<name>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    /// Its file name in the scratch directory.
    pub file: String,
    /// What it holds.
    pub from: WrittenFrom,
}

/// The base copy a reader needs (`base`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BaseCopy {
    /// These files of the base.
    Files(Vec<String>),
    /// The whole base tree.
    Tree,
}

/// Where the report is read from (`report`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReportFile {
    /// The output.
    Output,
    /// A file Forge names (`{report}`).
    Forge,
    /// A file of this name in the scratch directory.
    Named(String),
}

/// Whether one run serves every enforcement that reads it (`shared`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sharing {
    /// Each enforcement runs it.
    PerEnforcement,
    /// Once per run (06.72).
    Shared,
}

/// Which note a run that could not run gives (`fails_on`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailsOn {
    /// `forge-failure`.
    Forge,
    /// `machine`.
    Machine,
}

/// The output format (`format`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// Lines.
    Lines,
    /// A JSON document.
    Json,
    /// GitHub annotations (`::error file=…,line=…::message`).
    Annotations,
}

/// What a line pattern does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineRole {
    /// It gives a finding.
    Finding,
    /// It starts a finding the next lines add to.
    Start,
    /// It adds its fields to the started finding (or, on a JSON item, to the item).
    Adds,
    /// It ends the started finding.
    End,
}

/// Whether a finding is reported by every enforcement or by the first that reads it (`once`, 06.72).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Once {
    /// Every enforcement.
    Each,
    /// The first.
    First,
}

/// Whether the whole output is appended to a finding's message (`output`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WithOutput {
    /// No.
    Without,
    /// Yes.
    Appended,
}

/// A line pattern (`lines[]`).
#[derive(Debug, Clone)]
pub struct LinePattern {
    /// The text matched on a JSON item (`{message}` by default).
    pub on: Option<String>,
    /// The pattern; its named groups become fields.
    pub pattern: Regex,
    /// The message template (`{message}` by default).
    pub says: Option<String>,
    /// What it does.
    pub role: LineRole,
    /// Once per run or per enforcement.
    pub once: Once,
    /// Fields set from templates.
    pub sets: BTreeMap<String, String>,
    /// Whether the output is appended.
    pub output: WithOutput,
}

/// A skip (`skips[]`): output matching `pattern` on a status other than ok gives a `machine` note.
#[derive(Debug, Clone)]
pub struct Skip {
    /// The text matched (the output by default; a template over an item's fields in an audit report).
    pub on: Option<String>,
    /// The pattern.
    pub pattern: Regex,
    /// The note's text.
    pub says: String,
}

/// `severity`: which levels are errors, which advice, the rest no finding (06.79).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeverityMap {
    /// The field holding the level.
    pub field: String,
    /// Levels that block (`*`: every one).
    pub error: Vec<String>,
    /// Levels that never block (`*`: every other).
    pub advice: Vec<String>,
}

impl SeverityMap {
    /// What a level is: `Some(severity)`, or `None` for no finding.
    pub fn of(&self, level: &str) -> Option<Severity> {
        let has = |l: &[String]| l.iter().any(|x| x == level || x == "*");
        if self.error.iter().any(|x| x == level) {
            Some(Severity::Error)
        } else if self.advice.iter().any(|x| x == level) {
            Some(Severity::Advice)
        } else if has(&self.error) {
            Some(Severity::Error)
        } else if has(&self.advice) {
            Some(Severity::Advice)
        } else {
            None
        }
    }
}

/// How a whole-project reader's findings are attributed to the change (chapter 08 applies it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribute {
    /// The template that identifies a finding across the base and the change (never its line).
    pub key: String,
    /// Fields naming other files a finding is about.
    pub about: Vec<String>,
    /// Whether the same run on the base removes findings it also had.
    pub rerun: Rerun,
    /// Raw keys the run interprets (`touched`, `no_base`, `all`).
    pub touched: Touched,
    /// What a finding becomes without a base (`no_base: advice`).
    pub no_base: NoBase,
    /// Whether every finding counts in the full report (`all`).
    pub all: AllFindings,
    /// Fields swapped when the finding's own file is not touched and the other is.
    pub swap: BTreeMap<String, String>,
}

/// `attribute.rerun`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rerun {
    /// No base run.
    No,
    /// The base run removes findings it also had.
    OnBase,
}

/// `attribute.touched`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Touched {
    /// Any finding.
    Any,
    /// Only findings in touched files.
    Only,
}

/// `attribute.no_base`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoBase {
    /// As read.
    Keep,
    /// Advice.
    Advice,
}

/// `attribute.all`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllFindings {
    /// Attributed.
    Attributed,
    /// Every finding.
    Every,
}

/// A reader (`read.<op>`), typed.
#[derive(Debug, Clone)]
pub struct ReaderSpec {
    /// Where it applies.
    pub when: Condition<Run>,
    /// The data names it writes from.
    pub data: Vec<DataName>,
    /// What it appends to the arguments.
    pub args: ArgsFrom,
    /// The files it gets.
    pub files: FilesFrom,
    /// The role of those files.
    pub role: Option<String>,
    /// File names (`top`, `cannot`).
    pub names: Vec<String>,
    /// Whether it gets only files the formatter would change.
    pub unformatted: Option<()>,
    /// Words used in place of the files in the full report.
    pub all: Option<Vec<String>>,
    /// How often it runs.
    pub each: Each,
    /// The files it writes, by placeholder.
    pub writes: BTreeMap<String, Written>,
    /// Whether it runs on Forge's copies of its files (`copies`): from a directory holding only them, so the
    /// project's own files there (an ignore file, a config) are not read.
    pub copied: bool,
    /// Texts neutralised in Forge's copies of the files.
    pub neutralise: BTreeMap<String, String>,
    /// The base copy it needs.
    pub base: Option<BaseCopy>,
    /// Where its report is.
    pub report: ReportFile,
    /// File names it cannot check, with the note.
    pub cannot: Vec<(Vec<String>, String)>,
    /// Whether one run serves every enforcement.
    pub sharing: Sharing,
    /// An operation run first, with the note when it fails.
    pub first: Option<(String, String)>,
    /// Exit statuses meaning it ran.
    pub ok: Vec<i32>,
    /// Exit statuses meaning it found something.
    pub found: Vec<i32>,
    /// The note when it could not run.
    pub fails: Option<String>,
    /// That note's kind.
    pub fails_on: FailsOn,
    /// Skips.
    pub skips: Vec<Skip>,
    /// The format.
    pub format: Format,
    /// How a JSON report is read.
    pub json: Option<JsonRead>,
    /// Line patterns.
    pub lines: Vec<LinePattern>,
    /// Whether unmatched lines are findings.
    pub unmatched: Unmatched,
    /// Whether a finding without a path is about the run's file (`on_file`).
    pub on_file: OnFile,
    /// Whether lines and columns count from 0.
    pub numbering: Numbering,
    /// Severity.
    pub severity: Option<SeverityMap>,
    /// A data key of codes kept.
    pub keep: Option<String>,
    /// Whether only findings in the files it got count.
    pub own_files: OwnFiles,
    /// A hint appended to the findings' rule.
    pub hint: Option<String>,
    /// Attribution.
    pub attribute: Option<Attribute>,
}

/// `unmatched`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unmatched {
    /// Dropped.
    Dropped,
    /// Findings without a location.
    Findings,
}

/// `on_file`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnFile {
    /// About no file.
    Nowhere,
    /// About the run's file.
    RunFile,
}

/// `zero_based`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Numbering {
    /// From 1.
    OneBased,
    /// From 0.
    ZeroBased,
}

/// `own_files`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnFiles {
    /// Any file.
    Any,
    /// Only the files it got.
    Only,
}

fn re(tool: &ToolId, p: &str) -> Result<Regex, SpecError> {
    Regex::new(p).map_err(|e| SpecError {
        tool: tool.clone(),
        section: "read",
        why: e.to_string(),
    })
}

fn flag(v: Option<bool>) -> bool {
    v == Some(true)
}

pub(crate) fn lines_of(
    tool: &ToolId,
    lines: Option<Vec<LineWireExt>>,
) -> Result<Vec<LinePattern>, SpecError> {
    lines
        .unwrap_or_default()
        .into_iter()
        .map(|l| {
            let l = l.0;
            Ok(LinePattern {
                on: l.on,
                pattern: re(tool, &l.pattern)?,
                says: l.says,
                role: if flag(l.start) {
                    LineRole::Start
                } else if flag(l.adds) {
                    LineRole::Adds
                } else if flag(l.end) {
                    LineRole::End
                } else {
                    LineRole::Finding
                },
                once: if flag(l.once) {
                    Once::First
                } else {
                    Once::Each
                },
                sets: l.sets.unwrap_or_default(),
                output: if flag(l.output) {
                    WithOutput::Appended
                } else {
                    WithOutput::Without
                },
            })
        })
        .collect()
}

/// A line pattern as written, shared with the audit's report.
#[derive(Deserialize)]
#[serde(transparent)]
pub(crate) struct LineWireExt(LineWire);

pub(crate) fn severity_of(w: Option<SeverityWireExt>) -> Option<SeverityMap> {
    w.map(|s| {
        let s = s.0;
        SeverityMap {
            field: s.field.unwrap_or_else(|| "level".to_owned()),
            error: s.error.unwrap_or_default(),
            advice: s.advice.unwrap_or_default(),
        }
    })
}

/// A severity map as written, shared with the audit's report.
#[derive(Deserialize)]
#[serde(transparent)]
pub(crate) struct SeverityWireExt(SeverityWire);

/// Exit statuses as written, shared with the audit's report.
#[derive(Deserialize)]
#[serde(transparent)]
pub(crate) struct ExitWireExt(ExitWire);

pub(crate) fn exit_of(w: Option<ExitWireExt>) -> (Vec<i32>, Vec<i32>) {
    match w {
        Some(e) => (
            e.0.ok.unwrap_or_else(|| vec![0]),
            e.0.found.unwrap_or_default(),
        ),
        None => (vec![0], Vec::new()),
    }
}

pub(crate) fn format_of(f: Option<&str>) -> Format {
    match f {
        Some("json") => Format::Json,
        Some("annotations") => Format::Annotations,
        _ => Format::Lines,
    }
}

impl ReaderSpec {
    pub(crate) fn parse(tool: &ToolId, r: &Reader) -> Result<ReaderSpec, SpecError> {
        let err = |why: String| SpecError {
            tool: tool.clone(),
            section: "read",
            why,
        };
        let w: ReaderWire =
            serde_json::from_value(r.spec.value().clone()).map_err(|e| err(e.to_string()))?;
        let writes = w
            .writes
            .unwrap_or_default()
            .into_iter()
            .map(|(k, v)| {
                let from = match (v.text, v.data, v.blocks) {
                    (Some(t), _, _) => WrittenFrom::Text(t),
                    (None, Some(d), _) => WrittenFrom::Data(d),
                    (None, None, Some(b)) => WrittenFrom::Blocks {
                        files: b.files,
                        keep: b.keep,
                    },
                    (None, None, None) => WrittenFrom::Empty,
                };
                (k, Written { file: v.file, from })
            })
            .collect();
        let report = match w.report {
            None | Some(serde_json::Value::Bool(false)) => ReportFile::Output,
            Some(serde_json::Value::String(s)) => ReportFile::Named(s),
            Some(_) => ReportFile::Forge,
        };
        let skips = w
            .skips
            .unwrap_or_default()
            .into_iter()
            .map(|s| {
                Ok(Skip {
                    on: s.on,
                    pattern: re(tool, &s.pattern)?,
                    says: s.says,
                })
            })
            .collect::<Result<_, SpecError>>()?;
        let (ok, found) = exit_of(w.exit.map(ExitWireExt));
        Ok(ReaderSpec {
            when: r.when.clone(),
            data: r.data.clone(),
            args: match w.args.as_deref() {
                Some("files") => ArgsFrom::Files,
                Some("codes") => ArgsFrom::Codes,
                _ => ArgsFrom::Nothing,
            },
            files: match w.files.as_deref() {
                Some("scope") => FilesFrom::Scope,
                Some("change") => FilesFrom::Change,
                Some("none") => FilesFrom::None,
                Some("top") => FilesFrom::Top,
                _ => FilesFrom::Given,
            },
            role: w.role,
            names: w.names.unwrap_or_default(),
            unformatted: flag(w.unformatted).then_some(()),
            all: w.all,
            each: match w.each.as_deref() {
                Some("file") => Each::File,
                Some("dir") => Each::Dir,
                _ => Each::Run,
            },
            writes,
            copied: w.copies.is_some(),
            neutralise: w.copies.and_then(|c| c.neutralise).unwrap_or_default(),
            base: w.base.map(|b| {
                if flag(b.tree) {
                    BaseCopy::Tree
                } else {
                    BaseCopy::Files(b.files.unwrap_or_default())
                }
            }),
            report,
            cannot: w
                .cannot
                .unwrap_or_default()
                .into_iter()
                .map(|c| (c.names, c.says))
                .collect(),
            sharing: if flag(w.shared) {
                Sharing::Shared
            } else {
                Sharing::PerEnforcement
            },
            first: w.first.map(|f| (f.op, f.says)),
            ok,
            found,
            fails: w.fails,
            fails_on: if w.fails_on.as_deref() == Some("machine") {
                FailsOn::Machine
            } else {
                FailsOn::Forge
            },
            skips,
            format: format_of(w.format.as_deref()),
            json: w.json.map(|j| j.typed().map_err(err)).transpose()?,
            lines: lines_of(
                tool,
                w.lines.map(|v| v.into_iter().map(LineWireExt).collect()),
            )?,
            unmatched: if flag(w.unmatched) {
                Unmatched::Findings
            } else {
                Unmatched::Dropped
            },
            on_file: if flag(w.on_file) {
                OnFile::RunFile
            } else {
                OnFile::Nowhere
            },
            numbering: if flag(w.zero_based) {
                Numbering::ZeroBased
            } else {
                Numbering::OneBased
            },
            severity: severity_of(w.severity.map(SeverityWireExt)),
            keep: w.keep,
            own_files: if flag(w.own_files) {
                OwnFiles::Only
            } else {
                OwnFiles::Any
            },
            hint: w.hint,
            attribute: w.attribute.map(|a| Attribute {
                key: a.key,
                about: a.about.unwrap_or_default(),
                rerun: if flag(a.rerun) {
                    Rerun::OnBase
                } else {
                    Rerun::No
                },
                touched: if flag(a.touched) {
                    Touched::Only
                } else {
                    Touched::Any
                },
                no_base: if a.no_base.is_some() {
                    NoBase::Advice
                } else {
                    NoBase::Keep
                },
                all: if flag(a.all) {
                    AllFindings::Every
                } else {
                    AllFindings::Attributed
                },
                swap: a.swap.unwrap_or_default(),
            }),
        })
    }

    /// The lines part of the reader, for [`read_items`].
    pub fn lines_reader(&self) -> LinesReader<'_> {
        LinesReader {
            format: self.format,
            json: self.json.as_ref(),
            lines: &self.lines,
            unmatched: self.unmatched,
            on_file: self.on_file,
            numbering: self.numbering,
            severity: self.severity.as_ref(),
        }
    }

    /// Reads one run's output (06.73–06.79): the exit status classified, skips, then the lines or the JSON
    /// report.
    pub fn read(&self, out: &ToolOutput, ctx: &ReadContext<'_>) -> ReadOutcome {
        let both = out.both();
        let status = out.code().unwrap_or(-1);
        let ok = self.ok.contains(&status);
        let found = self.found.contains(&status);
        if !ok {
            for s in &self.skips {
                if s.pattern.is_match(&both).unwrap_or(false) {
                    return ReadOutcome::Skipped(
                        ctx.note(NoteKind::Machine, ctx.render(&s.says, &BTreeMap::new())),
                    );
                }
            }
        }
        let could_not = || {
            let first = both
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or("no output")
                .to_owned();
            let mut fields = BTreeMap::new();
            fields.insert("why".to_owned(), first);
            fields.insert("status".to_owned(), status.to_string());
            let kind = match self.fails_on {
                FailsOn::Forge => NoteKind::ForgeFailure,
                FailsOn::Machine => NoteKind::Machine,
            };
            let says = self
                .fails
                .as_deref()
                .unwrap_or("{tool} could not run ({why})");
            ReadOutcome::Skipped(ctx.note(kind, ctx.render(says, &fields)))
        };
        if !ok && !found {
            return could_not();
        }
        let text = match (&self.report, ctx.report) {
            (ReportFile::Output, _) => both.clone(),
            (_, Some(r)) => crate::output::strip_ansi(r),
            (_, None) => String::new(),
        };
        let hits = match read_items(&self.lines_reader(), &text, &both, status, ctx) {
            Ok(h) => h,
            Err(why) => {
                return ReadOutcome::Skipped(ctx.note(
                    NoteKind::ForgeFailure,
                    format!(
                        "not checked: {}'s report could not be read: {why}",
                        ctx.tool
                    ),
                ));
            }
        };
        if found && hits.is_empty() {
            return could_not();
        }
        ReadOutcome::Hits(hits)
    }
}

/// The line-reading part of a reader (also an audit's report).
#[derive(Debug, Clone, Copy)]
pub struct LinesReader<'a> {
    /// The format.
    pub format: Format,
    /// The JSON reading.
    pub json: Option<&'a JsonRead>,
    /// The patterns.
    pub lines: &'a [LinePattern],
    /// Unmatched lines.
    pub unmatched: Unmatched,
    /// Findings without a path.
    pub on_file: OnFile,
    /// Line numbering.
    pub numbering: Numbering,
    /// Severity.
    pub severity: Option<&'a SeverityMap>,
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
    /// Every field read (for attribution keys, `about`, `swap`).
    pub fields: BTreeMap<String, String>,
    /// The values of list fields.
    pub lists: BTreeMap<String, Vec<String>>,
    /// Whether only the first enforcement reports it.
    pub once: Once,
}

impl Hit {
    /// A located error.
    pub fn located(
        path: String,
        line: Option<u32>,
        column: Option<u32>,
        code: Option<String>,
        message: String,
    ) -> Hit {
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
            position: self.line.map(|line| Position {
                line,
                column: self.column,
            }),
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
    pub diagnostics: Option<&'a DiagnosticsSpec>,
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
        let in_repo = prefixes
            .iter()
            .any(|(p, repo)| *repo && raw.starts_with(p.as_str()));
        let mut q = self.clean(prefixes, raw);
        while let Some(r) = q.strip_prefix("./") {
            q = r.to_owned();
        }
        match self
            .dir
            .filter(|d| !d.is_empty() && !in_repo && !Path::new(&q).is_absolute())
        {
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
        let end = after
            .find(['}', '{', ' ', '\n', '\t'])
            .filter(|e| after.as_bytes()[*e] == b'}' && *e > 0);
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
pub fn annotation(l: &str) -> Option<BTreeMap<String, String>> {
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
    let quoted = [
        format!("\"{needle}\""),
        format!("'{needle}'"),
        format!("`{needle}`"),
    ];
    let i = text
        .lines()
        .position(|l| quoted.iter().any(|q| l.contains(q.as_str())))?;
    u32::try_from(i + 1).ok()
}

/// Reads a report's text (or the output) with a reader's line part (06.75–06.79). `Err` when a JSON report
/// cannot be read.
pub fn read_items(
    r: &LinesReader<'_>,
    text: &str,
    output: &str,
    status: i32,
    ctx: &ReadContext<'_>,
) -> Result<Vec<Hit>, String> {
    let prefixes = ctx.prefixes();
    let mut hits = Vec::new();
    let emit = |fields: BTreeMap<String, String>, p: Option<&LinePattern>, hits: &mut Vec<Hit>| {
        if let Some(h) = make_hit(r, ctx, fields, p, output) {
            hits.push(h);
        }
    };
    if r.format == Format::Json {
        let Some(spec) = r.json else {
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
            let matched = if r.lines.is_empty() {
                Some((fields, None))
            } else {
                matched(r.lines, fields)
            };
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
        let Some((p, got)) = r
            .lines
            .iter()
            .find_map(|p| fields_of(&p.pattern, &subject).map(|f| (p, f)))
        else {
            if r.unmatched == Unmatched::Findings && !raw.trim().is_empty() {
                hits.push(Hit::whole(ctx.clean(&prefixes, raw)));
            }
            continue;
        };
        fields.extend(got);
        let sets: Vec<(String, String)> = p
            .sets
            .iter()
            .map(|(k, t)| (k.clone(), render(t, &plain(&fields))))
            .collect();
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
        match p.role {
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
        let Some(mut got) = fields_of(&p.pattern, &on) else {
            continue;
        };
        let mut both = fields.clone();
        both.extend(got.clone());
        for (k, t) in &p.sets {
            got.insert(k.clone(), render(t, &plain(&both)));
        }
        if p.role == LineRole::Adds {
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
    r: &LinesReader<'_>,
    ctx: &ReadContext<'_>,
    mut fields: BTreeMap<String, String>,
    p: Option<&LinePattern>,
    output: &str,
) -> Option<Hit> {
    let severity = match r.severity {
        Some(sev) => sev.of(fields.get(&sev.field).map_or("", String::as_str))?,
        None => Severity::Error,
    };
    if r.numbering == Numbering::ZeroBased {
        for k in ["line", "column"] {
            if let Some(n) = fields.get(k).and_then(|v| v.parse::<u32>().ok()) {
                fields.insert(k.to_owned(), (n + 1).to_string());
            }
        }
    }
    let mut path = fields.get("path").filter(|p| !p.is_empty()).cloned();
    if path.is_none() && r.on_file == OnFile::RunFile {
        path = ctx.file.map(str::to_owned);
    }
    let line = path
        .as_ref()
        .and_then(|_| fields.get("line").and_then(|l| l.parse::<u32>().ok()));
    let column = line.and_then(|_| fields.get("column").and_then(|c| c.parse::<u32>().ok()));
    let says = p.and_then(|p| p.says.as_deref()).unwrap_or("{message}");
    let mut message = ctx.render(says, &fields);
    if path.is_none()
        && let Some(d) = ctx.dir.filter(|d| !d.is_empty())
    {
        message = format!("{d}: {message}");
    }
    if p.is_some_and(|p| p.output == WithOutput::Appended) {
        for l in output.lines().filter(|l| !l.trim().is_empty()) {
            message.push_str("\n  ");
            message.push_str(l);
        }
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
        once: p.map_or(Once::Each, |p| p.once),
    })
}
