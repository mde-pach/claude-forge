//! `policies/<name>.yaml` (spec 04 Formats).

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use super::OneOrMany;
use super::condition::Condition;
use crate::model::guard::{Behaviour, CommandMatcher};
use crate::model::items::{Decider, Decision, Os, Via};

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
    pub(crate) decider: Option<Decider>,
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

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PolicyTests {
    #[serde(rename = "match")]
    pub(crate) match_: Option<Vec<PolicyCase>>,
    pub(crate) no_match: Option<Vec<PolicyCase>>,
}

/// A permission case (`Tool(specifier)`) or a command string; a command run among files; a list of calls.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum PolicyCase {
    Text(String),
    Command(CommandCase),
    Calls(Vec<CallCase>),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CommandCase {
    pub(crate) command: String,
    pub(crate) files: Option<IndexMap<String, String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CallCase {
    pub(crate) tool: Option<String>,
    pub(crate) input: Option<Value>,
    pub(crate) command: Option<String>,
    pub(crate) after: Option<u64>,
}
