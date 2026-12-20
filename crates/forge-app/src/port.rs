//! The ports a use case speaks and listens through. The composition root implements them over the terminal; a use
//! case never prints or reads a terminal any other way.
//!
//! - [`Out`]: stdout (reports) and stderr (the person's lines, each `forge: …`, 11.13).
//! - [`Prompt`]: questions to the person at a terminal (decisions, consent, setups, the selector's key).
//! - [`Tour`]: apply's questions at a terminal, asked on the whole terminal (10.79–10.84).

use forge_core::output::Note;
pub use forge_tools::provision::Progress;

/// stdout was closed before the report was written (`forge status | head`): the command ends quietly, exit 141
/// (11.16).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("stdout is closed")]
pub struct StdoutClosed;

/// `text` as the person reads it on stderr (11.13): `forge: ` before each of its lines, the lines joined by newlines.
/// The one form of a line told to the person: the terminal's lines and questions, and an ask's rule line (09.81).
pub fn person_text(text: &str) -> String {
    text.lines().map(|l| format!("forge: {l}")).collect::<Vec<_>>().join("\n")
}

/// Where a use case's words go.
pub trait Out: Sync {
    /// Writes `text` to stdout as it is (a report, a capability's text, JSON).
    fn print(&self, text: &str) -> Result<(), StdoutClosed>;

    /// Writes one line for the person on stderr; the port puts `forge: ` before it (11.13).
    fn tell(&self, line: &str);

    /// Writes a note on stderr (11.8, 11.40): `forge: note: <about>: <text>`, then its next step on the line under
    /// it, `forge:   next: …`. The one form of a note a command other than a report command tells.
    fn note(&self, note: &Note) {
        match &note.next {
            Some(step) => self.tell(&format!("note: {note}\n  {step}")),
            None => self.tell(&format!("note: {note}")),
        }
    }
}

/// Whether a person can be asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Terminal {
    /// stdin and stderr are a terminal.
    Attended,
    /// Nobody to ask (CI, a pipe).
    Absent,
}

/// One question to the person. Its text is the whole question, without `forge: `.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Question<'a> {
    /// `[y/N]`.
    YesNo(&'a str),
    /// One of these keys (`[p]roject / [e]ach person / …`, written in the text).
    Choice {
        /// The question, with its choices.
        text: &'a str,
        /// The keys accepted.
        keys: &'a [char],
    },
    /// A line of text (a reason).
    Line(&'a str),
    /// A line of text read with echo off (a key).
    Secret(&'a str),
}

/// The person's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// Yes.
    Yes,
    /// No, or anything but yes (`[y/N]`).
    No,
    /// One of the keys.
    Key(char),
    /// A line (trimmed).
    Text(String),
}

/// The person at the terminal.
pub trait Prompt: Sync {
    /// Whether a person can be asked at all.
    fn terminal(&self) -> Terminal;

    /// Asks `question`. Called only when [`Prompt::terminal`] is [`Terminal::Attended`].
    fn ask(&self, question: &Question<'_>) -> Reply;

    /// Opens apply's tour on the whole terminal (10.79); it ends when dropped, and the lines told meanwhile are
    /// printed then. Called only when [`Prompt::terminal`] is [`Terminal::Attended`].
    fn tour(&self) -> Box<dyn Tour + '_>;
}

/// Who an answer binds (10.80).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bind {
    /// The project: every session here.
    Project,
    /// Each person who takes it (`personal`).
    Me,
    /// Nobody, for this reason.
    Off(String),
}

/// A pack of the Rules stage (10.80).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TourPack {
    /// Its id (empty for the project layer's items).
    pub id: String,
    /// The index of its parent among the stage's packs (a parent comes before its children).
    pub parent: Option<usize>,
    /// The pack's description.
    pub description: String,
    /// Why it is active.
    pub why: Vec<String>,
    /// Its decision before the tour; `None` when undecided.
    pub answer: Option<Bind>,
    /// Its active rules and policies.
    pub rules: Vec<TourRule>,
}

/// A rule of a [`TourPack`] (10.81).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TourRule {
    /// Its id.
    pub id: String,
    /// Its description.
    pub description: String,
    /// The decision of its own entry; `None` when it follows its pack.
    pub own: Option<Bind>,
    /// New since the last apply (10.77).
    pub new: bool,
}

/// The Rules stage's answers, index for index with its packs (10.82).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RulesAnswers {
    /// Each pack's own answer; `None` when it follows its parent.
    pub packs: Vec<Option<Bind>>,
    /// Each rule's own answer; `None` when it follows its pack.
    pub rules: Vec<Vec<Option<Bind>>>,
}

/// A step of the Your files stage (10.83).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileStep {
    /// Its title.
    pub title: String,
    /// What it does, in a sentence.
    pub what: String,
    /// What it changes: file lines, diff lines, commands.
    pub body: Vec<String>,
    /// How it is answered.
    pub kind: StepKind,
}

/// How a [`FileStep`] is answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepKind {
    /// `Write them` or `Cancel` (10.7, 10.8).
    Write,
    /// `Accept` or `Skip`.
    Proposal,
    /// `Accept` or `Skip`, a skip asking its reason (05.77).
    Setup,
}

/// A [`FileStep`]'s answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepAnswer {
    /// Write them, or accept.
    Yes,
    /// Cancel or skip; a setup's reason.
    No(Option<String>),
}

/// Apply's tour (10.79): stages asked in turn on the whole terminal. `None` from a stage: the person ended apply.
pub trait Tour {
    /// The Rules stage (10.80–10.82).
    fn rules(&mut self, packs: &[TourPack]) -> Option<RulesAnswers>;

    /// The Your files stage, these steps after those of earlier calls (10.83).
    fn files(&mut self, steps: &[FileStep]) -> Option<Vec<StepAnswer>>;

    /// The Tools stage: these tools are looked for and installed when missing, in order (10.84).
    fn tools(&mut self, names: &[String]);

    /// Where the Tools stage's tool `i` stands now.
    fn tool(&mut self, i: usize, now: Progress);
}

/// No terminal: nobody is ever asked.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoTerminal;

impl Prompt for NoTerminal {
    fn terminal(&self) -> Terminal {
        Terminal::Absent
    }

    fn ask(&self, _: &Question<'_>) -> Reply {
        Reply::No
    }

    fn tour(&self) -> Box<dyn Tour + '_> {
        Box::new(NoTour)
    }
}

/// No terminal: every stage ends apply.
struct NoTour;

impl Tour for NoTour {
    fn rules(&mut self, _: &[TourPack]) -> Option<RulesAnswers> {
        None
    }

    fn files(&mut self, _: &[FileStep]) -> Option<Vec<StepAnswer>> {
        None
    }

    fn tools(&mut self, _: &[String]) {}

    fn tool(&mut self, _: usize, _: Progress) {}
}
