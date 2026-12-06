//! What every use case is given: the World and the registries, built once by the composition root (forge-cli),
//! and the ports it speaks through.

use std::path::Path;

use forge_core::output::Note;
use forge_core::world::World;
use forge_sdk::{Built, Grammars, Registry};

use crate::port::{Out, Prompt, RecordedNotes};

/// The World, the registries and the ports of one command.
#[derive(Clone, Copy)]
pub struct Context<'a> {
    /// Every port to the outside world, built once.
    pub world: &'a World,
    /// The pack code compiled into this Forge.
    pub registry: &'a Registry,
    /// The grammars this Forge parses sources with.
    pub grammars: &'a dyn Grammars,
    /// stdout and stderr.
    pub out: &'a dyn Out,
    /// The person at the terminal.
    pub prompt: &'a dyn Prompt,
    /// The notes hooks recorded.
    pub notes: &'a dyn RecordedNotes,
    /// The version launcher's note, when it ran this Forge instead of the pinned one (12.26–12.29): a report
    /// command shows it in its report (11.8); the composition root prints it for the others.
    pub launcher: Option<&'a Note>,
    /// This Forge's executable: what starts `forge serve …` and what `forge self update` replaces.
    pub exe: &'a Path,
}

impl<'a> Context<'a> {
    /// The loader's inventory: the registry's code and the grammars.
    pub fn inventory(&self) -> Built<'a> {
        Built {
            registry: self.registry,
            grammars: self.grammars,
        }
    }
}

impl std::fmt::Debug for Context<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Context")
            .field("exe", &self.exe)
            .finish_non_exhaustive()
    }
}
