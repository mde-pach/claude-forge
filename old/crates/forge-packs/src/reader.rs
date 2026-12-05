//! How an adapter's operation reports findings to a check (§16.5): the adapter's
//! `findings.<op>`. A check calls the operation (`forge_do hadolint lint DL3006`); the
//! reader says which files it runs on, what Forge writes for it (its own config, a report
//! template), how often it runs (once, per file, per directory), what its exit statuses mean,
//! how each output line (or JSON item) becomes a finding, what a finding's level makes of it,
//! and, for a tool that reports on the whole project, which findings are the change's
//! (`attribute`). The checker does the reading (`forge_check::readers`); this module is the data
//! and its load-time checks. An audit's report (§11.2) is read with the same lines, JSON and
//! severity.

use std::collections::BTreeSet;

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What the caller's arguments are, after those the operation's `{1}`, `{2}`… take. Before a
/// `--` they are codes and after it files, whatever this says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ReaderArgs {
    /// The files to run on.
    #[default]
    Files,
    /// The codes whose findings are kept (a line read without a code is kept whatever they are).
    Codes,
}

/// The files of a run when the caller gives none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ReaderFiles {
    /// Only the caller's: none given, nothing runs.
    #[default]
    Given,
    /// The check's files; else (`--all`, or only a `when_changed` file changed) every tracked
    /// file in the rule's scope.
    Scope,
    /// The check's files in a change (none when only a `when_changed` file changed: nothing of
    /// its own to check); every file in the rule's scope with `--all`.
    Change,
    /// The run takes no file: it runs once, on the project.
    None,
    /// The project's top-level directories and its root's files matching `names`, of the files
    /// git sees (tracked, or untracked and not ignored), hidden ones left out: what a tool that
    /// takes paths scans of the project, never `.git` or an ignored `node_modules`.
    Top,
}

/// How many times the tool runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ReaderEach {
    /// Once, on every file (`{files}`).
    #[default]
    Run,
    /// Once per file (`{file}`).
    File,
    /// Once per directory of the files, from that directory (`{dir}`); paths it prints are
    /// relative to it.
    Dir,
}

/// The output's line format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ReaderFormat {
    /// Each line matched against `read`'s patterns.
    #[default]
    Lines,
    /// GitHub annotations (`::error file=…,line=…,title=…::message`): the fields `level`,
    /// `message`, each `key=value` of the annotation, `path` (its `file`), `column` (`col`) and
    /// `code` (`title`); `read`'s patterns then match the message, and their groups replace
    /// those fields (a location the tool repeats in its message).
    Annotations,
    /// One JSON document (the first in the output that parses and holds `json.items`): each
    /// item of `json.items` is a finding, its fields read as `json.fields` says; `read`'s
    /// patterns then match their `on` text.
    Json,
}

/// A JSON field: a path into the item, the first of several that gives a value, or a spec.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum JsonField {
    Path(String),
    Paths(Vec<String>),
    Spec(FieldSpec),
}

impl JsonField {
    pub fn spec(&self) -> FieldSpec {
        match self {
            JsonField::Path(p) => FieldSpec {
                at: vec![p.clone()],
                ..FieldSpec::default()
            },
            JsonField::Paths(v) => FieldSpec {
                at: v.clone(),
                ..FieldSpec::default()
            },
            JsonField::Spec(s) => s.clone(),
        }
    }
}

/// How one field of a JSON item is read. A path is keys separated by `.`; `name[]` (or `[]`
/// alone) takes each element of a list, `*` each value of an object. A path that gives several
/// values makes a list field, its values joined by `join` in a text.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FieldSpec {
    /// The paths into the item, the first that gives a value.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub at: Vec<String>,
    /// A list field's values in a text joined by this (default `, `).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub join: Option<String>,
    /// The field is empty when its value is this other field's (a module's own path).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub except: Option<String>,
    /// The line of the finding's file (`path`) that first holds this other field's text in
    /// quotes (an import's specifier); in place of `at`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quoted: Option<String>,
    /// A value read elsewhere in the document, in place of `at`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lookup: Option<Lookup>,
}

/// A value of another list of the document: the entry of `list` (a path from the document's
/// root) whose key `by` is this item's field `is`, its key `take`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Lookup {
    /// The list's path from the document's root (`summary.ruleSetUsed.*[]`).
    pub list: String,
    /// The key of an entry compared with the finding's field (`name`).
    pub by: String,
    /// The finding's field it must equal (`rule`).
    pub is: String,
    /// The key of that entry whose value is taken (`comment`).
    pub take: String,
}

/// Where a JSON document's findings are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JsonRead {
    /// The path to the findings (`summary.violations[]`; `[]`: the document is their list).
    pub items: String,
    /// The fields of each, in order (a field may name one before it): `path`, `line`, `code`,
    /// `level`, `message`, and any other a text names.
    #[serde(default)]
    pub fields: IndexMap<String, JsonField>,
}

/// What a finding's level makes of it: an error (it fails the check) or advice (given at Stop,
/// once per turn, when nothing fails). A finding of another level is not one; `*` is any level.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Severity {
    /// The field holding the level (default `level`; `status`: the run's exit status).
    #[serde(default = "level_field")]
    pub field: String,
    /// The levels that are errors, failing the check (`[error]`; `*`: any).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub error: Vec<String>,
    /// The levels that are advice, given at Stop once per turn (`[warn]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub advice: Vec<String>,
}

fn level_field() -> String {
    "level".into()
}

impl Severity {
    /// Whether a finding of `level` is an error (true), advice (false), or none.
    pub fn of(&self, level: Option<&str>) -> Option<bool> {
        let is = |v: &[String]| {
            v.iter()
                .any(|x| x == "*" || level.is_some_and(|l| l == x.as_str()))
        };
        if is(&self.error) {
            Some(true)
        } else if is(&self.advice) {
            Some(false)
        } else {
            None
        }
    }
}

/// The tool reports on the whole project: which findings are the change's (§10.4). A finding
/// in or about a file the change touched counts (unless `touched: false`); with `rerun`, the
/// run is repeated on the base copy (`base`) when a finding is in no touched file, and of the
/// others only those the base run did not have count, matched by their file and `key` (never
/// their line), as many as there are more of them now. The findings are the change's: the
/// checker does not attribute them again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Attribute {
    /// What identifies a finding in two runs besides its file, its fields as `{name}`.
    pub key: String,
    /// The fields naming the other files it is about (a cycle's members, the other copy).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub about: Vec<String>,
    /// Compare with a run on the base copy.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rerun: bool,
    /// A finding in a touched file counts (default); false: it counts only when new too (a
    /// lock file's vulnerability the base already had is not the change's).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub touched: bool,
    /// With `--all` every finding counts (default); false: having no change to attribute to,
    /// its findings there are advice (the audit, §10.10).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub all: bool,
    /// A finding about two places is read from the other side when its own file is not
    /// touched and the other is: these fields trade values (`path: other`).
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub swap: IndexMap<String, String>,
    /// With `rerun`: what the findings of a file (or directory) the base did not have are,
    /// having nothing to compare with. Default: the change's, as errors; `advice`: advice, never
    /// blocking (a lock file the change adds: its advisories were not brought in by a bump).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_base: Option<NoBase>,
}

/// What the findings of a unit the base did not have are ([`Attribute::no_base`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum NoBase {
    /// Advice: shown, never blocking.
    Advice,
}

fn yes() -> bool {
    true
}

fn is_true(b: &bool) -> bool {
    *b
}

/// A file of the run's the tool cannot read (its name matches `names`): a note for the person
/// (`says`, `{file}` its path), and it is not run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Cannot {
    /// Globs on the file's name (`["*.lockb"]`).
    pub names: Vec<String>,
    /// The note for the person, `{file}` its path.
    pub says: String,
}

/// Where the tool writes its report: `true` the file `{report}`; a name, the file of that name
/// in the directory `{report}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum ReportFile {
    Is(bool),
    Named(String),
}

impl Default for ReportFile {
    fn default() -> Self {
        ReportFile::Is(false)
    }
}

impl ReportFile {
    pub fn on(&self) -> bool {
        !matches!(self, ReportFile::Is(false))
    }

    fn is_off(&self) -> bool {
        !self.on()
    }
}

/// What a run that could not run is about, for the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum FailsOn {
    #[default]
    Forge,
    Environment,
}

impl FailsOn {
    fn is_forge(&self) -> bool {
        *self == FailsOn::Forge
    }
}

/// A file test: one of `exists` is in the repository, or a line of one of `files` matches
/// `line` (a regular expression).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FileTest {
    /// Paths: the test holds when one exists (`[.dependency-cruiser.json]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exists: Vec<String>,
    /// Files whose lines `line` is matched on (`[package.json]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// A regular expression a line of one of `files` must match.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
}

/// The project's YAML config, of which Forge keeps some top-level blocks: the first of
/// `files` that exists, its blocks named in `keep`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeptBlocks {
    /// The project's config files, the first that exists read (`[.github/actionlint.yaml]`).
    pub files: Vec<String>,
    /// The top-level keys whose blocks are kept (`[self-hosted-runner]`).
    pub keep: Vec<String>,
}

/// A file Forge writes for the run (its own config, a report template): `{<name>}` in the
/// operation's words is its path. Its text is `text` (a line holding `{code}` is written once
/// per code the caller gave), a builtin data entry (`data: <name>.<key>`, §6.4, which a project
/// may replace), or the `blocks` of the project's config.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Written {
    /// Its file name (some tools read a config by its extension).
    pub file: String,
    /// Its text; a line holding `{code}` is written once per code the caller gave.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// A builtin data entry as its text (`hadolint.config`), which a project may replace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
    /// The kept blocks of the project's YAML config as its text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocks: Option<KeptBlocks>,
}

/// The run reads copies of its files, made in a directory of Forge's, from which it runs (the
/// words need not name the files: the tool may read its working directory): the project's
/// inline suppressions are made plain text first (`neutralise`: each text replaced by another of
/// the same length).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Copies {
    /// Each text replaced by another of the same length in the copies (`squawk-ignore: squawk-IGNORE`).
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub neutralise: IndexMap<String, String>,
}

/// The base copy of the repository (`{base}`): the change's files as they were before it, and
/// the others matching `files` (git pathspecs); with `tree`, the whole tree as it was, with the
/// project's installed dependencies (§10.1's base tree). A reader whose words name `{base}`
/// runs only on a change (never with `--all`), and a per-file run is skipped for a file the
/// base did not have.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BaseCopy {
    /// Git pathspecs of the other files copied as they were (none: the changed files alone).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// `true`: the whole tree as it was, with the project's installed dependencies.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tree: bool,
}

/// What the exit statuses mean; any other: the tool could not run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Exits {
    /// It ran: its output is read, and may hold nothing.
    #[serde(default = "zero")]
    pub ok: Vec<i32>,
    /// It found something: its output is read, and when nothing is read the tool could not run.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub found: Vec<i32>,
}

fn zero() -> Vec<i32> {
    vec![0]
}

impl Default for Exits {
    fn default() -> Self {
        Exits {
            ok: zero(),
            found: Vec::new(),
        }
    }
}

/// An operation run before the reader's, with the same arguments, that must exit 0 (a
/// migration run before the check of what it left): otherwise the note `says` (`{why}`: the
/// tool's last line) and nothing else.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct First {
    /// The operation run first (`migrate`).
    pub op: String,
    /// The environment note when it fails, `{why}` its last line.
    pub says: String,
}

/// Output, on a run that did not exit `ok`, saying the tool cannot judge here (an
/// uninitialised directory): the note `says` for the person, no finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Skip {
    /// A regular expression on the output (`(terraform|tofu) init`).
    pub pattern: String,
    /// The note for the person (`{dir}`, `{tool}`).
    pub says: String,
}

/// One kind of output line (or JSON item). Its named groups are fields: `path`, `line`,
/// `column`, `code`, `level`, `message`, and any other a message names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LinePattern {
    /// A regular expression (Rust's syntax) over one output line, or over `on`.
    pub pattern: String,
    /// The text it matches, the fields as `{name}` (`json` format; default `{message}`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<String>,
    /// Fields it gives when it matches, as texts of the fields and its groups.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub sets: IndexMap<String, String>,
    /// The finding's text, its fields as `{name}` (default `{message}`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
    /// It only adds the fields it captured or sets, and that the pending finding (one a `start`
    /// line began, or the JSON item) lacks, to it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub adds: bool,
    /// It begins a finding, which the next `start` or `end` line, or the output's end, closes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub start: bool,
    /// It closes the pending finding.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub end: bool,
    /// Its finding is reported once per check run, by the first check that reads it (with
    /// `shared`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub once: bool,
    /// The finding carries the run's output, one indented line each.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub output: bool,
}

/// How the output of an operation becomes findings (§16.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Reader {
    #[serde(default)]
    pub args: ReaderArgs,
    #[serde(default)]
    pub files: ReaderFiles,
    /// Only the files of this role (`@dockerfile`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// Only the files whose name matches one of these globs (`*.sql`, `package-lock.json`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<String>,
    /// Only the files no active `format` check formats (a formatter owns the others).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unformatted: bool,
    /// It runs only where one of these holds (the project configures the tool).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires: Vec<FileTest>,
    /// With `--all` and no file: these arguments in place of the files (`.`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub all: Vec<String>,
    #[serde(default)]
    pub each: ReaderEach,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copies: Option<Copies>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<BaseCopy>,
    /// The files of the run it cannot read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cannot: Vec<Cannot>,
    /// The files Forge writes for the run, by placeholder name.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub writes: IndexMap<String, Written>,
    /// The tool writes its report to `{report}` (or to the file of this name in the directory
    /// `{report}`), which is read in place of its output.
    #[serde(default, skip_serializing_if = "ReportFile::is_off")]
    pub report: ReportFile,
    /// One run per check run for the same files: the output is kept in the run's scratch
    /// directory for the other checks that read it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shared: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first: Option<First>,
    #[serde(default)]
    pub exit: Exits,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skips: Vec<Skip>,
    /// The note when it could not run (`{why}`: the tool's last line, `{status}` its exit
    /// status); default `<tool> could not run ({why})`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fails: Option<String>,
    /// What that note is about: Forge (the default) or the environment (a service the tool
    /// asks, unreachable).
    #[serde(default, skip_serializing_if = "FailsOn::is_forge")]
    pub fails_on: FailsOn,
    #[serde(default)]
    pub format: ReaderFormat,
    /// With `format: json`: where its findings are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub json: Option<JsonRead>,
    /// What a finding's level makes of it; without, every finding is an error.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub severity: Option<Severity>,
    /// The tool reports on the whole project: which of its findings are the change's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribute: Option<Attribute>,
    /// A finding whose line names no file is about the run's file (`each: file`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub on_file: bool,
    /// The tool counts lines and columns from 0.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub zero_based: bool,
    pub read: Vec<LinePattern>,
    /// A line no pattern matches is a finding of its own, without a location.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unmatched: bool,
    /// Only the codes of this builtin data entry (`<name>.<key>`, a list, §6.4) are kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep: Option<String>,
    /// Only the findings on the check's own files (`change`) are kept: the run read others as
    /// their context.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub own_files: bool,
    /// What the agent reads after each finding (what it may do about it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// The placeholders a reader's operation words may hold besides its written files': the files,
/// the run's file or directory, the base copy, the report, Forge's scratch directory, a
/// directory of Forge's cache for the tool (kept between runs), and the caller's arguments.
pub const PLACEHOLDERS: &[&str] = &[
    "files", "file", "dir", "base", "report", "scratch", "cache", "1", "2", "3", "4", "5", "6",
    "7", "8", "9",
];

/// The `{name}`s of a text.
pub fn placeholders(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = text;
    while let Some(i) = rest.find('{') {
        rest = &rest[i + 1..];
        let Some(j) = rest.find('}') else { break };
        let name = &rest[..j];
        if !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            out.insert(name.to_string());
        }
        rest = &rest[j + 1..];
    }
    out
}

impl Reader {
    /// What is wrong with the reader of `op` beyond its fields' types, `words` being each
    /// range's words for the operation: its patterns parse, its placeholders are known, its
    /// fields agree.
    pub fn check(&self, op: &str, words: &[&str], ops: &[String]) -> Result<(), String> {
        let at = |m: String| format!("findings.{op}: {m}");
        let regex = |what: &str, p: &str| {
            regex::Regex::new(p)
                .map(|_| ())
                .map_err(|e| at(format!("{what} {p:?} does not parse: {e}")))
        };
        if self.read.is_empty() {
            return Err(at("read: at least one pattern".into()));
        }
        let json = self.format == ReaderFormat::Json;
        if json != self.json.is_some() {
            return Err(at("format: json and json go together".into()));
        }
        for p in &self.read {
            regex("pattern", &p.pattern)?;
            if p.start && p.end {
                return Err(at(format!("pattern {:?}: start and end both", p.pattern)));
            }
            if (p.start || p.end) as u8 + p.adds as u8 > 1 {
                return Err(at(format!(
                    "pattern {:?}: adds with start or end",
                    p.pattern
                )));
            }
            if json && (p.start || p.end) {
                return Err(at(format!(
                    "pattern {:?}: a JSON item is a finding of its own (no start or end)",
                    p.pattern
                )));
            }
            if p.adds && !json && !self.read.iter().any(|q| q.start) {
                return Err(at(format!(
                    "pattern {:?}: adds needs a start pattern",
                    p.pattern
                )));
            }
            if p.on.is_some() && !json {
                return Err(at(format!(
                    "pattern {:?}: on needs format: json",
                    p.pattern
                )));
            }
            if p.once && !self.shared {
                return Err(at(format!("pattern {:?}: once needs shared", p.pattern)));
            }
        }
        if let Some(j) = &self.json {
            check_json(j).map_err(at)?;
        }
        if json && self.each == ReaderEach::Dir {
            return Err(at("format: json runs once or per file".into()));
        }
        if let Some(a) = &self.attribute {
            if a.key.contains("{line}") {
                return Err(at("attribute.key: never the line, which edits move".into()));
            }
            if a.rerun && self.base.is_none() {
                return Err(at("attribute.rerun needs base".into()));
            }
            if a.no_base.is_some() && !a.rerun {
                return Err(at("attribute.no_base needs rerun".into()));
            }
            if !a.touched && !a.rerun {
                return Err(at("attribute.touched: false needs rerun".into()));
            }
            if a.rerun && self.copies.is_some() {
                return Err(at("attribute.rerun: not with copies".into()));
            }
            if self.own_files {
                return Err(at("attribute and own_files: one or the other".into()));
            }
        }
        if self
            .base
            .as_ref()
            .is_some_and(|b| b.tree && !b.files.is_empty())
        {
            return Err(at("base: files or tree".into()));
        }
        for c in &self.cannot {
            if c.names.is_empty() {
                return Err(at("cannot: names".into()));
            }
        }
        if !self.cannot.is_empty() && self.each != ReaderEach::File {
            return Err(at("cannot needs each: file".into()));
        }
        for s in &self.skips {
            regex("skip", &s.pattern)?;
        }
        for t in &self.requires {
            if let Some(l) = &t.line {
                regex("requires line", l)?;
            }
            if t.exists.is_empty() && (t.files.is_empty() || t.line.is_none()) {
                return Err(at(
                    "requires: each test needs exists, or files and line".into()
                ));
            }
        }
        if self.on_file && self.each != ReaderEach::File {
            return Err(at("on_file needs each: file".into()));
        }
        if let Some(f) = &self.first
            && !ops.contains(&f.op)
        {
            return Err(at(format!(
                "first: operation {} is not one of the tool's",
                f.op
            )));
        }
        if let Some(k) = &self.keep
            && !k.contains('.')
        {
            return Err(at(format!("keep: {k} is not <data>.<key>")));
        }
        for (name, w) in &self.writes {
            let sources =
                w.text.is_some() as u8 + w.data.is_some() as u8 + w.blocks.is_some() as u8;
            if sources != 1 {
                return Err(at(format!("writes.{name}: one of text, data or blocks")));
            }
            if w.data.as_ref().is_some_and(|d| !d.contains('.')) {
                return Err(at(format!("writes.{name}: data is <name>.<key>")));
            }
            if PLACEHOLDERS.contains(&name.as_str()) {
                return Err(at(format!("writes.{name}: a placeholder's name")));
            }
        }
        if self.report.on() && self.each != ReaderEach::Run {
            return Err(at("report: with each: run only".into()));
        }
        if matches!(self.files, ReaderFiles::None | ReaderFiles::Top)
            && self.each != ReaderEach::Run
        {
            return Err(at("files: none and top run once (each: run)".into()));
        }
        let known: BTreeSet<String> = PLACEHOLDERS
            .iter()
            .map(|s| s.to_string())
            .chain(self.writes.keys().cloned())
            .collect();
        for w in words {
            let used = placeholders(w);
            if let Some(bad) = used.iter().find(|p| !known.contains(*p)) {
                return Err(at(format!("{{{bad}}} in {w:?} is no placeholder")));
            }
            let has = |p: &str| used.contains(p);
            if has("file") && self.each != ReaderEach::File {
                return Err(at("{file} needs each: file".into()));
            }
            if has("files") && self.each != ReaderEach::Run {
                return Err(at("{files} needs each: run".into()));
            }
            if has("dir") && self.each != ReaderEach::Dir {
                return Err(at("{dir} needs each: dir".into()));
            }
            if has("base") && self.base.is_none() {
                return Err(at("{base} needs base".into()));
            }
            if self.base.is_some()
                && !has("base")
                && !self.attribute.as_ref().is_some_and(|a| a.rerun)
            {
                return Err(at("base: for {base}, or attribute.rerun".into()));
            }
            if has("report") != self.report.on() {
                return Err(at("{report} and report go together".into()));
            }
            if !matches!(self.files, ReaderFiles::None)
                && self.each != ReaderEach::Dir
                && self.copies.is_none()
                && !has("files")
                && !has("file")
            {
                return Err(at(format!("{w:?} passes no file ({{files}} or {{file}})")));
            }
        }
        Ok(())
    }
}

/// What is wrong with a JSON reading: its fields read only fields before them.
pub fn check_json(j: &JsonRead) -> Result<(), String> {
    let mut seen: Vec<&str> = Vec::new();
    for (name, f) in &j.fields {
        let s = f.spec();
        let sources =
            (!s.at.is_empty()) as u8 + s.quoted.is_some() as u8 + s.lookup.is_some() as u8;
        if sources != 1 {
            return Err(format!(
                "json.fields.{name}: one of a path, quoted or lookup"
            ));
        }
        let named = [
            s.except.as_deref(),
            s.quoted.as_deref(),
            s.lookup.as_ref().map(|l| l.is.as_str()),
        ];
        for n in named.into_iter().flatten() {
            if !seen.contains(&n) {
                return Err(format!("json.fields.{name}: {n} is no field before it"));
            }
        }
        if s.quoted.is_some() && !seen.contains(&"path") {
            return Err(format!(
                "json.fields.{name}: quoted needs a path field before it"
            ));
        }
        seen.push(name);
    }
    Ok(())
}
