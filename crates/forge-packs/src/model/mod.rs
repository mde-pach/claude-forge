//! The domain: what the loader produces from the wire types, once (ARCHITECTURE.md design rule 1). Every id is validated, every
//! reference between items resolved, every condition compiled for its site, every pattern compiled.

pub mod ast;
pub mod code;
pub mod command;
pub mod command_pattern;
pub mod condition;
pub mod data;
pub mod ecosystem;
pub mod environment;
pub mod file_set;
pub mod file_test;
pub mod files;
pub mod grep;
pub mod guard;
mod holes;
pub mod items;
pub mod norms_file;
pub mod package;
pub mod package_read;
pub mod permission;
pub mod project;
pub mod reading;
pub mod reference;
pub mod role_config;
pub mod settings;
pub mod setup;
pub mod shell;
pub mod steps;
pub mod support;
pub mod tool_audit;
pub mod tool_config;
pub mod tool_findings;
pub mod tool_ops;
pub mod tool_pin;
pub mod tool_release;
pub mod tool_serve;
pub mod tool_version;
pub mod value_at;
pub mod values;

use std::fmt;

use forge_core::hash::Sha256Hex;

use crate::ids::PackId;
use crate::issues::FileRef;

/// Who owns an item: a pack (bundled or project), or the project layer (`.forge/<kind>/<name>.yaml`, spec 02).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Owner {
    /// The pack whose directory holds the item.
    Pack(PackId),
    /// The project layer: the item is always active (no pack condition gates it).
    Project,
}

impl Owner {
    /// The owning pack; `None` for a project-layer item.
    pub fn pack(&self) -> Option<&PackId> {
        match self {
            Owner::Pack(p) => Some(p),
            Owner::Project => None,
        }
    }

    /// How deep it sits: a pack by its id's segments, the project layer below every pack.
    pub fn depth(&self) -> Depth {
        match self {
            Owner::Pack(p) => Depth::Pack(p.segments().count()),
            Owner::Project => Depth::Project,
        }
    }
}

/// How deep an item's owner sits (of two sandbox entries setting one key, the deeper one's wins).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Depth {
    /// A pack, by the number of segments of its id.
    Pack(usize),
    /// The project layer: deeper than every pack.
    Project,
}

impl fmt::Display for Owner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Owner::Pack(p) => write!(f, "{p}"),
            Owner::Project => f.write_str("the project"),
        }
    }
}

/// Where an item was read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provenance {
    /// The file that defines it (after overrides: the winning file).
    pub file: FileRef,
    /// Who owns it.
    pub owner: Owner,
    /// The bundled file a project-layer file of the same id replaced whole (02.24); `None` when nothing was
    /// replaced.
    pub overrides: Option<FileRef>,
    /// The SHA-256 of the defining file's bytes (cache keys, `forge pack validate --json`).
    pub hash: Sha256Hex,
}
