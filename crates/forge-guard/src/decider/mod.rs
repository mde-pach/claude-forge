//! The engine deciders (spec 04.111–04.115): pure functions of the parsed line, the command models and what the
//! caller's [`Surroundings`](crate::Surroundings) answer.

mod discard;
mod ephemeral;
mod package;

use forge_packs::ids::FactName;
use forge_packs::model::items::Decider;

use crate::context::Context;
use crate::line::{Line, SimpleCommand};
use crate::model::CommandModels;

pub use package::Install;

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
        Found {
            reason: None,
            detail: Some(detail),
        }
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

/// Runs `decider` (with the fact its guard names) on `inputs`.
pub(crate) fn run(decider: Decider, fact: Option<&FactName>, inputs: &Inputs<'_>) -> Option<Found> {
    match decider {
        Decider::EphemeralExec => ephemeral::decide(inputs).map(Found::detail),
        Decider::PackageAdd => package::package_add(inputs).map(Found::detail),
        Decider::PackageManager => {
            package::package_manager(inputs, fact?).map(|(reason, detail)| Found {
                reason: Some(reason),
                detail: Some(detail),
            })
        }
        Decider::PreTurnChanges => discard::decide(inputs).map(|detail| Found {
            reason: None,
            detail,
        }),
    }
}

/// Every install a line runs, at every command position (spec 04.40, 04.113): what a rule reading install
/// commands (`installs`) needs.
pub fn installs<'a>(
    line: &'a Line,
    models: &'a CommandModels,
    ctx: &'a Context<'a>,
) -> Vec<Install<'a>> {
    line.commands
        .iter()
        .flat_map(|c| {
            c.positions
                .iter()
                .filter_map(move |&p| package::install_at(models, c, p, ctx))
        })
        .collect()
}
