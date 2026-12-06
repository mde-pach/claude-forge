//! The domain: what the loader produces from the wire types, once (PLAN §6 rule 1). Every id is validated, every
//! reference between items resolved, every condition compiled for its site, every pattern compiled.

pub mod code;
pub mod command;
pub mod condition;
pub mod ecosystem;
pub mod environment;
pub mod files;
pub mod grep;
pub mod guard;
pub mod items;
pub mod keys;
pub mod project;
pub mod role_config;
pub mod support;
pub mod tool_audit;
pub mod tool_config;
pub mod tool_diagnostics;
pub mod tool_provision;
pub mod tool_reader;
pub mod tool_serve;
pub mod tool_version;
pub mod values;
pub mod workspace;

use std::fmt;

use forge_core::hash::Sha256Hex;
use serde_json::Value;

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

/// How deep an item's owner sits (resolution 93: of two sandbox entries setting one key, the deeper one's wins).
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

/// A section of a pack file whose fields the spec lists and the file's schema checked, kept as its validated
/// JSON for the one consumer that gives it meaning (tool readers, diagnostics, command-line models, option bags).
/// The cross-references it holds are resolved on the typed item that carries it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Section(Value);

impl Section {
    pub(crate) fn new(value: Value) -> Section {
        Section(value)
    }

    /// The part of a file's JSON at `pointer` (absent: null).
    pub(crate) fn at(raw: &Value, pointer: &str) -> Section {
        Section(raw.pointer(pointer).cloned().unwrap_or(Value::Null))
    }

    /// The validated JSON.
    pub fn value(&self) -> &Value {
        &self.0
    }

    /// A field of an object section.
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(key)
    }

    /// Whether the section is absent or empty.
    pub fn is_empty(&self) -> bool {
        match &self.0 {
            Value::Null => true,
            Value::Object(m) => m.is_empty(),
            Value::Array(a) => a.is_empty(),
            _ => false,
        }
    }
}
