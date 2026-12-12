//! `pack.yaml` (spec 02 Formats; norms: spec 05 Formats).

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use super::condition::Condition;
use crate::model::code::{CodeKind, FormShape, RunsAt};

/// A pack: a named bundle of knowledge about one technology. Its id is its directory path.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PackFile {
    /// One line: what the pack knows.
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) description: String,
    /// The pack's own condition, at plan time; absent: always holds.
    pub(crate) when: Option<Condition>,
    /// Text the agent reads while the pack is active.
    pub(crate) norms: Option<Vec<Norm>>,
    /// The pack extensions bound to this pack (bundled packs only).
    pub(crate) code: Option<Vec<CodeEntry>>,
    /// The shape of the pack's section of forge.yaml's `settings`.
    pub(crate) settings: Option<Value>,
    /// Tool diagnostics the pack switches off where it is active.
    pub(crate) tool_off: Option<Vec<ToolOff>>,
    /// Moves to what Forge prefers that no tool file holds (a library's releases, a package manager) (05.107).
    pub(crate) migrations: Option<Vec<Migration>>,
}

/// A move to what Forge prefers, where its `when` holds (05.107).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Migration {
    /// Its name: the capability `<pack>/migrate-<name>` holds the guide.
    #[schemars(regex(pattern = r"^[a-z0-9]+(-[a-z0-9]+)*$"))]
    pub(crate) name: String,
    /// What the project uses (`pydantic 1`, `poetry`).
    #[schemars(length(min = 1))]
    pub(crate) from: String,
    /// What Forge prefers (`pydantic 2`, `uv`).
    #[schemars(length(min = 1))]
    pub(crate) to: String,
    /// Where the project is on `from`, at plan time.
    pub(crate) when: Condition,
    #[schemars(length(min = 1))]
    pub(crate) guide: String,
    #[schemars(length(min = 1))]
    pub(crate) sources: Vec<String>,
}

/// What is true in a project where the pack is active.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Norm {
    #[schemars(length(min = 1))]
    pub(crate) text: String,
    pub(crate) when: Option<Condition>,
    /// The tools it is about: outside their tool files' span it does not hold (06.158).
    pub(crate) tools: Option<Vec<String>>,
}

/// A pack extension bound to the pack.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CodeEntry {
    pub(crate) kind: CodeKind,
    #[schemars(regex(pattern = r"^[a-z][a-z0-9-]*$"))]
    pub(crate) name: String,
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) description: String,
    pub(crate) data: Option<Vec<String>>,
    pub(crate) roles: Option<Vec<String>>,
    pub(crate) tools: Option<Vec<String>>,
    /// `form` only.
    pub(crate) shape: Option<FormShape>,
    /// `check` only.
    #[schemars(length(min = 1))]
    pub(crate) runs: Option<Vec<RunsAt>>,
}

/// A tool diagnostic switched off where the pack is active.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ToolOff {
    pub(crate) tool: String,
    #[schemars(length(min = 1))]
    pub(crate) code: String,
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) reason: String,
}
