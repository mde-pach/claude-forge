//! The ports a use case speaks and listens through. The composition root implements them over the terminal; a use
//! case never prints or reads a terminal any other way.
//!
//! - [`Out`]: stdout (reports) and stderr (the person's lines, each `forge: …`, 11.13).
//! - [`Prompt`]: questions to the person at a terminal (decisions, consent, setups, the selector's key).
//! - [`Tour`]: apply's questions at a terminal, asked on the whole terminal (10.79–10.84).

use forge_core::output::Note;
pub use forge_project::packs::model::project::Decision;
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
    /// The decision of its own entry before the tour; `None` when it has none.
    pub decided: Option<Decision>,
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
    /// The decision of its own entry before the tour; `None` when it follows its pack.
    pub decided: Option<Decision>,
    /// New since the last apply (10.77).
    pub new: bool,
}

/// The Rules stage (10.80–10.82): the packs, a parent before its children, and the answers so far. A pack without an
/// answer of its own follows its parent, a rule its pack; an answer equal to the one followed is not kept.
#[derive(Debug, Clone, Default)]
pub struct RulesStage {
    packs: Vec<TourPack>,
    /// Each pack's own answer; `None` when it follows its parent.
    own: Vec<Option<Decision>>,
    /// Whether each pack is answered.
    answered: Vec<bool>,
    /// Each rule's own answer; `None` when it follows its pack.
    rules: Vec<Vec<Option<Decision>>>,
}

impl RulesStage {
    /// The stage before its first answer: a pack decided by its own entry or an enclosing pack's is answered.
    pub(crate) fn new(packs: Vec<TourPack>) -> RulesStage {
        let mut answered: Vec<bool> = Vec::with_capacity(packs.len());
        for p in &packs {
            answered.push(p.decided.is_some() || p.parent.is_some_and(|at| answered[at]));
        }
        RulesStage {
            own: packs.iter().map(|p| p.decided.clone()).collect(),
            rules: packs.iter().map(|p| p.rules.iter().map(|r| r.decided.clone()).collect()).collect(),
            answered,
            packs,
        }
    }

    /// The packs, in the order they are asked.
    pub fn packs(&self) -> &[TourPack] {
        &self.packs
    }

    /// Whether pack `i` is answered.
    pub fn answered(&self, i: usize) -> bool {
        self.answered[i]
    }

    /// The first pack without an answer; the number of packs when every one has it.
    pub fn front(&self) -> usize {
        self.answered.iter().position(|a| !a).unwrap_or(self.packs.len())
    }

    /// Who pack `i` binds: its own answer, else its parent's, else the project.
    pub fn pack(&self, i: usize) -> &Decision {
        match (&self.own[i], self.packs[i].parent) {
            (Some(d), _) => d,
            (None, Some(p)) => self.pack(p),
            (None, None) => &Decision::Project,
        }
    }

    /// Who rule `j` of pack `i` binds: its own answer, else its pack's.
    pub fn rule(&self, i: usize, j: usize) -> &Decision {
        self.rules[i][j].as_ref().unwrap_or_else(|| self.pack(i))
    }

    /// Whether rule `j` of pack `i` has an answer of its own.
    pub fn sets_rule(&self, i: usize, j: usize) -> bool {
        self.rules[i][j].is_some()
    }

    /// Answers pack `i`.
    pub fn answer_pack(&mut self, i: usize, says: Decision) {
        let follows = self.packs[i].parent.is_some_and(|p| *self.pack(p) == says);
        self.own[i] = (!follows).then_some(says);
        self.answered[i] = true;
    }

    /// Answers rule `j` of pack `i`.
    pub fn answer_rule(&mut self, i: usize, j: usize, says: Decision) {
        self.rules[i][j] = (says != *self.pack(i)).then_some(says);
    }

    /// Every pack left is answered by what it follows (10.79).
    pub fn accept_rest(&mut self) {
        self.answered.fill(true);
    }

    /// The answers to record, each with the id it decides (10.82): one that differs from the entry the id had before
    /// (the answer it follows, when it has none of its own), or an own answer where it had no entry.
    pub(crate) fn changed(&self) -> impl Iterator<Item = (&str, &Decision)> {
        self.stands().filter_map(|(id, own, says, before)| {
            let answer = if before.is_some() { Some(says) } else { own };
            answer.filter(|a| Some(*a) != before).map(|a| (id, a))
        })
    }

    /// Each id whose answer is off, with its reason, a parent before its children, and whether it was not when the
    /// stage opened.
    pub(crate) fn off(&self) -> Vec<(String, String, bool)> {
        let opened = RulesStage::new(self.packs.clone());
        let both = self.stands().zip(opened.stands());
        both.filter_map(|((id, _, now, _), (_, _, was, _))| match now {
            Decision::Off(reason) => Some((id.to_owned(), reason.clone(), !matches!(was, Decision::Off(_)))),
            Decision::Project | Decision::Personal => None,
        })
        .collect()
    }

    /// Each pack and rule: its id, its own answer, the one it has, and the entry it had before.
    fn stands(&self) -> impl Iterator<Item = (&str, Option<&Decision>, &Decision, Option<&Decision>)> {
        self.packs.iter().enumerate().flat_map(move |(i, pack)| {
            let own = (pack.id.as_str(), self.own[i].as_ref(), self.pack(i), pack.decided.as_ref());
            let rules = pack
                .rules
                .iter()
                .enumerate()
                .map(move |(j, r)| (r.id.as_str(), self.rules[i][j].as_ref(), self.rule(i, j), r.decided.as_ref()));
            (!pack.id.is_empty()).then_some(own).into_iter().chain(rules)
        })
    }
}

/// The decision of an off answer (10.80): the person's reason, or the default one when none is typed.
pub fn off(reason: Option<String>) -> Decision {
    Decision::Off(reason.unwrap_or_else(|| crate::forge_yaml::OFF.to_owned()))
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
    /// The Rules stage (10.80–10.82), given back answered.
    fn rules(&mut self, stage: RulesStage) -> Option<RulesStage>;

    /// The Your files stage, these steps after those of earlier calls (10.83).
    fn files(&mut self, steps: &[FileStep]) -> Option<Vec<StepAnswer>>;

    /// The Tools stage: these tools are looked for and installed when missing, in order (10.84).
    fn tools(&mut self, names: &[String]);

    /// Where the Tools stage's tool `i` stands now.
    fn tool(&mut self, i: usize, now: Progress);
}
