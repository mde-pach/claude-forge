//! The engine deciders (spec 04.111–04.115): pure functions of the parsed line, the command models and what the
//! caller's [`Surroundings`](crate::Surroundings) answer.

mod discard;
mod ephemeral;
mod package;

use forge_packs::ids::FactName;
use forge_packs::model::code::Builtin;
use forge_packs::model::items::{DeciderRef, Decision};

use crate::context::Context;
use crate::line::{Line, SimpleCommand};
use crate::model::CommandModels;

pub use package::Install;
pub(crate) use package::list;

/// What a decider found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    /// A reason of its own, replacing the entry's (`package-manager`: the manager's, 04.114).
    pub(crate) reason: Option<String>,
    /// What it found here: the reason's ` Here: …` (04.91); `None` when it found the command with nothing to add.
    pub(crate) detail: Option<String>,
}

impl Found {
    fn detail(detail: String) -> Found {
        Found { reason: None, detail: Some(detail) }
    }
}

/// What a decider reads besides the line.
pub(crate) struct Inputs<'a> {
    pub(crate) line: &'a Line,
    /// The simple commands it judges: the ones the guard's `command` matched, or every one (04.109).
    pub(crate) commands: &'a [&'a SimpleCommand],
    pub(crate) models: &'a CommandModels,
    pub(crate) ctx: &'a Context<'a>,
}

/// A decider: what it found in `inputs`, given the fact its guard names.
type Decide = fn(&Inputs<'_>, Option<&FactName>) -> Option<Found>;

/// The deciders, each with its declaration (04.111–04.115): the one list the registry and the guard read.
const DECIDERS: [(&str, Builtin, Decide); 4] = [
    ("ephemeral-exec", Builtin::Decider { decision: Decision::Ask, reads_fact: false }, |i, _| {
        ephemeral::decide(i).map(Found::detail)
    }),
    ("package-add", Builtin::Decider { decision: Decision::Ask, reads_fact: false }, |i, _| {
        package::package_add(i).map(Found::detail)
    }),
    ("package-manager", Builtin::Decider { decision: Decision::Deny, reads_fact: true }, |i, fact| {
        package::package_manager(i, fact?).map(|(reason, detail)| Found { reason: Some(reason), detail: Some(detail) })
    }),
    ("pre-turn-changes", Builtin::Decider { decision: Decision::Deny, reads_fact: false }, |i, _| {
        discard::decide(i).map(|detail| Found { reason: None, detail })
    }),
];

/// The deciders' declarations, for the composition root to register with the pack code (04.111).
pub fn builtins() -> impl Iterator<Item = (&'static str, Builtin)> {
    DECIDERS.iter().map(|(name, builtin, _)| (*name, *builtin))
}

/// Runs the decider a guard names (with the fact it names) on `inputs`; `None` also when this Forge has no such
/// decider (a catalog loaded with another registry).
pub(crate) fn run(decider: &DeciderRef, inputs: &Inputs<'_>) -> Option<Found> {
    let (_, _, decide) = DECIDERS.iter().find(|(name, _, _)| *name == decider.decider.as_str())?;
    decide(inputs, decider.fact.as_ref())
}

/// Every install a line runs, at every command position (spec 04.40, 04.113): what a rule reading install
/// commands (`installs`) needs.
pub fn installs<'a>(line: &'a Line, models: &'a CommandModels, ctx: &'a Context<'a>) -> Vec<Install<'a>> {
    package::installs(&line.commands, models, ctx).collect()
}
