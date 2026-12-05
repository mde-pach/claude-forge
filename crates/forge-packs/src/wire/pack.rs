//! `pack.yaml` (spec 02 Formats; norms: spec 05 Formats).

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use super::condition::Condition;

/// A pack: a named bundle of knowledge about one technology. Its id is its directory path.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PackFile {
    /// One line: what the pack knows.
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) description: String,
    /// `project` (default) or `user`; a root pack's only.
    pub(crate) level: Option<Level>,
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
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Level {
    Project,
    User,
}

/// What is true in a project where the pack is active.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Norm {
    #[schemars(length(min = 1))]
    pub(crate) text: String,
    pub(crate) when: Option<Condition>,
}

/// The code kinds (spec 02 Formats, "Code kinds").
#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum CodeKind {
    Check,
    Form,
    LockReader,
    Names,
    Modules,
    Prepare,
    TypeService,
    SetupAction,
    SandboxValue,
    WriteDeps,
}

/// What a manifest entry read by a `form` looks like.
#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum FormShape {
    List,
    Table,
    Text,
    Pin,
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
