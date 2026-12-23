//! Capabilities in a session (05.21–05.61, 09.37, 09.40, 09.99): what a hook call gives the agent at a trigger,
//! decided from the call, the session's capability memory and the selector port. What a trigger fires and what is
//! given are each one change of the memory ([`MemoryStore`]); the selector is asked between the two. The hook runtime
//! performs the returned effects (design rule 12, ARCHITECTURE.md).

use std::collections::BTreeSet;
use std::time::Duration;

use forge_core::ids::{CapabilityId, SessionId};
use forge_core::output::Note;
use forge_guard::line::Line;
use forge_packs::model::items::Capability;
use serde::{Deserialize, Serialize};

use forge_core::is_forge;

use crate::deliver::{Delivery, DeliveryBudget, USE, deliver};
use crate::digest::{Digest, DigestLimits, LastTurn, Places};
use crate::gates::{ActiveCapability, Capabilities};
use crate::log::LogEntry;
use crate::select::{Verdict, call_for, decide};
use crate::selector::CapabilitySelector;
use crate::store::OffReason;
use crate::triggers::{HookCall, TriggerMemory, Triggers};

/// What a session remembers of capabilities (spec 09 "told"): those given, what the agent read of them this turn,
/// the on-demand lines offered, and the triggers' memory.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityMemory {
    given: BTreeSet<CapabilityId>,
    turn: Vec<String>,
    offered: Vec<String>,
    triggers: TriggerMemory,
}

impl CapabilityMemory {
    /// The on-demand lines offered so far in this session, in order (09.46).
    pub fn offered(&self) -> &[String] {
        &self.offered
    }

    /// What SessionStart gives again after a compaction: the capabilities given in the current turn, as the agent
    /// read them (05.54); `None` when none was.
    pub fn after_compaction(&self) -> Option<String> {
        forge_core::text::paragraphs(&self.turn)
    }

    /// A turn opened: the turn's capabilities are forgotten (09.37).
    pub fn turn_opened(&mut self) {
        self.turn.clear();
    }

    /// Gives what fits of `selected`, those given since they were chosen left out (05.53): what the agent reads.
    fn give(&mut self, selected: &[&ActiveCapability<'_>], budget: DeliveryBudget) -> Delivery {
        let delivery = deliver(selected, &self.given, budget);
        self.given.extend(delivery.given.iter().cloned());
        self.offered.extend(delivery.lines.iter().cloned());
        if !delivery.text.is_empty() {
            self.turn.push(delivery.text.clone());
        }
        delivery
    }
}

/// Where a session's capability memory is kept.
pub trait MemoryStore {
    /// Why it could not be changed.
    type Error;

    /// Changes the memory as it is now, no other hook process changing it meanwhile: `change`'s answer.
    fn change<R>(&self, change: impl FnOnce(&mut CapabilityMemory) -> R) -> Result<R, Self::Error>;
}

/// Whether the selector is asked in this session.
#[derive(Clone, Copy)]
pub enum SelectorHere<'a> {
    /// Asked through this port.
    On(&'a dyn CapabilitySelector),
    /// Not asked, and why (05.34, 05.36).
    Off(OffReason),
}

impl std::fmt::Debug for SelectorHere<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SelectorHere::On(_) => f.write_str("On"),
            SelectorHere::Off(r) => write!(f, "Off({r:?})"),
        }
    }
}

/// Everything a trigger needs besides the call and the memory.
#[derive(Debug, Clone, Copy)]
pub struct TriggerScope<'a, 'c> {
    /// The capability triggers.
    pub triggers: &'a Triggers,
    /// The session plan's active capabilities.
    pub capabilities: &'a Capabilities<'c>,
    /// The selector, or why it is off.
    pub selector: SelectorHere<'a>,
    /// Where the digest's paths are shown from.
    pub places: Places<'a>,
    /// The digest's limits.
    pub limits: DigestLimits,
    /// The delivery budget.
    pub budget: DeliveryBudget,
    /// The session.
    pub session: &'a SessionId,
    /// Now, since the Unix epoch.
    pub now: Duration,
}

/// What the runtime does after a trigger.
#[derive(Debug, Clone, PartialEq)]
pub enum CapabilityEffect {
    /// Append to the capability log.
    Log(Vec<LogEntry>),
    /// Record a note for the person.
    Note(Note),
}

/// What a hook call gives at its triggers.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TriggerOutcome {
    /// The hook's additional context (05.50); `None` when nothing is given. Never blocks, asks or fails (05.61).
    pub context: Option<String>,
    /// What the runtime performs.
    pub effects: Vec<CapabilityEffect>,
}

/// What `call` gives the agent. `last_turn` reads the session's last turn, only when the selector is asked.
pub fn at_trigger<M: MemoryStore>(
    scope: &TriggerScope<'_, '_>,
    call: &HookCall<'_>,
    memory: &M,
    last_turn: &dyn Fn() -> Option<LastTurn>,
) -> Result<TriggerOutcome, M::Error> {
    let mut outcome = TriggerOutcome::default();
    let (requests, given) = memory.change(|m| (scope.triggers.fire(call, &mut m.triggers), m.given.clone()))?;
    let request = forge_core::text::paragraphs(requests.iter().map(|r| r.text.as_str())).unwrap_or_default();
    let candidates = scope.capabilities.candidates(&given);
    let selector = match scope.selector {
        SelectorHere::On(s) if !request.is_empty() && !candidates.is_empty() => s,
        _ => return Ok(outcome),
    };

    let digest = Digest::of(&request, last_turn(), &scope.places, &scope.limits);
    let caps: Vec<&Capability> = candidates.iter().map(|c| c.capability).collect();
    let call = call_for(digest, &caps);
    let answer = match selector.answer(&call) {
        Ok(a) => a,
        Err(e) => {
            outcome.effects.push(CapabilityEffect::Note(e.note()));
            return Ok(outcome);
        }
    };
    let decisions = decide(&caps, &answer);
    let selected: Vec<_> =
        candidates.iter().zip(&decisions).filter(|(_, d)| d.verdict == Verdict::Selected).map(|(c, _)| *c).collect();
    outcome.effects.push(CapabilityEffect::Log(
        decisions
            .into_iter()
            .map(|decision| LogEntry::Decision { at: scope.now, session: scope.session.clone(), decision })
            .collect(),
    ));
    if !selected.is_empty() {
        let delivery = memory.change(|m| m.give(&selected, scope.budget))?;
        outcome.effects.extend(delivery.notes().into_iter().map(CapabilityEffect::Note));
        outcome.context = (!delivery.text.is_empty()).then_some(delivery.text);
    }
    Ok(outcome)
}

/// The loads a Bash call the guard let through makes: one per `claude-forge use <name>` naming an active
/// capability (05.60).
pub fn loads(line: &Line, capabilities: &Capabilities<'_>, session: &SessionId, now: Duration) -> Vec<LogEntry> {
    let mut out = Vec::new();
    for c in &line.commands {
        for &at in &c.positions {
            if !is_forge(c.name_at(at)) || c.words.get(at + 1).map(|w| w.text.as_str()) != Some(USE) {
                continue;
            }
            let Some(cap) = c.words.get(at + 2).and_then(|w| capabilities.named(&w.text)) else {
                continue;
            };
            out.push(LogEntry::Load { at: now, session: session.clone(), capability: cap.id().clone() });
        }
    }
    out
}
