//! How an adapter's operation reports findings to a check (§16.5): the adapter's
//! `findings.<op>`. A check calls the operation (`forge_do hadolint lint DL3006`); the
//! reader says which files it runs on, what Forge writes for it (its own config, a report
//! template), how often it runs (once, per file, per directory), what its exit statuses mean,
//! and how each output line becomes a finding. The checker does the reading
//! (`forge_check::readers`); this module is the data and its load-time checks.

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
}

/// A file test: one of `exists` is in the repository, or a line of one of `files` matches
/// `line` (a regular expression).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FileTest {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exists: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
}

/// The project's YAML config, of which Forge keeps some top-level blocks: the first of
/// `files` that exists, its blocks named in `keep`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeptBlocks {
    pub files: Vec<String>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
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
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub neutralise: IndexMap<String, String>,
}

/// The base copy of the repository (`{base}`): its files matching `files` as they were before
/// the change. A reader with a base runs only on a change (never with `--all`), and a per-file
/// run is skipped for a file the base did not have.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BaseCopy {
    pub files: Vec<String>,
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
    pub op: String,
    pub says: String,
}

/// Output, on a run that did not exit `ok`, saying the tool cannot judge here (an
/// uninitialised directory): the note `says` for the person, no finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Skip {
    pub pattern: String,
    pub says: String,
}

/// One kind of output line. Its named groups are fields: `path`, `line`, `column`, `code`,
/// `level`, `message`, and any other a message names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LinePattern {
    /// A regular expression (Rust's syntax) over one output line.
    pub pattern: String,
    /// The finding's text, its fields as `{name}` (default `{message}`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub says: Option<String>,
    /// It only adds the fields it captured, and that the pending finding (one a `start` line
    /// began) lacks, to it.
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
    /// The files Forge writes for the run, by placeholder name.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub writes: IndexMap<String, Written>,
    /// The tool writes its report to `{report}`, which is read in place of its output.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub report: bool,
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
    /// The note when it could not run (`{why}`: the tool's last line); default
    /// `<tool> could not run ({why})`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fails: Option<String>,
    #[serde(default)]
    pub format: ReaderFormat,
    /// Only the lines whose `level` is one of these.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub levels: Vec<String>,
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

/// The placeholders a reader's operation words may hold besides its written files'.
pub const PLACEHOLDERS: &[&str] = &[
    "files", "file", "dir", "base", "report", "scratch", "1", "2", "3", "4", "5", "6", "7", "8",
    "9",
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
            if p.adds && !self.read.iter().any(|q| q.start) {
                return Err(at(format!(
                    "pattern {:?}: adds needs a start pattern",
                    p.pattern
                )));
            }
            if p.once && !self.shared {
                return Err(at(format!("pattern {:?}: once needs shared", p.pattern)));
            }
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
        if self.report && self.each != ReaderEach::Run {
            return Err(at("report: with each: run only".into()));
        }
        if self.files == ReaderFiles::None && self.each != ReaderEach::Run {
            return Err(at("files: none runs once (each: run)".into()));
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
            if has("base") != self.base.is_some() {
                return Err(at("{base} and base go together".into()));
            }
            if has("report") != self.report {
                return Err(at("{report} and report go together".into()));
            }
            if self.files != ReaderFiles::None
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
