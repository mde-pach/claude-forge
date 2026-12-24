//! The project's inputs (spec 07): `forge.yaml` and `.forge/personal/forge.yaml`, as the loader reads them against
//! a [`Catalog`](crate::Catalog).
//!
//! A shape error (unknown key, wrong shape, invalid id, settings outside their pack's shape) refuses the file
//! (07.3, 07.20, 07.35). An id that is valid but names nothing loaded is not a shape error: it becomes a
//! [`ConfigNote`] and the entry is dropped (07.13).

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::ids::{Decidable, PackId, RoleName, RuleId};
use crate::model::values::Globs;

/// Who an item binds (spec 07): `project`, `personal`, or `{off: <reason>}`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum Decision {
    /// Everyone.
    Project,
    /// Each person who takes it.
    Personal,
    /// Nobody, with the reason.
    Off(String),
}

/// What a person's own file says of an item (07.20): `personal` or `{off: <reason>}`, as `forge.yaml` writes them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum PersonalDecision {
    /// The person takes it.
    Personal,
    /// The person leaves it out of a pack they take, with the reason.
    Off(String),
}

/// One `accept` entry.
#[derive(Debug, Clone)]
pub struct Accept {
    /// The rule.
    pub rule: RuleId,
    /// Findings in files matching the glob; absent: any file.
    pub file: Option<Globs>,
    /// Findings with this message; absent: any message. `file`, `text` or both are given (07.29).
    pub text: Option<String>,
    /// Why.
    pub reason: String,
}

/// A change to a role's patterns (07.34).
#[derive(Debug, Clone)]
pub enum RoleChange {
    /// Adds patterns.
    Add(Globs),
    /// Replaces them.
    Set(Globs),
}

/// A valid id that names nothing loaded (07.13): reported, and the entry read as absent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigNote {
    /// The JSON pointer of the entry.
    pub pointer: String,
    /// What is wrong.
    pub message: String,
}

/// `forge.yaml`, read and checked against the catalog.
#[derive(Debug, Clone, Default)]
pub struct ProjectConfig {
    /// Packs activated everywhere (07.6).
    pub add: BTreeSet<PackId>,
    /// Packs deactivated everywhere (07.7).
    pub remove: BTreeSet<PackId>,
    /// Decisions by pack or item id.
    pub decisions: BTreeMap<Decidable, Decision>,
    /// Accepted findings.
    pub accept: Vec<Accept>,
    /// Role changes.
    pub roles: BTreeMap<RoleName, RoleChange>,
    /// Pack settings, each valid against its pack's shape.
    pub settings: BTreeMap<PackId, Value>,
    /// Entries dropped because their id names nothing loaded.
    pub notes: Vec<ConfigNote>,
}

/// `.forge/personal/forge.yaml`: the items this person takes, and those left out of a pack taken.
#[derive(Debug, Clone, Default)]
pub struct PersonalConfig {
    /// What it says of each pack and item it names.
    pub decisions: BTreeMap<Decidable, PersonalDecision>,
    /// Entries dropped because their id names nothing loaded.
    pub notes: Vec<ConfigNote>,
}
