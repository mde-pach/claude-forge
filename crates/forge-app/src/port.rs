//! The ports a use case speaks and listens through. The composition root implements them over the terminal; a use
//! case never prints or reads a terminal any other way.
//!
//! - [`Out`]: stdout (reports) and stderr (the person's lines, each `forge: …`, 11.13).
//! - [`Prompt`]: questions to the person at a terminal (decisions, consent, setups, the selector's key).
//! - [`ServerFacets`]: the active tools' servers as apply writes them (10.32–10.36).
//! - [`RecordedNotes`]: the notes hooks recorded for the person (11.9), taken by `forge status` and `forge apply`.

use forge_apply::desired::Server;
use forge_core::output::Note;
use forge_core::world::home::RepoId;
use forge_model::Plan;

/// stdout was closed before the report was written (`forge status | head`): the command ends quietly, exit 141
/// (11.16).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("stdout is closed")]
pub struct StdoutClosed;

/// Where a use case's words go.
pub trait Out {
    /// Writes `text` to stdout as it is (a report, a capability's text, JSON).
    fn print(&self, text: &str) -> Result<(), StdoutClosed>;

    /// Writes one line for the person on stderr; the port puts `forge: ` before it (11.13).
    fn tell(&self, line: &str);

    /// Writes a note on stderr as `forge: note: <note>` (11.8).
    fn note(&self, note: &Note) {
        self.tell(&format!("note: {note}"));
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
pub trait Prompt {
    /// Whether a person can be asked at all.
    fn terminal(&self) -> Terminal;

    /// Asks `question`. Called only when [`Prompt::terminal`] is [`Terminal::Attended`].
    fn ask(&self, question: &Question<'_>) -> Reply;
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
}

/// The servers of a plan's active tools, rendered from their `serve.mcp` facets for this project (06.142, 10.32).
pub trait ServerFacets {
    /// The servers apply writes for `plan`.
    fn servers(&self, plan: &Plan<'_, '_>) -> Vec<Server>;
}

/// No server facet is rendered.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoServers;

impl ServerFacets for NoServers {
    fn servers(&self, _: &Plan<'_, '_>) -> Vec<Server> {
        Vec::new()
    }
}

/// The notes hooks recorded for the person in the repository's state (11.9, 11.10).
pub trait RecordedNotes {
    /// The recorded notes, removed from the store (`forge status` and `forge apply` print them, then clear them).
    fn take(&self, repo: &RepoId) -> Vec<Note>;
}

/// No note store.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoRecordedNotes;

impl RecordedNotes for NoRecordedNotes {
    fn take(&self, _: &RepoId) -> Vec<Note> {
        Vec::new()
    }
}
