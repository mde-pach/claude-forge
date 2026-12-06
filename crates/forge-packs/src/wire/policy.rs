//! `policies/<name>.yaml` (spec 04 Formats).

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use super::OneOrMany;
use super::condition::Condition;
use crate::model::guard::{Behaviour, CommandMatcher};
use crate::model::items::{Decision, Os, PolicyTests, Via};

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
pub(crate) struct Permission {
    pub(crate) decision: Decision,
    /// A Claude Code permission rule: `Tool` or `Tool(specifier)`.
    #[schemars(regex(pattern = r"^[A-Za-z][A-Za-z0-9_*-]*(\(.+\))?$"))]
    pub(crate) rule: String,
    pub(crate) via: Option<Via>,
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) reason: Option<String>,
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
    /// A dotted key under Claude Code's `sandbox` settings.
    #[schemars(regex(pattern = r"^[A-Za-z][A-Za-z0-9]*(\.[A-Za-z][A-Za-z0-9]*)*$"))]
    pub(crate) key: String,
    pub(crate) value: Value,
    pub(crate) os: Option<Os>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct OsNote {
    pub(crate) os: Os,
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) says: String,
}
