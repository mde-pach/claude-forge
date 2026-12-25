//! `tools/<tool>.yaml` (spec 06 Formats).

use std::collections::BTreeMap;

use forge_core::version::Version;
use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};

use super::True;
use super::condition::Condition;
use crate::model::support::Operation;
use crate::model::tool_audit::Audit;
use crate::model::tool_config::Config;
use crate::model::tool_diagnostics::Diagnostics;
use crate::model::tool_provision::ProvisionFile;
use crate::model::tool_reader::Reader;
use crate::model::tool_release::{ByRelease, Releases};
use crate::model::tool_serve::Serve;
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
    pub(crate) source: Vec<SourceEntry>,
    /// The tool's package in each ecosystem.
    pub(crate) packages: Option<IndexMap<String, String>>,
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
    pub(crate) read: Option<IndexMap<String, Reader>>,
    pub(crate) diagnostics: Option<Diagnostics>,
    pub(crate) provision: Option<ProvisionFile>,
    pub(crate) serve: Option<Serve>,
    pub(crate) provided: Option<IndexMap<String, crate::model::support::Provided>>,
    /// The dependencies (a language) it needs from a version (06.158).
    pub(crate) needs: Option<Vec<Need>>,
    /// The tool Forge prefers to this one for the same job, and the move to it (05.107).
    pub(crate) preferred: Option<Preferred>,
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

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Need {
    pub(crate) ecosystem: String,
    pub(crate) name: String,
    #[schemars(with = "String")]
    pub(crate) from: Version,
}

/// A field given (even as `null`) is `Some`; absent stays `None` through `#[serde(default)]`.
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum SourceKind {
    Project,
    Pinned,
    Path,
}

/// A bare kind, or a one-key map with the kind's options.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum SourceEntry {
    Bare(SourceKind),
    Project(ProjectEntry),
    Path(PathEntry),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProjectEntry {
    pub(crate) project: ProjectOptions,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProjectOptions {
    pub(crate) declared: Option<True>,
    pub(crate) runtime: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PathEntry {
    pub(crate) path: PathOptions,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PathOptions {
    #[schemars(length(min = 1))]
    pub(crate) path_names: Vec<String>,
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
