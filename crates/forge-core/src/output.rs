//! What Forge says, typed by its reader (spec 11): a [`Finding`] for the agent, a [`Note`] for the person.
//!
//! The text forms here are the only ones: the agent reads [`Finding::agent_text`] (never a rule id, spec 11), the person
//! reads [`Finding::person_text`] (rule id first, spec 11) and [`Note`]'s `Display` (`<subject>: <text>`, spec 11).
//! Capabilities, the third output, belong to the capability crate.

use std::fmt;

use serde::ser::SerializeStruct;
use serde::{Serialize, Serializer};

use crate::ids::{CapabilityId, RuleId, SetupId, ToolId};

/// How much a finding weighs: an `error` blocks (subject to the run's disposition), `advice` never blocks alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Severity {
    /// A problem that blocks.
    Error,
    /// A finding that never blocks on its own; the agent reads it after `Advice: `.
    Advice,
}

/// A line, and optionally a column, in a file; both count from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Position {
    /// The line, from 1.
    pub line: u32,
    /// The column, from 1, when the tool reports one.
    pub column: Option<u32>,
}

/// Where a finding is: a path (repository-relative, `/`-separated; absolute for a file outside the repository) and,
/// when known, a position in it. A finding with no location is about the change as a whole.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Location {
    /// The file's path.
    pub path: String,
    /// The position in the file, when known.
    pub position: Option<Position>,
}

impl Location {
    /// A location naming a whole file.
    pub fn file(path: impl Into<String>) -> Location {
        Location { path: path.into(), position: None }
    }

    /// A location at `line` of `path`.
    pub fn line(path: impl Into<String>, line: u32) -> Location {
        Location { path: path.into(), position: Some(Position { line, column: None }) }
    }

    /// A location at `line`:`column` of `path`.
    pub fn at(path: impl Into<String>, line: u32, column: u32) -> Location {
        Location { path: path.into(), position: Some(Position { line, column: Some(column) }) }
    }
}

/// A problem in the agent's change that it can fix (spec 11 definitions).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// The rule that found it.
    pub rule: RuleId,
    /// Whether it blocks.
    pub severity: Severity,
    /// Where it is; `None` for a finding about no file.
    pub location: Option<Location>,
    /// The tool's own diagnostic code (`E501`), when the finding comes from a tool.
    pub code: Option<String>,
    /// The message, as the agent reads it after the location.
    pub message: String,
}

impl Finding {
    /// A finding of `rule` with no location and no code.
    pub fn new(rule: RuleId, severity: Severity, message: impl Into<String>) -> Finding {
        Finding { rule, severity, location: None, code: None, message: message.into() }
    }

    /// The same finding at `location`.
    pub fn at(mut self, location: Location) -> Finding {
        self.location = Some(location);
        self
    }

    /// The same finding with the tool's diagnostic code.
    pub fn with_code(mut self, code: impl Into<String>) -> Finding {
        self.code = Some(code.into());
        self
    }

    /// The text the agent reads (spec 11): `<path>:<line> [Advice: ]<message>`, `<path> …` without a line, the
    /// message alone without a path. Never the rule id (spec 11).
    pub fn agent_text(&self) -> String {
        let mut s = String::new();
        if let Some(loc) = &self.location {
            s.push_str(&loc.path);
            if let Some(p) = loc.position {
                s.push(':');
                s.push_str(&p.line.to_string());
            }
            s.push(' ');
        }
        if self.severity == Severity::Advice {
            s.push_str("Advice: ");
        }
        s.push_str(&self.message);
        s
    }

    /// The text the person reads (spec 11): `<rule id> <agent text>`.
    pub fn person_text(&self) -> String {
        format!("{} {}", self.rule, self.agent_text())
    }
}

/// JSON form (spec 11): `rule`, `severity`, `path`, `line`, `message`, `agent_text`; `column` and `code` only when known.
impl Serialize for Finding {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let position = self.location.as_ref().and_then(|l| l.position);
        let column = position.and_then(|p| p.column);
        let len = 6 + usize::from(column.is_some()) + usize::from(self.code.is_some());
        let mut st = s.serialize_struct("Finding", len)?;
        st.serialize_field("rule", &self.rule)?;
        st.serialize_field("severity", &self.severity)?;
        st.serialize_field("path", &self.location.as_ref().map(|l| &l.path))?;
        st.serialize_field("line", &position.map(|p| p.line))?;
        if let Some(c) = column {
            st.serialize_field("column", &c)?;
        }
        if let Some(code) = &self.code {
            st.serialize_field("code", code)?;
        }
        st.serialize_field("message", &self.message)?;
        st.serialize_field("agent_text", &self.agent_text())?;
        st.end()
    }
}

/// The closed list of note kinds (spec 11). Code branches on the kind, never on a note's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum NoteKind {
    /// A tool a rule or capability needs is not on this machine; what needs it is skipped here.
    MissingTool,
    /// An active rule cannot be enforced here (release, tool config or service lacking).
    NotEnforced,
    /// A rule says nothing in this run: it holds what a change does, and the run has no change.
    NotApplicable,
    /// The machine or the network got in the way.
    Machine,
    /// Configuration the person must fix.
    Config,
    /// Forge itself failed.
    ForgeFailure,
}

impl NoteKind {
    /// The kind as written in JSON and on disk.
    pub fn as_str(self) -> &'static str {
        match self {
            NoteKind::MissingTool => "missing-tool",
            NoteKind::NotEnforced => "not-enforced",
            NoteKind::NotApplicable => "not-applicable",
            NoteKind::Machine => "machine",
            NoteKind::Config => "config",
            NoteKind::ForgeFailure => "forge-failure",
        }
    }
}

impl fmt::Display for NoteKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What a note is about, when it is about one item.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NoteSubject {
    /// A rule or policy.
    Rule(RuleId),
    /// A capability.
    Capability(CapabilityId),
    /// A setup.
    Setup(SetupId),
    /// A tool.
    Tool(ToolId),
}

impl NoteSubject {
    /// The subject's id as written.
    pub fn as_str(&self) -> &str {
        match self {
            NoteSubject::Rule(id) => id.as_str(),
            NoteSubject::Capability(id) => id.as_str(),
            NoteSubject::Setup(id) => id.as_str(),
            NoteSubject::Tool(id) => id.as_str(),
        }
    }
}

impl fmt::Display for NoteSubject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for NoteSubject {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

/// A message for the person (spec 11): never reaches the agent, never fails a run, never denies a command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Note {
    /// Its kind.
    pub kind: NoteKind,
    /// The item it is about, when one.
    #[serde(rename = "about")]
    pub subject: Option<NoteSubject>,
    /// What it says.
    pub text: String,
}

impl Note {
    /// A note about no item.
    pub fn new(kind: NoteKind, text: impl Into<String>) -> Note {
        Note { kind, subject: None, text: text.into() }
    }

    /// The same note about `subject`.
    pub fn about(mut self, subject: NoteSubject) -> Note {
        self.subject = Some(subject);
        self
    }

    /// What makes two notes the same note (spec 11): a note recorded again with the same kind and subject replaces
    /// the earlier one.
    pub fn identity(&self) -> (NoteKind, Option<&NoteSubject>) {
        (self.kind, self.subject.as_ref())
    }
}

/// The person's line (spec 11): `<subject>: <text>`, or the text alone.
impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.subject {
            Some(s) => write!(f, "{s}: {}", self.text),
            None => f.write_str(&self.text),
        }
    }
}

/// Findings and notes gathered by one piece of work, in the order they were produced.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Output {
    /// The findings, for the agent.
    pub findings: Vec<Finding>,
    /// The notes, for the person.
    pub notes: Vec<Note>,
}

impl Output {
    /// Adds a finding.
    pub fn finding(&mut self, finding: Finding) {
        self.findings.push(finding);
    }

    /// Adds a note, replacing an earlier one with the same identity (spec 11).
    pub fn note(&mut self, note: Note) {
        match self.notes.iter_mut().find(|n| n.identity() == note.identity()) {
            Some(old) => *old = note,
            None => self.notes.push(note),
        }
    }

    /// Adds everything `other` holds.
    pub fn extend(&mut self, other: Output) {
        self.findings.extend(other.findings);
        for n in other.notes {
            self.note(n);
        }
    }

    /// Whether any finding has severity `error` (what each becomes is the run's disposition, not this).
    pub fn has_errors(&self) -> bool {
        self.findings.iter().any(|f| f.severity == Severity::Error)
    }

    /// Whether there is nothing to say.
    pub fn is_empty(&self) -> bool {
        self.findings.is_empty() && self.notes.is_empty()
    }
}
