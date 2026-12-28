//! `policies/<name>.yaml` (spec 04 Formats).

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use super::condition::Condition;
use crate::model::guard::Judges;
use crate::model::items::PolicyTests;

/// A policy: calls refused or asked about, sandbox settings. Its id is `<pack id>/<file stem>`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub(crate) struct PolicyFile {
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    pub(crate) judges: Judges,
    /// Where the policy is active; left out, wherever its pack is.
    pub(crate) when: Option<Condition>,
    /// Settings of Claude Code's sandbox, by key: `filesystem.denyRead`.
    #[schemars(extend("minProperties" = 1))]
    pub(crate) sandbox: Option<IndexMap<String, Value>>,
    pub(crate) tests: Option<PolicyTests>,
    /// The policies of other packs this one stands for.
    pub(crate) replaces: Option<Vec<String>>,
}
