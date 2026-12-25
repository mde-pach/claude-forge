//! `policies/<name>.yaml` (spec 04 Formats).

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use super::condition::Condition;
use crate::model::guard::Judges;
use crate::model::items::{Notes, Os, PolicyTests};

/// A policy: calls refused or asked about, sandbox entries. Its id is `<pack id>/<file stem>`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub(crate) struct PolicyFile {
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    pub(crate) judges: Judges,
    /// Where the policy is active; left out, wherever its pack is.
    pub(crate) when: Option<Condition>,
    /// Settings of Claude Code's sandbox.
    pub(crate) sandbox: Option<Vec<SandboxEntry>>,
    /// What `forge apply` and `forge status` say on one operating system.
    pub(crate) note: Option<Notes>,
    pub(crate) tests: Option<PolicyTests>,
    /// The policies of other packs this one stands for.
    pub(crate) replaces: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SandboxEntry {
    /// A key path under Claude Code's `sandbox` settings.
    #[schemars(with = "String", regex(pattern = r"^[A-Za-z][A-Za-z0-9]*(\.[A-Za-z][A-Za-z0-9]*)*$"))]
    pub(crate) key: forge_core::keypath::Segments,
    /// Its value.
    pub(crate) value: Value,
    /// The operating system it is set on; left out, every one.
    pub(crate) os: Option<Os>,
}
