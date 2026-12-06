//! The contract of a `setup-action` (spec 05, a setup action `{extension: {name, value}}`). The code proposes;
//! apply writes: every edit it returns becomes a change apply makes (or shows) on the project's files, so the code
//! itself writes nothing.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::action::ToolSlot;
use crate::data::DataSet;
use crate::error::{SdkError, Slot};
use crate::ports::Ports;

/// What a setup action is called with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetupRequest {
    /// The repository, absolute.
    pub root: PathBuf,
    /// The unit, repository-relative (`""`: the root).
    pub unit: String,
    /// The action's `value`, typed by the extension.
    pub value: Value,
    /// The declared roles: name → their files, unit-relative.
    pub roles: BTreeMap<String, Vec<String>>,
    /// The declared facts of the unit.
    pub facts: BTreeMap<String, String>,
    /// The unit's dependencies: name (normalised) → version as written, by ecosystem.
    pub dependencies: BTreeMap<String, BTreeMap<String, String>>,
    /// The declared data.
    pub data: DataSet,
    /// The declared tools.
    pub tools: BTreeMap<String, ToolSlot>,
    /// The code entry's pack's section of `forge.yaml`'s `settings` (07.35); `null` when it has none.
    pub settings: Value,
}

impl SetupRequest {
    /// The unit's directory, absolute.
    pub fn unit_dir(&self) -> PathBuf {
        self.root.join(&self.unit)
    }

    /// The files of the declared role `name`.
    pub fn role(&self, name: &str) -> Result<&[String], SdkError> {
        self.roles
            .get(name)
            .map(Vec::as_slice)
            .ok_or_else(|| SdkError::Undeclared { slot: Slot::Role, name: name.to_owned() })
    }

    /// The pack's settings, read as `T` (a pack without a section in `forge.yaml` reads as `null`).
    pub fn settings<T: serde::de::DeserializeOwned>(&self) -> Result<T, SdkError> {
        T::deserialize(&self.settings)
            .map_err(|e| SdkError::DataShape { name: "settings".to_owned(), message: e.to_string() })
    }

    /// The action's value, read as `T`.
    pub fn value<T: serde::de::DeserializeOwned>(&self) -> Result<T, SdkError> {
        T::deserialize(&self.value)
            .map_err(|e| SdkError::DataShape { name: "value".to_owned(), message: e.to_string() })
    }
}

/// One file edit a setup action proposes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "kebab-case")]
pub enum FileEdit {
    /// The file, unit-relative, gets this content (created when absent).
    Write {
        /// The path.
        path: String,
        /// Its whole new content.
        content: String,
    },
    /// The file, unit-relative, is deleted.
    Delete {
        /// The path.
        path: String,
    },
}

/// A development dependency the action needs, added by the unit's package manager's `add-dev` operation (05.82).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevPackage {
    /// The package.
    pub name: String,
    /// The version requirement in the ecosystem's syntax; empty: any.
    pub version: String,
}

/// What a setup action proposes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SetupResponse {
    /// Nothing to do in this unit: the action is left out of the proposal (05.67).
    NothingToDo,
    /// Edits and development dependencies, and what the proposal says of them (`<what>`, 05.70).
    Proposed {
        /// One line for the question.
        what: String,
        /// The file edits, in order.
        edits: Vec<FileEdit>,
        /// The development dependencies to add.
        packages: Vec<DevPackage>,
    },
    /// The action cannot be judged here; the reason is a note.
    Failed(String),
}

/// A `setup-action`'s code.
pub type SetupActionFn = fn(&SetupRequest, &Ports<'_>) -> SetupResponse;
