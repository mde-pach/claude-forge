//! The turn (spec 09 "Turn"): from a person's prompt to the stop Forge lets through, as one state enum with its
//! transitions. Its base is the turn snapshot; its stop record decides Stop (09.69–09.77).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use forge_check::{AdviceLedger, ApprovedTests, AtTurnStart, TurnStart};
use forge_core::PROGRAM;
use forge_core::output::{Note, NoteKind};
use forge_guard::TurnChanges;
use serde::{Deserialize, Serialize};

use crate::hook::budgets::Budgets;
use crate::hook::error::HookError;
use crate::hook::event::Continuing;

/// Whether git tracked a path when the snapshot was taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Tracking {
    /// Tracked.
    Tracked,
    /// Untracked (not ignored).
    Untracked,
}

/// What an uncommitted path was when the turn opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum BaseState {
    /// Deleted.
    Deleted,
    /// Copied into the base's directory.
    Copied,
    /// Larger than the copy budget: not copied (09.35).
    TooLarge,
}

/// One uncommitted path of the base.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct BaseEntry {
    /// What it was.
    pub state: BaseState,
    /// Whether git tracked it.
    pub tracking: Tracking,
}

/// The turn snapshot (spec 09 "Turn snapshot"): HEAD, the tree hash, every uncommitted path; the copies live in
/// the session store's directory named by `id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TurnBase {
    /// The directory under the session's `bases/` holding the copies.
    pub id: String,
    /// HEAD; `None` before the first commit.
    pub head: Option<String>,
    /// The tree hash.
    pub tree: String,
    /// Each uncommitted path.
    pub uncommitted: BTreeMap<String, BaseEntry>,
}

impl TurnBase {
    /// Where the copy of `path` is, under `bases` (the session's `bases/` directory).
    pub(crate) fn copy_of(&self, bases: &Path, path: &str) -> PathBuf {
        bases.join(&self.id).join("files").join(path)
    }

    /// The base as a run reads it (chapter 08).
    pub(crate) fn turn_start(&self, bases: &Path) -> TurnStart {
        let uncommitted = self
            .uncommitted
            .iter()
            .filter_map(|(p, e)| match e.state {
                BaseState::Deleted => Some((p.clone(), AtTurnStart::Deleted)),
                BaseState::Copied => Some((p.clone(), AtTurnStart::Copy(self.copy_of(bases, p)))),
                BaseState::TooLarge => None,
            })
            .collect();
        TurnStart { head: self.head.clone(), uncommitted }
    }

    /// The tracked paths uncommitted when the turn opened (04.115).
    pub(crate) fn changes(&self) -> TurnChanges {
        TurnChanges::Known(
            self.uncommitted.iter().filter(|(_, e)| e.tracking == Tracking::Tracked).map(|(p, _)| p.clone()).collect(),
        )
    }
}

/// The last outcome at Stop for one tree (spec 09 "Stop record").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "lowercase")]
pub(crate) enum StopOutcome {
    /// The run passed.
    Passed,
    /// It failed, and the agent was shown this text.
    Failed {
        /// The text shown.
        shown: String,
    },
    /// Only advice: shown once.
    Advised,
}

/// How the turn's last stop went, for the person's status line (11.43).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum LastStop {
    /// No stop yet, or one let through with nothing left.
    #[default]
    Clear,
    /// Blocked: the agent keeps working.
    Blocked,
    /// Let through with the findings left (09.72, 09.73).
    Left,
}

/// The turn's blocked stops and the outcome per tree hash.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StopRecord {
    /// Stops blocked in a row.
    pub blocks: u32,
    /// The last outcome for each tree hash.
    pub outcomes: BTreeMap<String, StopOutcome>,
    /// How the last stop went.
    pub last: LastStop,
}

/// An open or ended turn's data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TurnData {
    /// The base.
    pub base: TurnBase,
    /// The person's prompts, in order.
    pub request: Vec<String>,
    /// The stop record.
    pub stops: StopRecord,
    /// The advice shown this turn (chapter 08).
    pub advice: AdviceLedger,
    /// The test edits approved this turn (09.51): repository path and test key.
    pub approved: BTreeSet<(String, String)>,
    /// The catalogues given this turn (05.102).
    pub catalogues: BTreeSet<String>,
}

/// The turn's state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub(crate) enum Turn {
    /// No turn yet, or its snapshot could not be taken: Stop judges every uncommitted change (09.77).
    None {
        /// Stops without a base still keep their record.
        stops: StopRecord,
    },
    /// Open.
    Open(TurnData),
    /// Forge let the agent stop.
    Ended(TurnData),
}

impl Default for Turn {
    fn default() -> Turn {
        Turn::None { stops: StopRecord::default() }
    }
}

impl Turn {
    /// How the last stop went (11.43).
    pub(crate) fn last_stop(&self) -> LastStop {
        match self {
            Turn::None { stops } => stops.last,
            Turn::Open(d) | Turn::Ended(d) => d.stops.last,
        }
    }

    /// The turn's data, when a turn is open or ended.
    fn data(&self) -> Option<&TurnData> {
        match self {
            Turn::None { .. } => None,
            Turn::Open(d) | Turn::Ended(d) => Some(d),
        }
    }

    fn data_mut(&mut self) -> Option<&mut TurnData> {
        match self {
            Turn::None { .. } => None,
            Turn::Open(d) | Turn::Ended(d) => Some(d),
        }
    }

    /// The base, when there is one.
    pub(crate) fn base(&self) -> Option<&TurnBase> {
        self.data().map(|d| &d.base)
    }

    /// The turn request, when a turn is open or ended.
    pub(crate) fn request(&self) -> &[String] {
        self.data().map_or(&[], |d| &d.request)
    }

    /// The advice shown this turn.
    pub(crate) fn advice(&self) -> AdviceLedger {
        self.data().map_or_else(AdviceLedger::new, |d| d.advice.clone())
    }

    /// The test edits approved this turn (09.51).
    pub(crate) fn approved(&self) -> ApprovedTests {
        let mut out = ApprovedTests::new();
        for (path, key) in self.data().into_iter().flat_map(|d| &d.approved) {
            out.approve(path, key);
        }
        out
    }

    /// The same turn with the edits of `tests` of `path` approved; a turn without a base approves nothing (09.51
    /// approves for the turn).
    pub(crate) fn with_approved(mut self, path: &str, tests: &[String]) -> Turn {
        if let Some(d) = self.data_mut() {
            d.approved.extend(tests.iter().map(|k| (path.to_owned(), k.clone())));
        }
        self
    }

    /// The same turn with `advice` added to its ledger.
    pub(crate) fn with_advice(mut self, advice: &AdviceLedger) -> Turn {
        if let Some(d) = self.data_mut() {
            d.advice.extend(advice);
        }
        self
    }

    /// The catalogues given this turn (05.102).
    pub(crate) fn catalogues(&self) -> BTreeSet<String> {
        self.data().map(|d| d.catalogues.clone()).unwrap_or_default()
    }

    /// The same turn with `ids` given.
    pub(crate) fn with_catalogues(mut self, ids: &[String]) -> Turn {
        if let Some(d) = self.data_mut() {
            d.catalogues.extend(ids.iter().cloned());
        }
        self
    }

    /// The turn as it is now with `change` made (09.107): a prompt or a stop changes only what it decided, so an
    /// update made since it read the turn is kept.
    pub(crate) fn changed(self, change: &TurnChange) -> Turn {
        match (change, self) {
            (TurnChange::New(turn), _) => turn.clone(),
            (TurnChange::Prompt(text), Turn::Open(mut d)) => {
                d.request.push(text.clone());
                Turn::Open(d)
            }
            (TurnChange::Prompt(_), other) => other,
            (TurnChange::Stopped { stops, .. }, Turn::None { .. }) => Turn::None { stops: stops.clone() },
            (TurnChange::Stopped { stops, advice, open }, Turn::Open(mut d) | Turn::Ended(mut d)) => {
                d.stops = stops.clone();
                d.advice.extend(advice);
                if *open { Turn::Open(d) } else { Turn::Ended(d) }
            }
        }
    }
}

/// What a prompt or a stop changes of the turn, made on the turn as it is then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TurnChange {
    /// The open turn's request gets this prompt (09.34).
    Prompt(String),
    /// A new turn, or none (09.33, 09.36).
    New(Turn),
    /// A stop's outcome: its stop record, the advice its run showed, and whether the turn stays open (09.69–09.77).
    Stopped {
        /// The stop record.
        stops: StopRecord,
        /// The advice the run showed.
        advice: AdviceLedger,
        /// Whether the stop blocked.
        open: bool,
    },
}

/// What a person's prompt did to the turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PromptStep {
    /// The open turn continues with the prompt (09.34).
    Continued(TurnChange),
    /// A new turn opened (09.33); the earlier base, if any, can go.
    Opened {
        /// The new turn.
        turn: Turn,
        /// The base it replaces.
        replaced: Option<TurnBase>,
    },
    /// The snapshot could not be taken: the turn is none, the earlier base is kept (09.36).
    NoSnapshot(Turn, Note),
}

fn keep_prompt(text: &str, budgets: &Budgets) -> String {
    text.chars().take(budgets.prompt_chars).collect()
}

/// A person's prompt (09.33–09.38). `snapshot` is taken only when a turn opens.
pub(crate) fn on_person_prompt(
    turn: Turn,
    text: &str,
    budgets: &Budgets,
    snapshot: impl FnOnce() -> Result<TurnBase, HookError>,
) -> PromptStep {
    match turn {
        Turn::Open(_) => PromptStep::Continued(TurnChange::Prompt(keep_prompt(text, budgets))),
        other => match snapshot() {
            Ok(base) => PromptStep::Opened {
                replaced: other.base().cloned(),
                turn: Turn::Open(TurnData {
                    base,
                    request: vec![keep_prompt(text, budgets)],
                    stops: StopRecord::default(),
                    advice: AdviceLedger::new(),
                    approved: BTreeSet::new(),
                    catalogues: BTreeSet::new(),
                }),
            },
            Err(e) => PromptStep::NoSnapshot(
                Turn::None { stops: StopRecord::default() },
                Note::new(NoteKind::ForgeFailure, format!("The turn's snapshot could not be taken: {e}")),
            ),
        },
    }
}

/// How a Stop run went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunVerdict {
    /// An error finding blocks.
    Fails,
    /// Only advice.
    Advises,
    /// Nothing to say.
    Passes,
}

/// A finished run as the session reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RunSummary {
    /// How it went.
    pub verdict: RunVerdict,
    /// The findings for the agent, errors first, one per line group.
    pub text: String,
    /// Each judged file's findings (after-edit runs: what is held for the batch).
    pub by_file: BTreeMap<String, Vec<String>>,
    /// The advice the run showed.
    pub advice: AdviceLedger,
    /// Notes for the person.
    pub notes: Vec<Note>,
    /// The files its formatter rewrote in place, and what rewrote them (08.24).
    pub formatted: Vec<(String, String)>,
    /// Each rule the run was due to judge: `None` when it judged, else why it did not (09.63).
    pub enforced: BTreeMap<String, Option<String>>,
}

/// What Stop decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StopStep {
    /// Block with this text, or let through.
    pub block: Option<String>,
    /// What it changes of the turn.
    pub change: TurnChange,
    /// Notes for the person.
    pub notes: Vec<Note>,
}

fn shown_once() -> String {
    format!(
        "Claude stopped with the Stop check's findings left after being shown them once; run {PROGRAM} check to see them."
    )
}

fn gave_up(n: u32) -> String {
    format!(
        "The Stop check failed {n} times in one turn, so Claude was let stop with the failures left; run {PROGRAM} check to see them."
    )
}

/// The inputs of a Stop decision besides the turn.
#[derive(Debug, Clone, Copy)]
pub(crate) struct StopInput<'a> {
    /// Whether this stop continues a blocked one.
    pub continuing: Continuing,
    /// The tree hash now.
    pub tree: &'a str,
    /// The budgets.
    pub budgets: &'a Budgets,
}

/// Stop (09.69–09.77). `run` judges the turn's change against its base (or every uncommitted change without one)
/// with the turn's advice ledger; it is called only when nothing settles the stop first.
pub(crate) fn on_stop(
    turn: Turn,
    input: StopInput<'_>,
    run: impl FnOnce(Option<&TurnBase>, &AdviceLedger) -> Result<RunSummary, HookError>,
) -> StopStep {
    let (data, mut stops) = match turn {
        Turn::None { stops } => (None, stops),
        Turn::Open(d) | Turn::Ended(d) => {
            let s = d.stops.clone();
            (Some(d), s)
        }
    };
    if input.continuing == Continuing::Fresh {
        stops.blocks = 0;
    }
    let mut notes = Vec::new();
    let settled = if data.as_ref().is_some_and(|d| d.base.tree == input.tree) {
        Some(None)
    } else {
        match stops.outcomes.get(input.tree) {
            Some(StopOutcome::Passed | StopOutcome::Advised) => Some(None),
            Some(StopOutcome::Failed { .. }) => Some(Some(shown_once())),
            None if stops.blocks >= input.budgets.stop_blocks => Some(Some(gave_up(stops.blocks))),
            None => None,
        }
    };
    let advice = data.as_ref().map(|d| d.advice.clone()).unwrap_or_default();
    let mut shown = AdviceLedger::new();
    stops.last = LastStop::Clear;
    let block = match settled {
        Some(note) => {
            if note.is_some() {
                stops.last = LastStop::Left;
            }
            notes.extend(note.map(|n| Note::new(NoteKind::NotEnforced, n)));
            None
        }
        None => match run(data.as_ref().map(|d| &d.base), &advice) {
            Err(e) => {
                notes.push(Note::new(NoteKind::ForgeFailure, format!("The Stop check could not run: {e}")));
                None
            }
            Ok(r) => {
                notes.extend(r.notes.iter().cloned());
                shown.extend(&r.advice);
                let text = input.budgets.stop_text.apply(&r.text);
                match r.verdict {
                    RunVerdict::Fails => {
                        stops.outcomes.insert(input.tree.to_owned(), StopOutcome::Failed { shown: text.clone() });
                        Some(text)
                    }
                    RunVerdict::Advises => {
                        stops.outcomes.insert(input.tree.to_owned(), StopOutcome::Advised);
                        Some(text)
                    }
                    RunVerdict::Passes => {
                        stops.outcomes.insert(input.tree.to_owned(), StopOutcome::Passed);
                        None
                    }
                }
            }
        },
    };
    if block.is_some() {
        stops.blocks += 1;
        stops.last = LastStop::Blocked;
    }
    let change = TurnChange::Stopped { stops, advice: shown, open: block.is_some() };
    StopStep { block, change, notes }
}
