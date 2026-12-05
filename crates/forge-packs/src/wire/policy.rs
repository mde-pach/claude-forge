//! `policies/<name>.yaml` (spec 04 Formats).

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use super::condition::Condition;
use super::{OneOrMany, True};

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

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Decision {
    Deny,
    Ask,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Via {
    Settings,
    Hook,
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

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Decider {
    EphemeralExec,
    PackageAdd,
    PackageManager,
    PreTurnChanges,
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

/// A simple command, by its structure; every field given must hold at one command position.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CommandMatcher {
    pub(crate) name: Option<OneOrMany<String>>,
    pub(crate) sub: Option<Vec<String>>,
    pub(crate) args_any: Option<Vec<String>>,
    pub(crate) last_arg: Option<String>,
    pub(crate) flags_any: Option<Vec<String>>,
    pub(crate) flags_all: Option<Vec<String>>,
    pub(crate) flags_none: Option<Vec<String>>,
    pub(crate) value_flags: Option<Vec<String>>,
    pub(crate) arg_regex: Option<String>,
    pub(crate) stdin: Option<True>,
    pub(crate) words: Option<String>,
    pub(crate) option_values: Option<IndexMap<String, String>>,
    pub(crate) env_any: Option<Vec<String>>,
    pub(crate) wrapped_by: Option<Vec<String>>,
    pub(crate) pipe_to: Option<Vec<String>>,
    pub(crate) pipe_runs_stdin: Option<True>,
    pub(crate) redirect_to: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Os {
    Macos,
    Linux,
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
pub(crate) struct Behaviour {
    pub(crate) count: Option<Vec<CountKind>>,
    #[schemars(range(min = 1))]
    pub(crate) total: Option<u32>,
    pub(crate) reset: Option<Vec<CallMatcher>>,
    #[schemars(range(min = 1))]
    pub(crate) gap: Option<u64>,
    pub(crate) decision: Decision,
    pub(crate) decides: Option<Vec<CallMatcher>>,
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) reason: Option<String>,
    pub(crate) quiet: Option<Quiet>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CountKind {
    #[schemars(regex(pattern = r"^[a-z][a-z0-9-]*$"))]
    pub(crate) kind: String,
    #[schemars(range(min = 1))]
    pub(crate) limit: Option<u32>,
    #[schemars(length(min = 1))]
    pub(crate) calls: Vec<CallMatcher>,
}

/// `{tool}` or `{command}`, with optional `files`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CallMatcher {
    pub(crate) tool: Option<String>,
    pub(crate) command: Option<CommandMatcher>,
    pub(crate) files: Option<Vec<String>>,
}

/// Seconds, or `session`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum Quiet {
    Seconds(u64),
    Session(QuietSession),
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum QuietSession {
    Session,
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
