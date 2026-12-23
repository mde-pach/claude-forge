//! The turn (spec 09 "Turn"): from a person's prompt to the stop Forge lets through, as one state enum with its
//! transitions, each made on the turn as it is under the store's lock and answering what the hook decides (09.107). Its
//! base is the turn snapshot; its stop record decides Stop (09.69–09.77).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use forge_check::{AdviceLedger, ApprovedTests, AtTurnStart, TurnStart};
use forge_core::PROGRAM;
use forge_core::ids::RuleId;
use forge_core::output::{Finding, Note, NoteKind, Severity};
use forge_guard::TurnChanges;
use serde::{Deserialize, Serialize};

use crate::hook::budgets::Budgets;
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

    /// Approves the edits of `tests` of `path`; a turn without a base approves nothing (09.51 approves for the turn).
    pub(crate) fn approve(&mut self, path: &str, tests: &[String]) {
        if let Some(d) = self.data_mut() {
            d.approved.extend(tests.iter().map(|k| (path.to_owned(), k.clone())));
        }
    }

    /// Keeps of `run` the advice this turn has not shown, now shown (08.52); without a turn, all of it.
    pub(crate) fn claim_advice(&mut self, run: &mut RunSummary) {
        if let Some(d) = self.data_mut() {
            run.leave_out(&d.advice);
            d.advice.extend(&run.advice());
        }
    }

    /// The catalogues given this turn (05.102).
    pub(crate) fn catalogues(&self) -> BTreeSet<String> {
        self.data().map(|d| d.catalogues.clone()).unwrap_or_default()
    }

    /// Which of the catalogues `ids` this turn had not given, now given (05.102); without a turn, all of them.
    pub(crate) fn claim_catalogues(&mut self, ids: Vec<String>) -> BTreeSet<String> {
        match self.data_mut() {
            Some(d) => ids.into_iter().filter(|id| d.catalogues.insert(id.clone())).collect(),
            None => ids.into_iter().collect(),
        }
    }

    /// A person's prompt during an open turn: it joins the request (09.34). Whether a turn is open.
    pub(crate) fn continued(&mut self, prompt: &str) -> bool {
        match self {
            Turn::Open(d) => {
                d.request.push(prompt.to_owned());
                true
            }
            Turn::None { .. } | Turn::Ended(_) => false,
        }
    }

    /// A person's prompt with the snapshot taken for it (09.33): a new turn opens from `base`, unless another prompt
    /// opened one since, which it joins.
    pub(crate) fn opened(&mut self, prompt: &str, base: TurnBase) -> Opened {
        if self.continued(prompt) {
            return Opened::Joined { unused: Some(base).filter(|b| self.base().is_none_or(|kept| kept.id != b.id)) };
        }
        let replaced = self.base().filter(|old| old.id != base.id).cloned();
        *self = Turn::Open(TurnData {
            base,
            request: vec![prompt.to_owned()],
            stops: StopRecord::default(),
            advice: AdviceLedger::new(),
            approved: BTreeSet::new(),
            catalogues: BTreeSet::new(),
        });
        Opened::New { replaced }
    }

    /// A person's prompt whose snapshot could not be taken: there is no turn (09.36), unless another prompt opened one
    /// since, which it joins.
    pub(crate) fn unopened(&mut self, prompt: &str) {
        if !self.continued(prompt) {
            *self = Turn::default();
        }
    }

    fn stops_mut(&mut self) -> &mut StopRecord {
        match self {
            Turn::None { stops } => stops,
            Turn::Open(d) | Turn::Ended(d) => &mut d.stops,
        }
    }

    /// Whether the stop is settled with no run (09.70–09.73): let through, with what the person is told.
    fn settled(&self, input: StopInput<'_>) -> Option<Option<Note>> {
        let (data, stops) = match self {
            Turn::None { stops } => (None, stops),
            Turn::Open(d) | Turn::Ended(d) => (Some(d), &d.stops),
        };
        if data.is_some_and(|d| d.base.tree == input.tree) {
            return Some(None);
        }
        let left = |text: String| Some(Some(Note::new(NoteKind::NotEnforced, text)));
        match stops.outcomes.get(input.tree) {
            Some(StopOutcome::Passed | StopOutcome::Advised) => Some(None),
            Some(StopOutcome::Failed { .. }) => left(shown_once()),
            None if stops.blocks >= input.budgets.stop_blocks => left(gave_up(stops.blocks)),
            None => None,
        }
    }

    /// The stop is let through, `last` saying how: the turn ends (09.76).
    fn let_through(&mut self, last: LastStop) {
        self.stops_mut().last = last;
        if let Turn::Open(d) = self {
            *self = Turn::Ended(d.clone());
        }
    }

    /// Settled: let through with `note`.
    fn settle(&mut self, note: Option<Note>) -> Option<Note> {
        self.let_through(if note.is_some() { LastStop::Left } else { LastStop::Clear });
        note
    }

    /// A stop begins (09.69–09.73): let through when the record settles it, else to be judged against the turn as it
    /// is now.
    pub(crate) fn stopping(&mut self, input: StopInput<'_>) -> Stopping {
        if input.continuing == Continuing::Fresh {
            self.stops_mut().blocks = 0;
        }
        match self.settled(input) {
            Some(note) => Stopping::Through(self.settle(note)),
            None => Stopping::Judge(Box::new(self.clone())),
        }
    }

    /// The stop's run is done, judged against the turn `judged` (09.74–09.76); `None`: it could not run. The text that
    /// blocks the stop, and what the person is told. A stop another one settled since is let through; a turn opened
    /// since is left as it is.
    pub(crate) fn stopped(
        &mut self,
        input: StopInput<'_>,
        judged: &Turn,
        run: Option<&mut RunSummary>,
    ) -> (Option<String>, Option<Note>) {
        if self.base() != judged.base() {
            return (run.and_then(|r| r.blocks(input.budgets)), None);
        }
        if let Some(note) = self.settled(input) {
            return (None, self.settle(note));
        }
        let Some(run) = run else {
            self.let_through(LastStop::Clear);
            return (None, None);
        };
        self.claim_advice(run);
        let block = run.blocks(input.budgets);
        let outcome = match &block {
            Some(text) if run.fails => StopOutcome::Failed { shown: text.clone() },
            Some(_) => StopOutcome::Advised,
            None => StopOutcome::Passed,
        };
        let stops = self.stops_mut();
        stops.outcomes.insert(input.tree.to_owned(), outcome);
        if block.is_none() {
            self.let_through(LastStop::Clear);
        } else {
            stops.blocks += 1;
            stops.last = LastStop::Blocked;
            if let Turn::Ended(d) = self {
                *self = Turn::Open(d.clone());
            }
        }
        (block, None)
    }
}

/// What a prompt whose snapshot was taken did to the turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Opened {
    /// It opened a turn; the earlier base, if any, can go.
    New {
        /// The base it replaces.
        replaced: Option<TurnBase>,
    },
    /// It joined the turn another prompt opened since; its own snapshot, unless the turn stands on the same one.
    Joined {
        /// The base nothing uses.
        unused: Option<TurnBase>,
    },
}

/// How a stop begins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Stopping {
    /// Let through with no run, with what the person is told.
    Through(Option<Note>),
    /// To be judged against this turn.
    Judge(Box<Turn>),
}

/// A finished run as the session reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RunSummary {
    /// Whether an error finding blocks.
    pub fails: bool,
    /// What the run wrote before it judged (04.54): each file and its line.
    pub written: Vec<(String, String)>,
    /// The findings, errors first.
    pub findings: Vec<Finding>,
    /// Each rule's hint (04.18).
    pub hints: Vec<(RuleId, String)>,
    /// Notes for the person.
    pub notes: Vec<Note>,
    /// The files its formatter rewrote in place, and what rewrote them (08.24).
    pub formatted: Vec<(String, String)>,
    /// Each rule the run was due to judge: `None` when it judged, else why it did not (09.63).
    pub enforced: BTreeMap<String, Option<String>>,
}

impl RunSummary {
    /// The advice among its findings.
    fn advice(&self) -> AdviceLedger {
        let mut advice = AdviceLedger::new();
        self.findings.iter().filter(|f| f.severity == Severity::Advice).for_each(|f| advice.add(f));
        advice
    }

    /// Leaves out the advice `shown` holds.
    fn leave_out(&mut self, shown: &AdviceLedger) {
        self.findings.retain(|f| f.severity != Severity::Advice || !shown.holds(f));
    }

    /// The text a stop is blocked with (09.74): it fails, or it advises; `None` when it passes.
    fn blocks(&self, budgets: &Budgets) -> Option<String> {
        (self.fails || !self.advice().is_empty()).then(|| budgets.stop_text.apply(&self.text()))
    }

    /// What the agent reads, each line group with the file it is about (the empty path for a finding about none).
    fn said(&self) -> Vec<(String, String)> {
        let mut said = self.written.clone();
        for (i, f) in self.findings.iter().enumerate() {
            let path = f.paths().next().unwrap_or_default().to_owned();
            said.push((path.clone(), f.agent_text()));
            // A rule's hint is read once, after its last finding (04.18).
            if !self.findings[i + 1..].iter().any(|later| later.rule == f.rule) {
                said.extend(
                    self.hints.iter().filter(|(rule, _)| rule == &f.rule).map(|(_, h)| (path.clone(), h.clone())),
                );
            }
        }
        said
    }

    /// The findings for the agent, one per line group.
    pub(crate) fn text(&self) -> String {
        self.said().into_iter().map(|(_, text)| text).collect::<Vec<_>>().join("\n")
    }

    /// Each file's findings: what is held for the batch (09.61).
    pub(crate) fn by_file(&self) -> BTreeMap<String, Vec<String>> {
        let mut by_file: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (file, text) in self.said() {
            by_file.entry(file).or_default().push(text);
        }
        by_file
    }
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

/// What a stop is decided on besides the turn.
#[derive(Debug, Clone, Copy)]
pub(crate) struct StopInput<'a> {
    /// Whether this stop continues a blocked one.
    pub continuing: Continuing,
    /// The tree hash now.
    pub tree: &'a str,
    /// The budgets.
    pub budgets: &'a Budgets,
}
