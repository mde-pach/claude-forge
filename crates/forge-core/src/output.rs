//! What Forge says, typed by its reader (spec 11): a [`Finding`] for the agent, a [`Note`] for the person.
//!
//! The text forms here are the only ones: the agent reads [`Finding::agent_text`] (never a rule id, spec 11), the person
//! reads [`Finding::person_text`] (rule id first, spec 11) and [`Note`]'s `Display` (`<subject>: <text>`, spec 11).
//! Capabilities, the third output, belong to the capability crate.

use std::fmt;

use schemars::JsonSchema;
use serde::ser::SerializeStruct;
use serde::{Deserialize, Serialize, Serializer};

use crate::ids::{CapabilityId, RuleId, SetupId, ToolId};

/// How much a finding weighs: an `error` blocks (subject to the run's disposition), `advice` never blocks alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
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
}

/// `<path>:<line>`, or `<path>` without a line (spec 11).
impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.path)?;
        if let Some(p) = self.position {
            write!(f, ":{}", p.line)?;
        }
        Ok(())
    }
}

/// JSON form (spec 11): `path`, `line` (`null` without one), `column` only when known.
impl Serialize for Location {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let column = self.position.and_then(|p| p.column);
        let mut st = s.serialize_struct("Location", 2 + usize::from(column.is_some()))?;
        st.serialize_field("path", &self.path)?;
        st.serialize_field("line", &self.position.map(|p| p.line))?;
        if let Some(c) = column {
            st.serialize_field("column", &c)?;
        }
        st.end()
    }
}

/// A problem in the agent's change that it can fix (spec 11 definitions).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Finding {
    /// The rule that found it.
    pub rule: RuleId,
    /// Whether it blocks.
    pub severity: Severity,
    /// Where it is; `None` for a finding about no file.
    pub location: Option<Location>,
    /// The other places it is about (a count over several files, a duplicate and its original), in order; empty
    /// for a finding about one place.
    pub related: Vec<Location>,
    /// The tool's own diagnostic code (`E501`), when the finding comes from a tool.
    pub code: Option<String>,
    /// The message, as the agent reads it after the location.
    pub message: String,
    /// Whether it says that its tool could not read the file: each rule of the run is told, and it is said once (06.72).
    pub unread: bool,
}

impl Finding {
    /// A finding of `rule` with no location and no code.
    pub fn new(rule: RuleId, severity: Severity, message: impl Into<String>) -> Finding {
        let message = message.into();
        Finding { rule, severity, location: None, related: Vec::new(), code: None, message, unread: false }
    }

    /// The same finding at `location`.
    pub fn at(mut self, location: Location) -> Finding {
        self.location = Some(location);
        self
    }

    /// The same finding, also about `location`.
    pub fn also(mut self, location: Location) -> Finding {
        self.related.push(location);
        self
    }

    /// Every path it is about: its location's, then its related locations', in order.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.location.iter().chain(&self.related).map(|l| l.path.as_str())
    }

    /// The same finding with the tool's diagnostic code.
    pub fn with_code(mut self, code: impl Into<String>) -> Finding {
        self.code = Some(code.into());
        self
    }

    /// The text the agent reads (spec 11): `<path>:<line> [Advice: ]<message>`, `<path> …` without a line, the
    /// message alone without a path; related locations follow as ` (also <path>:<line>, <path>)`. Never the rule
    /// id (spec 11).
    pub fn agent_text(&self) -> String {
        let mut s = String::new();
        if let Some(loc) = &self.location {
            s.push_str(&loc.to_string());
            s.push(' ');
        }
        if self.severity == Severity::Advice {
            s.push_str("Advice: ");
        }
        s.push_str(&self.message);
        if !self.related.is_empty() {
            let also: Vec<String> = self.related.iter().map(ToString::to_string).collect();
            s.push_str(" (also ");
            s.push_str(&also.join(", "));
            s.push(')');
        }
        s
    }

    /// The text the person reads (spec 11): `<rule id> <agent text>`.
    pub fn person_text(&self) -> String {
        format!("{} {}", self.rule, self.agent_text())
    }
}

/// JSON form (spec 11): `rule`, `severity`, `path`, `line`, `message`, `agent_text`; `column` and `code` only when
/// known; `related` (each `path`, `line`, `column` when known) only when the finding has related locations.
impl Serialize for Finding {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let position = self.location.as_ref().and_then(|l| l.position);
        let column = position.and_then(|p| p.column);
        let len = 6
            + usize::from(column.is_some())
            + usize::from(self.code.is_some())
            + usize::from(!self.related.is_empty());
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
        if !self.related.is_empty() {
            st.serialize_field("related", &self.related)?;
        }
        st.serialize_field("message", &self.message)?;
        st.serialize_field("agent_text", &self.agent_text())?;
        st.end()
    }
}

/// The closed list of note kinds (spec 11). Code branches on the kind, never on a note's text.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    JsonSchema,
    strum::Display,
    strum::EnumString,
)]
#[serde(rename_all = "kebab-case")]
#[strum(serialize_all = "kebab-case")]
pub enum NoteKind {
    /// A tool a rule or capability needs is not on this machine; what needs it is skipped here.
    MissingTool,
    /// An active rule cannot be enforced here (release, tool config or service lacking).
    NotEnforced,
    /// A rule has nothing to hold against this run: it holds what a change does and the run has no change, or it ran
    /// and found only warnings.
    NotApplicable,
    /// Claude was let stop with the Stop check's findings left (09.72, 09.73).
    FindingsLeft,
    /// The machine or the network got in the way.
    Machine,
    /// Configuration the person must fix.
    Config,
    /// Forge itself failed.
    ForgeFailure,
}

/// What a note is about, when it is about one item: the id of a rule, policy, capability, setup or tool (11.6,
/// Formats `<note>`'s `about`). Read back from the notes file and from pack code as the id it was written as.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct NoteSubject(String);

impl NoteSubject {
    /// The subject's id as written.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

macro_rules! subject_of {
    ($($id:ty),*) => {$(
        impl From<&$id> for NoteSubject {
            fn from(id: &$id) -> NoteSubject {
                NoteSubject(id.as_str().to_owned())
            }
        }
    )*};
}
subject_of!(RuleId, CapabilityId, SetupId, ToolId);

impl fmt::Display for NoteSubject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Who takes a note's next step (11.40).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum NextBy {
    /// Claude, given the sentence by the person.
    Claude,
    /// The person, running the command.
    Person,
}

/// A note's next step (11.40): never sent to the agent (11.41).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NextStep {
    /// Who takes it.
    pub by: NextBy,
    /// The sentence to give Claude, or the command to run.
    pub say: String,
}

impl fmt::Display for NextStep {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.by {
            NextBy::Claude => write!(f, "next: tell Claude: \"{}\"", self.say),
            NextBy::Person => write!(f, "next: run {}", self.say),
        }
    }
}

/// A message for the person (spec 11): never reaches the agent, never fails a run, never denies a command. Its one
/// JSON and stored form is `{kind, about, text, next?}` (11 Formats `<note>`): reports, `forge check --json`, the
/// notes file (09 Formats) and pack code's action response (08 Formats) all read and write it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Note {
    /// Its kind.
    pub kind: NoteKind,
    /// The item it is about; `None` (`null`) for a note about no item.
    pub about: Option<NoteSubject>,
    /// What it says.
    pub text: String,
    /// What to do about it, when Forge knows (11.40).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<NextStep>,
}

impl Note {
    /// A note about no item.
    pub fn new(kind: NoteKind, text: impl Into<String>) -> Note {
        Note { kind, about: None, text: text.into(), next: None }
    }

    /// The same note with its next step.
    pub fn next(mut self, by: NextBy, say: impl Into<String>) -> Note {
        self.next = Some(NextStep { by, say: say.into() });
        self
    }

    /// The same note about `subject`.
    pub fn about(mut self, subject: impl Into<NoteSubject>) -> Note {
        self.about = Some(subject.into());
        self
    }

    /// What makes two notes the same note (11.10): its kind, what it is about and its text. Two different failures
    /// about one item are two notes.
    pub fn identity(&self) -> (NoteKind, Option<&NoteSubject>, &str) {
        (self.kind, self.about.as_ref(), &self.text)
    }
}

impl NoteKind {
    /// Whether a note of this kind says a rule is not covered here (11.28's `Not covered`, 11.43's status line):
    /// `missing-tool`, `not-enforced` and `forge-failure`.
    pub fn uncovered(self) -> bool {
        matches!(self, NoteKind::MissingTool | NoteKind::NotEnforced | NoteKind::ForgeFailure)
    }
}

/// Adds `note` to `notes`, newest last; an earlier note with the same identity goes (11.10): a note recorded a
/// hundred times is there once.
pub fn record(notes: &mut Vec<Note>, note: Note) {
    record_with(notes, note, |n| n);
}

/// Adds `item` to `items` by the same rule, each item's note read by `note` (a note kept with when it was recorded).
pub fn record_with<T>(items: &mut Vec<T>, item: T, note: impl Fn(&T) -> &Note) {
    items.retain(|i| note(i).identity() != note(&item).identity());
    items.push(item);
}

/// The note's line (spec 11): `<about>: <text>`, or the text alone for a note about no item. Its next step is a line
/// of its own, under it (11.40).
impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.about {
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

    /// Adds a note, once (11.10, [`record`]).
    pub fn note(&mut self, note: Note) {
        record(&mut self.notes, note);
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
