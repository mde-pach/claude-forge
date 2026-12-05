//! `capabilities/<name>.yaml` (spec 05 Formats).

use schemars::JsonSchema;
use serde::Deserialize;

use super::condition::Condition;

/// A procedure or tool the agent may use, selected only when the task needs it.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CapabilityFile {
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) description: String,
    /// Statements about the task, read by the selector.
    #[schemars(length(min = 1), inner(regex(pattern = r"^[^\n\t]+$")))]
    pub(crate) relevant: Vec<String>,
    #[schemars(range(min = 0.0, max = 1.0))]
    pub(crate) threshold: Option<f64>,
    pub(crate) deliver: Deliver,
    #[schemars(length(min = 1))]
    pub(crate) text: String,
    pub(crate) when: Option<Condition>,
    pub(crate) needs: Option<Needs>,
    pub(crate) yields_to: Option<Vec<String>>,
    pub(crate) tests: Option<CapabilityTests>,
    pub(crate) replaces: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Deliver {
    Inject,
    OnDemand,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Needs {
    pub(crate) tools: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CapabilityTests {
    pub(crate) selected: Option<Vec<String>>,
    pub(crate) not_selected: Option<Vec<String>>,
}
