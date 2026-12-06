//! `tools/<tool>.yaml` (spec 06 Formats).

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};

use super::True;
use super::condition::Condition;
use crate::model::tool_audit::Audit;
use crate::model::tool_config::Config;
use crate::model::tool_diagnostics::Diagnostics;
use crate::model::tool_provision::ProvisionFile;
use crate::model::tool_reader::Reader;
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
    pub(crate) versions: Option<Versions>,
    pub(crate) operations: Option<IndexMap<String, OperationDecl>>,
    /// The usage error signature; `null`: the tool has none.
    #[serde(default, deserialize_with = "present")]
    pub(crate) usage: Option<Option<Usage>>,
    pub(crate) direct: Option<Direct>,
    pub(crate) env: Option<IndexMap<String, String>>,
    pub(crate) codes: Option<Codes>,
    pub(crate) config: Option<Config>,
    pub(crate) audit: Option<Audit>,
    pub(crate) read: Option<IndexMap<String, Reader>>,
    pub(crate) diagnostics: Option<Diagnostics>,
    pub(crate) provision: Option<ProvisionFile>,
    pub(crate) serve: Option<Serve>,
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
    pub(crate) configured: Option<True>,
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
    pub(crate) when: Option<Condition>,
    pub(crate) when_unavailable: Option<True>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Versions {
    pub(crate) verified: String,
    #[schemars(length(min = 1))]
    pub(crate) ranges: Vec<Range>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Range {
    pub(crate) from: String,
    pub(crate) to: Option<String>,
    /// The changelog or release notes for this boundary.
    #[schemars(length(min = 1))]
    pub(crate) source: String,
    /// Each declared operation's template on this range: words, or `null` when the range cannot do it.
    pub(crate) ops: IndexMap<String, Option<Vec<String>>>,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct OperationDecl {
    pub(crate) params: Option<u32>,
    pub(crate) rest: Option<bool>,
    pub(crate) files: Option<crate::model::support::OpFiles>,
    pub(crate) stdin: Option<bool>,
    pub(crate) base: Option<bool>,
    /// It formats bytes: reads them on standard input, prints them formatted, `{file}` naming their path (06.148).
    pub(crate) formats: Option<True>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Usage {
    #[schemars(length(min = 1))]
    pub(crate) exit: Vec<i32>,
    pub(crate) pattern: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Direct {
    #[schemars(length(min = 1))]
    pub(crate) subcommands: Vec<String>,
}

/// `list`, `renames`, and one `{since}` per code.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub(crate) struct Codes {
    pub(crate) list: Option<String>,
    pub(crate) renames: Option<Vec<Rename>>,
    #[serde(flatten)]
    pub(crate) since: IndexMap<String, CodeSince>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CodeSince {
    pub(crate) since: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rename {
    pub(crate) code: String,
    pub(crate) since: String,
    #[schemars(length(min = 1))]
    pub(crate) earlier: Vec<String>,
}
