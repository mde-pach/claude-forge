//! Audits (06.104–06.113): whether the project's tool, as configured, reports what a rule expects. This module
//! types the `audit` section and judges a run's results into an [`AuditStatus`]; writing the tests into the
//! rule's scope and removing them is the caller's (forge-apply / forge-app), as it is a project write.

use std::collections::BTreeMap;

use fancy_regex::Regex;
use forge_core::glob::{Dialect, Glob};
use forge_core::ids::ToolId;
use forge_core::output::Severity;
use forge_packs::model::Section;
use serde::Deserialize;
use serde_json::Value;

use crate::ops::Refusal;
use crate::read::json::{JsonRead, JsonReadWire};
use crate::read::{
    ExitWireExt, Format, Hit, LinePattern, LineWireExt, LinesReader, Numbering, OnFile, SeverityMap, SeverityWireExt,
    Unmatched, exit_of, format_of, lines_of, severity_of,
};
use crate::resolve::Unavailable;
use crate::spec::SpecError;

#[derive(Deserialize)]
struct AuditWire {
    op: String,
    example: ExampleWire,
    report: ReportWire,
    effective: Option<EffectiveWire>,
    applies: AppliesWire,
    unsatisfied: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ExampleWire {
    Given(String),
    Config { config: ExampleConfigWire },
}

#[derive(Deserialize)]
struct ExampleConfigWire {
    file: String,
    text: String,
}

#[derive(Deserialize)]
struct ReportWire {
    exit: Option<ExitWireExt>,
    format: Option<String>,
    json: Option<JsonReadWire>,
    lines: Option<Vec<LineWireExt>>,
    unmatched: Option<bool>,
    on_file: Option<bool>,
    zero_based: Option<bool>,
    severity: Option<SeverityWireExt>,
    skips: Option<Vec<SkipWire>>,
}

#[derive(Deserialize)]
struct SkipWire {
    on: String,
    pattern: String,
    says: String,
}

#[derive(Deserialize)]
struct EffectiveWire {
    op: Option<String>,
    text: Option<TextWire>,
    at: Option<Vec<CodeAtWire>>,
    on: Option<Vec<Value>>,
}

#[derive(Deserialize)]
struct TextWire {
    after: String,
    until: String,
    code: String,
}

#[derive(Deserialize)]
struct CodeAtWire {
    code: String,
    pointers: Vec<String>,
}

#[derive(Deserialize)]
struct AppliesWire {
    files: Option<Vec<String>>,
    sources: Option<SourcesWire>,
    deps: Option<BTreeMap<String, String>>,
}

#[derive(Deserialize)]
struct SourcesWire {
    files: Vec<String>,
    without: Vec<String>,
}

/// How a test is handed to the tool (`audit.example`, 06.109).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Example {
    /// On standard input.
    Stdin,
    /// As one file, named on the command line.
    File,
    /// As the files of a fixture.
    Files,
    /// In a config file Forge writes to name it.
    Config {
        /// The config file's name.
        file: String,
        /// Its text (`{file}`: the test's file).
        text: String,
    },
}

/// A skip of the audit's report: a diagnostic matching `pattern` on the `on` template makes the audit `skipped`.
#[derive(Debug, Clone)]
pub struct AuditSkip {
    /// The template over the diagnostic's fields.
    pub on: String,
    /// The pattern.
    pub pattern: Regex,
    /// The skip's text.
    pub says: String,
}

/// The audit's reader (06.110).
#[derive(Debug, Clone)]
pub struct AuditReport {
    /// Exit statuses meaning it ran.
    pub ok: Vec<i32>,
    /// Exit statuses meaning it found something.
    pub found: Vec<i32>,
    /// The format.
    pub format: Format,
    /// A JSON report's reading.
    pub json: Option<JsonRead>,
    /// Line patterns.
    pub lines: Vec<LinePattern>,
    /// Unmatched lines.
    pub unmatched: Unmatched,
    /// Findings without a path.
    pub on_file: OnFile,
    /// Numbering.
    pub numbering: Numbering,
    /// Severity.
    pub severity: Option<SeverityMap>,
    /// Skips.
    pub skips: Vec<AuditSkip>,
}

impl AuditReport {
    /// Its line part, for [`crate::read::read_items`].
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

    /// The skip a hit matches, if any.
    pub fn skip_for(&self, hit: &Hit) -> Option<&AuditSkip> {
        self.skips.iter().find(|s| {
            let on = crate::read::render(&s.on, &|n| Some(hit.fields.get(n).cloned().unwrap_or_default()));
            s.pattern.is_match(&on).unwrap_or(false)
        })
    }
}

/// Where a code sits in the tool's config: codes matching `code` sit at `pointers` (JSON pointers whose `{group}`
/// placeholders are the pattern's named groups).
#[derive(Debug, Clone)]
pub struct CodeAt {
    /// The code pattern.
    pub code: Regex,
    /// The pointers, tried in order.
    pub pointers: Vec<String>,
}

/// Codes on, read from an operation's text: the lines after the line `after`, until the line `until` (both
/// texts, compared with the trimmed line), each code matching `code`.
#[derive(Debug, Clone)]
pub struct EffectiveText {
    /// The line that starts the list.
    pub after: String,
    /// The line that ends it.
    pub until: String,
    /// A code (its `code` group, else the whole match).
    pub code: Regex,
}

/// How the audit reads whether a code is on in the config the tool runs with (06.108).
#[derive(Debug, Clone)]
pub struct Effective {
    /// An operation printing the effective config (given an empty file in the rule's scope).
    pub op: Option<String>,
    /// How that operation's text names the codes on.
    pub text: Option<EffectiveText>,
    /// Where codes sit in the config.
    pub at: Vec<CodeAt>,
    /// The levels that count as on (the first is the one Forge writes).
    pub on: Vec<Value>,
}

/// Where the tool applies (06.105).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Applies {
    /// The unit configures the tool through one of these files.
    pub files: Vec<String>,
    /// A plain-sources unit: it has one of `files` and none of `without`.
    pub sources: Option<(Vec<String>, Vec<String>)>,
    /// The unit depends on the tool's package, by ecosystem.
    pub deps: BTreeMap<String, String>,
}

impl Applies {
    /// Whether the tool applies in a unit with these `files` (06.105): one of its config `files` is there, its
    /// `sources` are, or the unit depends on its package (`depends(ecosystem, package)`).
    pub fn applies(&self, files: &[String], depends: impl Fn(&str, &str) -> bool) -> bool {
        let top = |name: &str| files.iter().any(|f| f == name);
        let globbed = |g: &str| Glob::new(g, Dialect::FILES).is_ok_and(|g| files.iter().any(|f| g.is_match(f)));
        let sources = self
            .sources
            .as_ref()
            .is_some_and(|(with, without)| with.iter().any(|g| globbed(g)) && !without.iter().any(|f| top(f)));
        self.files.iter().any(|f| top(f)) || sources || self.deps.iter().any(|(eco, pkg)| depends(eco, pkg))
    }
}

/// The `audit` section, typed.
#[derive(Debug, Clone)]
pub struct AuditSpec {
    /// The operation run on each test.
    pub op: String,
    /// How a test is handed over.
    pub example: Example,
    /// The reader.
    pub report: AuditReport,
    /// The config reading.
    pub effective: Option<Effective>,
    /// Where it applies.
    pub applies: Applies,
    /// The reason an unsatisfied audit counts under (06.113).
    pub unsatisfied: String,
}

impl AuditSpec {
    pub(crate) fn parse(tool: &ToolId, s: &Section) -> Result<Option<AuditSpec>, SpecError> {
        let Some(w): Option<AuditWire> = crate::spec::section(tool, "audit", s)? else {
            return Ok(None);
        };
        let err = |why: String| SpecError { tool: tool.clone(), section: "audit", why };
        let re = |p: &str| Regex::new(p).map_err(|e| err(e.to_string()));
        let example = match w.example {
            ExampleWire::Given(g) => match g.as_str() {
                "stdin" => Example::Stdin,
                "file" => Example::File,
                "files" => Example::Files,
                other => return Err(err(format!("example {other} is not stdin, file or files"))),
            },
            ExampleWire::Config { config } => Example::Config { file: config.file, text: config.text },
        };
        let r = w.report;
        let (ok, found) = exit_of(r.exit);
        let skips = r
            .skips
            .unwrap_or_default()
            .into_iter()
            .map(|s| Ok(AuditSkip { on: s.on, pattern: re(&s.pattern)?, says: s.says }))
            .collect::<Result<_, SpecError>>()?;
        let report = AuditReport {
            ok,
            found,
            format: format_of(r.format.as_deref()),
            json: r.json.map(|j| j.typed().map_err(err)).transpose()?,
            lines: lines_of(tool, r.lines)?,
            unmatched: if r.unmatched == Some(true) { Unmatched::Findings } else { Unmatched::Dropped },
            on_file: if r.on_file == Some(true) { OnFile::RunFile } else { OnFile::Nowhere },
            numbering: if r.zero_based == Some(true) { Numbering::ZeroBased } else { Numbering::OneBased },
            severity: severity_of(r.severity),
            skips,
        };
        let effective = match w.effective {
            Some(e) => Some(Effective {
                op: e.op,
                text: match e.text {
                    Some(t) => Some(EffectiveText { after: t.after, until: t.until, code: re(&t.code)? }),
                    None => None,
                },
                at: e
                    .at
                    .unwrap_or_default()
                    .into_iter()
                    .map(|a| Ok(CodeAt { code: re(&a.code)?, pointers: a.pointers }))
                    .collect::<Result<_, SpecError>>()?,
                on: e.on.unwrap_or_default(),
            }),
            None => None,
        };
        let applies = Applies {
            files: w.applies.files.unwrap_or_default(),
            sources: w.applies.sources.map(|s| (s.files, s.without)),
            deps: w.applies.deps.unwrap_or_default(),
        };
        Ok(Some(AuditSpec { op: w.op, example, report, effective, applies, unsatisfied: w.unsatisfied }))
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Judging

/// An audit's outcome in one unit (06.111).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditStatus {
    /// The tool reports what the rule expects.
    Satisfied,
    /// It does not; the text says how.
    Unsatisfied(String),
    /// The audit could not tell; the text says why.
    Skipped(String),
    /// The installed release cannot be audited (06.107).
    Unavailable(String),
}

impl AuditStatus {
    /// The status word.
    pub fn word(&self) -> &'static str {
        match self {
            AuditStatus::Satisfied => "satisfied",
            AuditStatus::Unsatisfied(_) => "unsatisfied",
            AuditStatus::Skipped(_) => "skipped",
            AuditStatus::Unavailable(_) => "unavailable",
        }
    }

    /// The status line (`unsatisfied: …`).
    pub fn line(&self) -> String {
        match self {
            AuditStatus::Satisfied => "satisfied".to_owned(),
            AuditStatus::Unsatisfied(t) | AuditStatus::Skipped(t) | AuditStatus::Unavailable(t) => {
                format!("{}: {t}", self.word())
            }
        }
    }

    /// The status when the tool is unavailable (06.106).
    pub fn of_unavailable(u: &Unavailable) -> AuditStatus {
        AuditStatus::Skipped(u.to_string())
    }

    /// The status when the audit's operation is refused (06.106, 06.107).
    pub fn of_refusal(r: &Refusal) -> AuditStatus {
        match r {
            Refusal::Unavailable(u) => AuditStatus::of_unavailable(u),
            other => AuditStatus::Unavailable(other.to_string()),
        }
    }

    /// Output that cannot be read (06.110).
    pub fn unreadable(tool: &ToolId, output: &str) -> AuditStatus {
        // the first lines: a tool's first line alone is often a banner ("Oops! Something went wrong!")
        let lines: Vec<&str> = output.lines().map(str::trim).filter(|l| !l.is_empty()).take(3).collect();
        let first = if lines.is_empty() { "no output".to_owned() } else { lines.join(" / ") };
        AuditStatus::Skipped(format!("could not read {tool}'s output: {first}"))
    }
}

/// Whether a test should get the code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expect {
    /// A `match` test: it should.
    Match,
    /// A `no_match` test: it should not.
    NoMatch,
}

/// One test's run, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestRun {
    /// The test's text (cut for display).
    pub text: String,
    /// Whether it should get the code.
    pub expect: Expect,
    /// What the report read.
    pub hits: Vec<Hit>,
}

/// Cut to 60 characters (06.111).
pub fn cut(text: &str) -> String {
    let one = text.replace('\n', "\\n");
    if one.chars().count() <= 60 { one } else { format!("{}...", one.chars().take(57).collect::<String>()) }
}

/// What a rule expects of a tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expected<'a> {
    /// The tool that runs.
    pub tool: &'a ToolId,
    /// The text naming the expected codes.
    pub text: &'a str,
    /// The codes, under the installed release's names.
    pub codes: &'a [String],
}

/// Judges the tests' runs against what the rule expects, after the effective-config reading (06.108, 06.111,
/// 06.112).
pub fn judge(expected: &Expected<'_>, effective: Option<AuditStatus>, runs: &[TestRun]) -> AuditStatus {
    let (expects, codes, tool) = (expected.text, expected.codes, expected.tool);
    if let Some(s @ AuditStatus::Unsatisfied(_)) = effective.clone() {
        return s;
    }
    let has_match = runs.iter().any(|r| r.expect == Expect::Match);
    if !has_match && effective.is_none() {
        return AuditStatus::Skipped("the rule has no match test and the tool file no effective config".to_owned());
    }
    let gets = |r: &TestRun, sev: Severity| {
        r.hits.iter().any(|h| h.severity == sev && h.code.as_ref().is_some_and(|c| codes.contains(c)))
    };
    for r in runs {
        match r.expect {
            Expect::Match if gets(r, Severity::Error) => {}
            Expect::Match if gets(r, Severity::Advice) => {
                return AuditStatus::Unsatisfied(format!(
                    "{expects} is only a warning in your {tool} config, and Forge's checks do not block on warnings (e.g. {})",
                    cut(&r.text)
                ));
            }
            Expect::Match => {
                return AuditStatus::Unsatisfied(format!("{expects} not reported for: {}", cut(&r.text)));
            }
            Expect::NoMatch if gets(r, Severity::Error) || gets(r, Severity::Advice) => {
                return AuditStatus::Unsatisfied(format!("{expects} reported for a no_match test: {}", cut(&r.text)));
            }
            Expect::NoMatch => {}
        }
    }
    AuditStatus::Satisfied
}

/// Whether `code` is on in `config` (the config the tool runs with, as JSON): its level at `effective.at` is one
/// of `effective.on`, or the list a pointer ending in `/-` names holds it (06.108). `None` when no `at` pattern
/// places the code.
pub fn code_on(effective: &Effective, config: &Value, code: &str) -> Option<bool> {
    for at in &effective.at {
        let Ok(Some(c)) = at.code.captures(code) else {
            continue;
        };
        for pointer in &at.pointers {
            let mut p = pointer.clone();
            for name in at.code.capture_names().flatten() {
                if let Some(m) = c.name(name) {
                    p = p.replace(&format!("{{{name}}}"), &m.as_str().replace('~', "~0").replace('/', "~1"));
                }
            }
            if let Some(list) = p.strip_suffix("/-") {
                // a list of the codes on (ruff's `extend-select`)
                if let Some(Value::Array(a)) = config.pointer(list) {
                    return Some(a.iter().any(|v| v.as_str() == Some(code)));
                }
                continue;
            }
            if let Some(level) = config.pointer(&p) {
                let level = match level {
                    Value::Array(a) => a.first().unwrap_or(level),
                    Value::Object(o) => o.get("level").unwrap_or(level),
                    other => other,
                };
                return Some(effective.on.contains(level));
            }
        }
        return Some(false);
    }
    None
}

/// The codes on, read from an `effective.op` output with `effective.text`.
pub fn codes_in_text(text: &EffectiveText, output: &str) -> Vec<String> {
    let mut on = false;
    let mut out = Vec::new();
    for l in output.lines() {
        if !on {
            on = l.trim() == text.after.trim();
            continue;
        }
        if l.trim() == text.until.trim() {
            break;
        }
        let mut at = 0;
        while let Ok(Some(c)) = text.code.captures_from_pos(l, at) {
            let Some(whole) = c.get(0) else { break };
            let code = c.name("code").unwrap_or(whole).as_str().to_owned();
            if !out.contains(&code) {
                out.push(code);
            }
            at = whole.end().max(at + 1);
        }
    }
    out
}

/// The `unsatisfied` text for a code not on (06.108).
pub fn not_on(code: &str, tool: &ToolId) -> AuditStatus {
    AuditStatus::Unsatisfied(format!(
        "{code} not on at a level that blocks in the config {tool} runs with here: the project's config switches it off, or does not include Forge's settings (forge apply says what to change)"
    ))
}
