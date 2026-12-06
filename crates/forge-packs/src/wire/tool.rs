//! `tools/<tool>.yaml` (spec 06 Formats).

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use super::True;
use super::condition::Condition;
use crate::model::tool_audit::Audit;
use crate::model::tool_config::Config;
use crate::model::tool_diagnostics::Diagnostics;
use crate::model::tool_provision::ProvisionFile;
use crate::model::tool_reader::Reader;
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

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("minProperties" = 1))]
pub(crate) struct Serve {
    pub(crate) types: Option<TypesServe>,
    pub(crate) lsp: Option<LspServe>,
    pub(crate) mcp: Option<McpServe>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TypesServe {
    /// The `type-service` code entry serving it.
    pub(crate) code: String,
    pub(crate) language: String,
    pub(crate) label: String,
    pub(crate) preload: Option<True>,
    pub(crate) watch: Option<Vec<String>>,
    pub(crate) package: Option<TypesPackage>,
    pub(crate) runtimes: Option<Vec<String>>,
    #[schemars(length(min = 1))]
    pub(crate) servers: Vec<TypesServer>,
    pub(crate) tests: Option<TypesTests>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TypesPackage {
    pub(crate) ecosystem: String,
    pub(crate) name: String,
    pub(crate) missing: String,
    pub(crate) absent: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Majors {
    pub(crate) min: Option<u64>,
    pub(crate) max: Option<u64>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TypesServer {
    pub(crate) name: String,
    pub(crate) version: Option<Majors>,
    #[schemars(length(min = 1))]
    pub(crate) run: Vec<Candidate>,
    pub(crate) missing: Option<String>,
    pub(crate) args: Option<Vec<String>>,
    /// The protocol, for a `type-service` code that speaks several; absent: the code's own default.
    pub(crate) protocol: Option<String>,
    pub(crate) languages: Option<IndexMap<String, String>>,
    pub(crate) capabilities: Option<Value>,
    pub(crate) configuration: Option<IndexMap<String, Value>>,
    pub(crate) configure: Option<Value>,
    pub(crate) deprecated: Option<Vec<i64>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TypesTests {
    pub(crate) files: IndexMap<String, Value>,
    pub(crate) requirement: Option<String>,
    pub(crate) defaults: Option<IndexMap<String, String>>,
    pub(crate) types: Option<String>,
}

/// One way to obtain a file or command a server needs.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum Candidate {
    Tool(ToolCandidate),
    Project(ProjectCandidate),
    Native(NativeCandidate),
    Script(ScriptCandidate),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ToolCandidate {
    pub(crate) tool: String,
    pub(crate) file: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProjectCandidate {
    pub(crate) project: String,
    pub(crate) version: Option<PackageVersion>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PackageVersion {
    pub(crate) ecosystem: String,
    pub(crate) package: String,
    pub(crate) min: Option<u64>,
    pub(crate) max: Option<u64>,
    pub(crate) absent: Option<True>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct NativeCandidate {
    pub(crate) native: String,
    pub(crate) platforms: Option<Names>,
    pub(crate) arches: Option<Names>,
}

/// Platform or architecture names: as Forge names them, or mapped to the release's names.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum Names {
    List(Vec<String>),
    Map(IndexMap<String, String>),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ScriptCandidate {
    pub(crate) script: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct LspServe {
    #[schemars(length(min = 1))]
    pub(crate) languages: Vec<String>,
    pub(crate) server: Option<String>,
    pub(crate) run: Option<Vec<String>>,
    pub(crate) init: Option<Value>,
    pub(crate) paths: Option<IndexMap<String, LspPath>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct LspPath {
    #[schemars(length(min = 1))]
    pub(crate) candidates: Vec<Candidate>,
    pub(crate) missing: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct McpServe {
    pub(crate) server: String,
    pub(crate) label: String,
    pub(crate) languages: Option<Vec<McpLanguage>>,
    pub(crate) files: Option<IndexMap<String, String>>,
    pub(crate) start: McpStart,
    pub(crate) home: Option<McpHome>,
    pub(crate) index: Option<Vec<String>>,
    pub(crate) probe: Option<String>,
    pub(crate) paths: Option<Vec<String>>,
    pub(crate) tools: Option<McpTools>,
    pub(crate) edits: Option<IndexMap<String, Value>>,
    pub(crate) conflicts: Option<McpConflicts>,
    /// The server's runtime-state directories in the repository (10.33).
    pub(crate) runtime: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct McpLanguage {
    pub(crate) id: String,
    pub(crate) pack: Option<String>,
    pub(crate) files: Option<Vec<String>>,
    pub(crate) exts: Vec<String>,
    pub(crate) version: Option<PackageVersion>,
    pub(crate) provider: Provider,
}

/// `{forge: [tool]}` (Forge provides the language server) or `server` (the MCP server's own).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum Provider {
    Forge(ForgeProvider),
    Server(ServerProvider),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ForgeProvider {
    pub(crate) forge: Vec<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ServerProvider {
    Server,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct McpStart {
    pub(crate) args: Vec<String>,
    pub(crate) project: Option<Vec<String>>,
    pub(crate) from_cwd: Option<Vec<String>>,
    pub(crate) without_forge: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct McpHome {
    pub(crate) variable: String,
    pub(crate) settings: Option<McpSettings>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct McpSettings {
    pub(crate) file: String,
    pub(crate) key: String,
    pub(crate) entry: IndexMap<String, Value>,
    pub(crate) required: Option<IndexMap<String, Value>>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum OtherTools {
    MultiEdit,
    Read,
    Own,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct McpTools {
    pub(crate) read: Option<Vec<String>>,
    pub(crate) edit: Option<Vec<String>>,
    pub(crate) own: Option<Vec<String>>,
    pub(crate) refused: Option<Vec<Refused>>,
    pub(crate) other: Option<OtherTools>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Refused {
    pub(crate) tools: Vec<String>,
    pub(crate) says: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct McpConflicts {
    pub(crate) plugins: Vec<String>,
}
