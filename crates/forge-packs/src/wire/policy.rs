//! `policies/<name>.yaml` (spec 04 Formats).

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use super::OneOrMany;
use super::condition::Condition;
use crate::model::guard::{Behaviour, CommandMatcher};
use crate::model::items::{Decision, Os, OsNote, Permission, PolicyTests};

/// A policy: permissions, command guards, sandbox entries, or a behaviour. Its id is `<pack id>/<file stem>`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PolicyFile {
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) description: String,
    pub(crate) when: Option<Condition>,
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) review: Option<String>,
    pub(crate) permissions: Option<Vec<Permission>>,
    pub(crate) guards: Option<Vec<Guard>>,
    pub(crate) sandbox: Option<Vec<SandboxEntry>>,
    pub(crate) behaviour: Option<Behaviour>,
    pub(crate) os_notes: Option<Vec<OsNote>>,
    pub(crate) tests: Option<PolicyTests>,
    pub(crate) replaces: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Guard {
    pub(crate) decision: Decision,
    pub(crate) command: Option<OneOrMany<CommandMatcher>>,
    #[schemars(regex(pattern = r"^[a-z][a-z0-9-]*$"))]
    pub(crate) decider: Option<String>,
    pub(crate) fact: Option<String>,
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SandboxEntry {
    /// A key path under Claude Code's `sandbox` settings.
    #[schemars(with = "String", regex(pattern = r"^[A-Za-z][A-Za-z0-9]*(\.[A-Za-z][A-Za-z0-9]*)*$"))]
    pub(crate) key: forge_core::keypath::Segments,
    pub(crate) value: Value,
    pub(crate) os: Option<Os>,
}
