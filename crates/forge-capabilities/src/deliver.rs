//! Delivery (05.50–05.56): what the agent reads of the capabilities selected at one trigger. Injected ones are
//! their text; on-demand ones are one line each under a heading, naming the command that prints the text. The
//! heading and the line's suffix are the only words Forge writes (11.12).

use std::collections::BTreeSet;

use forge_core::ids::CapabilityId;
use forge_core::output::{Note, NoteKind, NoteSubject};
use forge_packs::model::items::Deliver;

use crate::gates::ActiveCapability;

/// The heading of the on-demand lines (05.50).
pub const ON_DEMAND_HEADING: &str = "Available if the task turns out to need them:";
/// Forge's program as the agent runs it (05.51, 05.57).
pub const PROGRAM: &str = "claude-forge";
/// The names every install provides for Forge's program (12.5).
pub const INSTALLED_NAMES: [&str; 2] = [PROGRAM, "forge"];

/// Whether a command name (a basename) runs Forge: either installed name (12.5).
pub fn is_forge(name: &str) -> bool {
    INSTALLED_NAMES.contains(&name)
}
/// Its subcommand that prints a capability's text.
pub const USE: &str = "use";
/// What separates the parts of the context.
const BLANK_LINE: &str = "\n\n";

/// The numbers of delivery (PLAN §6 rule 13): the session's budgets hold them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeliveryBudget {
    /// Characters the capabilities given at one trigger may total (05.55).
    pub chars: usize,
}

/// An on-demand line (05.51).
pub fn on_demand_line(cap: &ActiveCapability<'_>) -> String {
    format!(
        "- {name}: {description} To use it, run: {PROGRAM} {USE} {name}",
        name = cap.name,
        description = cap.capability.description.trim()
    )
}

/// What one trigger gives.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Delivery {
    /// The additional context; empty when nothing is given.
    pub text: String,
    /// The capabilities given, as text or as a line, in the order given.
    pub given: Vec<CapabilityId>,
    /// The injected texts given (for the turn's memory, 05.54).
    pub texts: Vec<String>,
    /// The on-demand lines given (for the refusal of Forge's own commands, 09.46).
    pub lines: Vec<String>,
    /// Injected capabilities given as lines, their texts not fitting (05.55).
    pub as_lines: Vec<CapabilityId>,
    /// Capabilities left out, not even their line fitting; not marked given (05.56).
    pub left_out: Vec<CapabilityId>,
    /// Selected capabilities not given because one they yield to is selected or given (05.52).
    pub yielded: Vec<CapabilityId>,
}

impl Delivery {
    /// The notes it leaves for the person (05.55, 05.56).
    pub fn notes(&self) -> Vec<Note> {
        let list = |ids: &[CapabilityId]| ids.iter().map(CapabilityId::as_str).collect::<Vec<_>>().join(", ");
        let mut notes = Vec::new();
        if !self.as_lines.is_empty() {
            notes.push(Note::new(
                NoteKind::Machine,
                format!(
                    "capabilities given as on-demand lines because their texts did not fit in one prompt: {}",
                    list(&self.as_lines)
                ),
            ));
        }
        for id in &self.left_out {
            notes.push(
                Note::new(NoteKind::Machine, format!("capability {id} was selected but did not fit in one prompt"))
                    .about(NoteSubject::Capability(id.clone())),
            );
        }
        notes
    }
}

/// What `selected` (in pack-id order) gives, with `given_before` the capabilities given earlier in the session.
pub fn deliver(
    selected: &[&ActiveCapability<'_>],
    given_before: &BTreeSet<CapabilityId>,
    budget: DeliveryBudget,
) -> Delivery {
    let mut out = Delivery::default();
    let selected_ids: BTreeSet<&CapabilityId> = selected.iter().map(|c| c.id()).collect();
    let mut inject: Vec<&ActiveCapability<'_>> = Vec::new();
    let mut on_demand: Vec<&ActiveCapability<'_>> = Vec::new();
    for c in selected {
        if given_before.contains(c.id()) {
            continue;
        }
        if c.capability.yields_to.iter().any(|y| selected_ids.contains(y) || given_before.contains(y)) {
            out.yielded.push(c.id().clone());
            continue;
        }
        match c.deliver() {
            Deliver::Inject => inject.push(c),
            Deliver::OnDemand => on_demand.push(c),
        }
    }

    let mut texts: Vec<(&ActiveCapability<'_>, String)> = Vec::new();
    let mut lines: Vec<(&ActiveCapability<'_>, String)> = Vec::new();
    for c in on_demand {
        let mut with = lines.clone();
        with.push((c, on_demand_line(c)));
        if section_len(&with) <= budget.chars {
            lines = with;
        } else {
            out.left_out.push(c.id().clone());
        }
    }
    for c in inject {
        let mut with = texts.clone();
        with.push((c, c.capability.text.trim_end().to_owned()));
        if total_len(&with, &lines) <= budget.chars {
            texts = with;
        } else {
            out.as_lines.push(c.id().clone());
            lines.push((c, on_demand_line(c)));
        }
    }
    let mut dropped = Vec::new();
    while total_len(&texts, &lines) > budget.chars {
        let Some((c, _)) = lines.pop() else { break };
        out.as_lines.retain(|a| a != c.id());
        dropped.push(c.id().clone());
    }
    dropped.reverse();
    out.left_out.extend(dropped);

    let mut parts: Vec<String> = texts.iter().map(|(_, t)| t.clone()).collect();
    if !lines.is_empty() {
        let mut s = ON_DEMAND_HEADING.to_owned();
        for (_, l) in &lines {
            s.push('\n');
            s.push_str(l);
        }
        parts.push(s);
    }
    out.text = parts.join(BLANK_LINE);
    out.given = texts.iter().chain(lines.iter()).map(|(c, _)| c.id().clone()).collect();
    out.texts = texts.into_iter().map(|(_, t)| t).collect();
    out.lines = lines.into_iter().map(|(_, l)| l).collect();
    out
}

fn len(s: &str) -> usize {
    s.chars().count()
}

type Parts<'a, 'c> = [(&'a ActiveCapability<'c>, String)];

fn section_len(lines: &Parts<'_, '_>) -> usize {
    if lines.is_empty() { 0 } else { len(ON_DEMAND_HEADING) + lines.iter().map(|(_, l)| 1 + len(l)).sum::<usize>() }
}

fn body_len(texts: &Parts<'_, '_>) -> usize {
    texts.iter().map(|(_, t)| len(t)).sum::<usize>() + BLANK_LINE.len() * texts.len().saturating_sub(1)
}

fn total_len(texts: &Parts<'_, '_>, lines: &Parts<'_, '_>) -> usize {
    let (b, s) = (body_len(texts), section_len(lines));
    b + s + if b > 0 && s > 0 { BLANK_LINE.len() } else { 0 }
}
