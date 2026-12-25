//! The contract of a `setup-action` (spec 05, a setup action's `run: forge/<name>`). The code proposes;
//! apply writes: every edit it returns becomes a change apply makes (or shows) on the project's files, so the code
//! itself writes nothing.

use std::collections::BTreeMap;

use forge_packs::model::package::PackageOf;
use serde_json::Value;

use crate::action::UnitRequest;
use crate::error::SdkError;
use crate::ports::Ports;

/// What a setup action is called with: what it holds about its unit, and what the action gives (`with`).
#[derive(Debug, Clone, PartialEq)]
pub struct SetupRequest {
    /// What it holds about its unit.
    pub at: UnitRequest,
    /// The version installed in the unit's environment of each of its `dependencies` (03.66, 06.15), by ecosystem; one
    /// that is not installed, or whose ecosystem says nothing of it, is not there.
    pub installed: BTreeMap<String, BTreeMap<String, String>>,
    /// What the action gives (`with`), typed by the extension.
    pub value: Value,
    /// The texts beside `setup.yaml`, by path in its directory: what an action's `create` names (05.85).
    pub templates: BTreeMap<String, String>,
}

impl std::ops::Deref for SetupRequest {
    type Target = UnitRequest;

    fn deref(&self) -> &UnitRequest {
        &self.at
    }
}

impl SetupRequest {
    /// What the action gives, read as `T`.
    pub fn value<T: serde::de::DeserializeOwned>(&self) -> Result<T, SdkError> {
        T::deserialize(&self.value).map_err(|e| SdkError::DataShape { name: "with".to_owned(), message: e.to_string() })
    }

    /// The text of the setup's template `name`.
    pub fn template(&self, name: &str) -> Result<&str, SdkError> {
        let missing =
            || SdkError::DataShape { name: name.to_owned(), message: "the setup has no such template".to_owned() };
        self.templates.get(name).map(String::as_str).ok_or_else(missing)
    }
}

/// One file edit a setup action proposes.
#[derive(Debug, Clone, PartialEq, Eq)]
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

/// A package the action needs: the setup waits until the unit declares it (05.82).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevPackage {
    /// The package.
    pub name: String,
    /// The version requirement in the ecosystem's syntax; empty: any.
    pub version: String,
}

impl From<&PackageOf> for DevPackage {
    fn from(package: &PackageOf) -> DevPackage {
        let version = package.range.as_ref().map(|r| r.as_str().to_owned()).unwrap_or_default();
        DevPackage { name: package.name.clone(), version }
    }
}

/// What a setup action proposes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupResponse {
    /// Nothing to do in this unit: the action is left out of the proposal (05.67).
    NothingToDo,
    /// Edits and the packages they need.
    Proposed {
        /// The file edits, in order.
        edits: Vec<FileEdit>,
        /// The packages the edits need: while the unit lacks one, the setup waits (05.82).
        packages: Vec<DevPackage>,
        /// Why, of each thing the edits add: they join the action's own `why` in the setup's question (05.70).
        whys: Vec<String>,
    },
    /// The action cannot be judged here; the reason is a note.
    Failed(String),
}

/// A `setup-action`'s code.
pub type SetupActionFn = fn(&SetupRequest, &Ports<'_>) -> SetupResponse;
