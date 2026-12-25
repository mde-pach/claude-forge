//! `tools/<tool>.yaml` (spec 06 Formats).

use std::collections::BTreeMap;

use forge_core::version::Version;
use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};

use super::OneOrMany;
use super::condition::Condition;
use crate::fields::part;
use crate::ids::OpName;
use crate::model::package::Package;
use crate::model::support::{Operation, Source};
use crate::model::tool_audit::ExampleConfig;
use crate::model::tool_config::Config;
use crate::model::tool_pin::{Installer, PinFile};
use crate::model::tool_release::{ByRelease, Releases};
use crate::model::tool_serve::{LanguageServer, Mcp};
use crate::model::tool_version::VersionRead;

/// An external program Forge finds or supplies, drives, reads, audits and may serve. Its id is the file stem.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ToolFile {
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) description: String,
    pub(crate) label: Option<String>,
    /// Where the executable comes from, in order.
    #[schemars(length(min = 1))]
    pub(crate) source: Vec<Source>,
    /// The names its executable can have, the first found being run (in Forge's pin, the first); its id by default.
    #[schemars(length(min = 1))]
    pub(crate) programs: Option<Vec<String>>,
    /// The runtime it runs on (06.21).
    pub(crate) runtime: Option<String>,
    /// The package that provides it: `pypi:ruff`.
    pub(crate) package: Option<Package>,
    pub(crate) substitutes: Option<Vec<Substitute>>,
    pub(crate) version: Option<VersionRead>,
    pub(crate) releases: Option<Releases>,
    pub(crate) operations: Option<IndexMap<String, Operation>>,
    /// The usage error signature; `null`: the tool has none.
    #[serde(default, deserialize_with = "present")]
    pub(crate) usage: Option<Option<Usage>>,
    /// The lines of its output that say why it failed (06.73).
    pub(crate) errors: Option<Errors>,
    pub(crate) env: Option<IndexMap<String, String>>,
    /// The codes each release added, under their name of today.
    #[serde(default)]
    #[schemars(with = "Option<BTreeMap<String, Vec<String>>>")]
    pub(crate) codes: BTreeMap<Version, Vec<String>>,
    /// The codes each release renamed, from the old name to the new.
    #[serde(default)]
    #[schemars(with = "Option<BTreeMap<String, BTreeMap<String, String>>>")]
    pub(crate) renamed: BTreeMap<Version, BTreeMap<String, String>>,
    pub(crate) config: Option<ByRelease<Config>>,
    pub(crate) audit: Option<Audit>,
    pub(crate) pin: Option<PinFile>,
    /// Where the pin is on the agent's PATH, beside the projects that declare the tool: one that uses it itself.
    pub(crate) on_path_when: Option<Condition>,
    pub(crate) installer: Option<Installer>,
    pub(crate) language_server: Option<LanguageServer>,
    pub(crate) mcp: Option<Mcp<Condition>>,
    /// Values its texts name, each asked of another tool: `{import_folders}`.
    pub(crate) values: Option<IndexMap<String, crate::model::support::FromTool>>,
    /// What a project must be on for the tool to work with it: `pypi:python >=3.0.0` (06.158).
    pub(crate) requires: Option<OneOrMany<Package>>,
    /// The tool Forge prefers to this one for the same job, and the move to it (05.107).
    pub(crate) preferred: Option<Preferred>,
}

/// How a rule's tests are tried on the project's tool: the operation run on each, by its name alone or with more about
/// it. One that reads standard input gets a test there; another gets its files, written in the project while the audit
/// runs.
#[derive(Debug, Clone, JsonSchema)]
#[schemars(untagged)]
pub(crate) enum Audit {
    /// The operation.
    #[schemars(with = "String")]
    Op(OpName),
    /// The operation, and more.
    With(Box<AuditWith>),
}

// a name is the one, a mapping the other, each read with its own error
impl<'de> Deserialize<'de> for Audit {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Audit, D::Error> {
        let read = match serde_json::Value::deserialize(d)? {
            op @ serde_json::Value::String(_) => part(&op, "").map(Audit::Op),
            with => part(&with, "").map(|w| Audit::With(Box::new(w))),
        };
        read.map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AuditWith {
    /// The operation run on each test; its `findings` say what it reports.
    #[schemars(with = "String")]
    pub(crate) op: OpName,
    /// Rules are audited in a unit that has one of the tool's config files or depends on its package, and in one where
    /// this holds.
    pub(crate) also_when: Option<Condition>,
    /// The config file that names a test, for a tool whose command line does not.
    pub(crate) example_config: Option<ExampleConfig>,
}

/// The tool Forge prefers, and the move to it.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Preferred {
    pub(crate) tool: String,
    #[schemars(length(min = 1))]
    pub(crate) guide: String,
    #[schemars(length(min = 1))]
    pub(crate) sources: Vec<String>,
}

/// A field given (even as `null`) is `Some`; absent stays `None` through `#[serde(default)]`.
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Substitute {
    pub(crate) tool: String,
    pub(crate) when: Condition,
}

/// How a failure reads: the pattern of the lines that say why.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Errors {
    pub(crate) stream: crate::model::support::Stream,
    pub(crate) lines: Option<crate::model::values::Pattern>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Usage {
    #[schemars(length(min = 1))]
    pub(crate) exit: Vec<i32>,
    pub(crate) pattern: crate::model::values::Pattern,
}
