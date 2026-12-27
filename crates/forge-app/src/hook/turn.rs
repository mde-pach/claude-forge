//! The turn (spec 09 "Turn"): from a person's prompt to the stop Forge lets through, as one state enum with its
//! transitions, each made on the turn as it is under the store's lock and answering what the hook decides (09.107). Its
//! base is the turn snapshot; its stop record decides Stop (09.69–09.77).

use std::collections::{BTreeMap, BTreeSet};

use forge_check::{AdviceLedger, ApprovedTests, TurnStart};
use forge_core::PROGRAM;
use forge_core::ids::RuleId;
use forge_core::output::{Finding, Note, NoteKind, Severity};
use forge_core::world::git::Tracking;
use forge_guard::TurnChanges;
use serde::{Deserialize, Serialize};

use crate::hook::budgets;
use crate::hook::event::{Continuing, ToolUseId};

/// The last outcome at Stop for one tree (spec 09 "Stop record").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "lowercase")]
pub(crate) enum StopOutcome {
    /// The run passed.
    Passed,
    /// It failed, and the agent was shown its findings.
    Failed {
        /// What it says of the steps it did not reach (08.20).
        unreached: Option<String>,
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
    /// The turn snapshot.
    pub base: TurnStart,
    /// The person's prompts, in order.
    pub request: Vec<String>,
    /// The stop record.
    pub stops: StopRecord,
    /// The advice shown this turn (chapter 08).
    pub advice: AdviceLedger,
    /// The test edits approved this turn (09.51): repository path and test key.
    pub approved: BTreeSet<(String, String)>,
    /// The tests each edit asked for was found to change, by call (09.51): approved when the call runs.
    pub compared: BTreeMap<ToolUseId, ComparedTests>,
    /// The catalogues given this turn (05.102).
    pub catalogues: BTreeSet<String>,
}

/// The tests an edit was found to change before it ran (09.50).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ComparedTests {
    /// The file, by its repository path.
    pub path: String,
    /// The tests' keys.
    pub tests: BTreeSet<String>,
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
    pub(crate) fn base(&self) -> Option<&TurnStart> {
        self.data().map(|d| &d.base)
    }

    /// The tracked paths uncommitted when the turn opened (04.115).
    pub(crate) fn changes(&self) -> TurnChanges {
        self.base().map_or(TurnChanges::Unknown, |base| {
            let tracked = base.uncommitted().filter(|(_, tracking)| *tracking == Tracking::Tracked);
            TurnChanges::Known(tracked.map(|(path, _)| path.to_owned()).collect())
        })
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

    /// The tests the call `id` was found to change.
    pub(crate) fn compared(&self, id: &ToolUseId) -> Option<&ComparedTests> {
        self.data()?.compared.get(id)
    }

    /// Keeps the tests the call `id` was found to change; without a turn, nothing (09.51 approves for the turn).
    pub(crate) fn compare(&mut self, id: ToolUseId, found: ComparedTests) {
        if let Some(d) = self.data_mut() {
            d.compared.insert(id, found);
        }
    }

    /// The call `id` ran: the edits of the tests it was found to change are approved.
    pub(crate) fn approve(&mut self, id: &ToolUseId) {
        if let Some(d) = self.data_mut()
            && let Some(ComparedTests { path, tests }) = d.compared.remove(id)
        {
            d.approved.extend(tests.into_iter().map(|test| (path.clone(), test)));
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
    pub(crate) fn opened(&mut self, prompt: &str, base: TurnStart) -> Opened {
        if self.continued(prompt) {
            return Opened::Joined;
        }
        *self = Turn::Open(TurnData {
            base,
            request: vec![prompt.to_owned()],
            stops: StopRecord::default(),
            advice: AdviceLedger::new(),
            approved: BTreeSet::new(),
            compared: BTreeMap::new(),
            catalogues: BTreeSet::new(),
        });
        Opened::New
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
        if data.is_some_and(|d| d.base.tree() == input.tree) {
            return Some(None);
        }
        let left = |text: String| Some(Some(Note::new(NoteKind::FindingsLeft, text)));
        match stops.outcomes.get(input.tree) {
            Some(StopOutcome::Passed | StopOutcome::Advised) => Some(None),
            Some(StopOutcome::Failed { unreached }) => left(shown_once(unreached.as_deref())),
            None if stops.blocks >= budgets::STOP_BLOCKS => left(gave_up(stops.blocks)),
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
            return (run.and_then(|r| r.blocks()), None);
        }
        if let Some(note) = self.settled(input) {
            return (None, self.settle(note));
        }
        let Some(run) = run else {
            self.let_through(LastStop::Clear);
            return (None, None);
        };
        self.claim_advice(run);
        let block = run.blocks();
        let outcome = match &block {
            Some(_) if run.fails => StopOutcome::Failed { unreached: run.unreached.take() },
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Opened {
    /// It opened a turn.
    New,
    /// It joined the turn another prompt opened since.
    Joined,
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
    /// What it says of the steps it did not reach (08.20).
    pub unreached: Option<String>,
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
    fn blocks(&self) -> Option<String> {
        (self.fails || !self.advice().is_empty()).then(|| budgets::STOP_TEXT.apply(&self.text()))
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

fn shown_once(unreached: Option<&str>) -> String {
    let unreached = unreached.map(|u| format!("; {u}")).unwrap_or_default();
    format!(
        "Claude stopped with the Stop check's findings left after being shown them once; run {PROGRAM} check to see them{unreached}."
    )
}

fn gave_up(n: u32) -> String {
    format!(
        "The Stop check failed {n} times in one turn, so Claude was let stop; the tree as it is now was not checked: run {PROGRAM} check to see what is left."
    )
}

/// What a stop is decided on besides the turn.
#[derive(Debug, Clone, Copy)]
pub(crate) struct StopInput<'a> {
    /// Whether this stop continues a blocked one.
    pub continuing: Continuing,
    /// The tree hash now.
    pub tree: &'a str,
}
