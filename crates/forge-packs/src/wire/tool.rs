//! `tools/<tool>.yaml` (spec 06 Formats).

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use super::condition::Condition;
use super::{OneOrMany, True};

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
    pub(crate) unset: Option<Vec<String>>,
    pub(crate) codes: Option<Codes>,
    pub(crate) config: Option<Config>,
    pub(crate) audit: Option<Audit>,
    pub(crate) read: Option<IndexMap<String, Reader>>,
    pub(crate) diagnostics: Option<Diagnostics>,
    pub(crate) provision: Option<Provision>,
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

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum VersionFrom {
    Output,
    Manifest,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Uncovered {
    Note,
    Absent,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct VersionRead {
    pub(crate) from: Option<VersionFrom>,
    pub(crate) args: Option<Vec<String>>,
    pub(crate) cached: Option<bool>,
    pub(crate) uncovered: Option<Uncovered>,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum OpFiles {
    None,
    One,
    Many,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum SettledBy {
    Types,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct OperationDecl {
    pub(crate) params: Option<u32>,
    pub(crate) rest: Option<bool>,
    pub(crate) files: Option<OpFiles>,
    pub(crate) stdin: Option<bool>,
    pub(crate) base: Option<bool>,
    pub(crate) settled_by: Option<SettledBy>,
    pub(crate) settle: Option<Settle>,
    /// The tool selects its own files (`files_via: tool`, resolution 68).
    pub(crate) selects_files: Option<True>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Settle {
    pub(crate) files: Vec<String>,
    pub(crate) whole: Vec<String>,
    pub(crate) line: String,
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

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Dialect {
    Toml,
    Json,
    Yaml,
    EslintFlat,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Config {
    pub(crate) locations: Option<Vec<Location>>,
    pub(crate) unprefixed: Option<True>,
    pub(crate) dialect: Option<Dialect>,
    pub(crate) table: Option<String>,
    pub(crate) layering: Option<Layering>,
    pub(crate) base: Option<String>,
    pub(crate) create: Option<String>,
    pub(crate) replaces: Option<IndexMap<String, String>>,
    pub(crate) personal: Option<Personal>,
    pub(crate) off: Option<Off>,
    /// Where a code's options go: a JSON pointer with `{code}` and the groups of the `audit.effective.at` pattern
    /// that places the code (resolution 99).
    pub(crate) options_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Location {
    pub(crate) file: String,
    pub(crate) table: Option<String>,
    pub(crate) section: Option<String>,
    pub(crate) always: Option<True>,
    pub(crate) ends_search: Option<True>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Layering {
    Include(Include),
    OwnedKeys(OwnedKeys),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Include {
    pub(crate) file: String,
    pub(crate) key: Option<String>,
    pub(crate) list: Option<True>,
    pub(crate) dot: Option<True>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct OwnedKeys {
    pub(crate) table: String,
    pub(crate) level: Value,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Personal {
    pub(crate) arg: Option<String>,
    pub(crate) env: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Off {
    pub(crate) form: String,
    #[schemars(length(min = 1))]
    pub(crate) files: Vec<String>,
    pub(crate) path: OneOrMany<String>,
    pub(crate) value: Value,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Audit {
    pub(crate) op: String,
    pub(crate) example: Example,
    pub(crate) report: AuditReport,
    pub(crate) effective: Option<Effective>,
    pub(crate) applies: Applies,
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) unsatisfied: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum Example {
    Given(ExampleGiven),
    Config(ExampleConfigEntry),
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ExampleGiven {
    Stdin,
    File,
    Files,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ExampleConfigEntry {
    pub(crate) config: ExampleConfig,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ExampleConfig {
    pub(crate) file: String,
    pub(crate) text: String,
}

/// The reader of an audit's output: a reader's line and severity groups, with `skips` that name their stream.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AuditReport {
    pub(crate) exit: Option<Exit>,
    pub(crate) format: Option<Format>,
    pub(crate) json: Option<JsonRead>,
    pub(crate) lines: Option<Vec<LinePattern>>,
    pub(crate) unmatched: Option<True>,
    pub(crate) on_file: Option<True>,
    pub(crate) zero_based: Option<True>,
    pub(crate) severity: Option<SeverityMap>,
    pub(crate) skips: Option<Vec<AuditSkip>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AuditSkip {
    pub(crate) on: String,
    pub(crate) pattern: String,
    pub(crate) says: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Effective {
    pub(crate) op: Option<String>,
    pub(crate) text: Option<EffectiveText>,
    pub(crate) at: Option<Vec<CodeAt>>,
    pub(crate) on: Option<Vec<Value>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct EffectiveText {
    pub(crate) after: String,
    pub(crate) until: String,
    pub(crate) code: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CodeAt {
    pub(crate) code: String,
    pub(crate) pointers: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Applies {
    pub(crate) files: Option<Vec<String>>,
    pub(crate) sources: Option<AppliesSources>,
    pub(crate) deps: Option<IndexMap<String, String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AppliesSources {
    pub(crate) files: Vec<String>,
    pub(crate) without: Vec<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ReaderArgs {
    Files,
    Codes,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ReaderFiles {
    Given,
    Scope,
    Change,
    None,
    Top,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ReaderEach {
    Run,
    File,
    Dir,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Format {
    Lines,
    Json,
    Annotations,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum FailsOn {
    Machine,
}

/// A reader: how one operation's output becomes findings.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Reader {
    // inputs
    pub(crate) args: Option<ReaderArgs>,
    pub(crate) files: Option<ReaderFiles>,
    pub(crate) role: Option<String>,
    pub(crate) names: Option<Vec<String>>,
    pub(crate) unformatted: Option<True>,
    pub(crate) when: Option<Condition>,
    pub(crate) all: Option<Vec<String>>,
    // runs
    pub(crate) each: Option<ReaderEach>,
    pub(crate) writes: Option<IndexMap<String, Written>>,
    pub(crate) copies: Option<Copies>,
    pub(crate) base: Option<BaseCopy>,
    pub(crate) report: Option<ReportFile>,
    pub(crate) cannot: Option<Vec<Cannot>>,
    pub(crate) shared: Option<True>,
    pub(crate) first: Option<First>,
    // exit
    pub(crate) exit: Option<Exit>,
    pub(crate) fails: Option<String>,
    pub(crate) fails_on: Option<FailsOn>,
    pub(crate) skips: Option<Vec<Skip>>,
    // lines
    pub(crate) format: Option<Format>,
    pub(crate) json: Option<JsonRead>,
    pub(crate) lines: Option<Vec<LinePattern>>,
    pub(crate) unmatched: Option<True>,
    pub(crate) on_file: Option<True>,
    pub(crate) zero_based: Option<True>,
    // severity
    pub(crate) severity: Option<SeverityMap>,
    pub(crate) keep: Option<String>,
    pub(crate) own_files: Option<True>,
    pub(crate) hint: Option<String>,
    // attribution
    pub(crate) attribute: Option<Attribute>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Written {
    pub(crate) file: String,
    pub(crate) text: Option<String>,
    pub(crate) data: Option<String>,
    pub(crate) blocks: Option<KeptBlocks>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct KeptBlocks {
    pub(crate) files: Vec<String>,
    pub(crate) keep: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Copies {
    pub(crate) neutralise: Option<IndexMap<String, String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct BaseCopy {
    pub(crate) files: Option<Vec<String>>,
    pub(crate) tree: Option<True>,
}

/// `true` (a report file Forge names) or the report file's name.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum ReportFile {
    Named(String),
    Forge(True),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Cannot {
    pub(crate) names: Vec<String>,
    pub(crate) says: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct First {
    pub(crate) op: String,
    pub(crate) says: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Exit {
    pub(crate) ok: Option<Vec<i32>>,
    pub(crate) found: Option<Vec<i32>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Skip {
    pub(crate) pattern: String,
    pub(crate) says: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct JsonRead {
    pub(crate) items: String,
    pub(crate) fields: IndexMap<String, JsonField>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum JsonField {
    Path(String),
    Paths(Vec<String>),
    Spec(FieldSpec),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FieldSpec {
    pub(crate) at: Option<OneOrMany<String>>,
    pub(crate) join: Option<String>,
    pub(crate) except: Option<String>,
    pub(crate) quoted: Option<String>,
    pub(crate) lookup: Option<Lookup>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Lookup {
    pub(crate) list: String,
    pub(crate) by: String,
    pub(crate) is: String,
    pub(crate) take: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct LinePattern {
    pub(crate) on: Option<String>,
    pub(crate) pattern: String,
    pub(crate) says: Option<String>,
    pub(crate) start: Option<True>,
    pub(crate) adds: Option<True>,
    pub(crate) end: Option<True>,
    pub(crate) once: Option<True>,
    pub(crate) sets: Option<IndexMap<String, String>>,
    pub(crate) output: Option<True>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SeverityMap {
    pub(crate) field: Option<String>,
    pub(crate) error: Option<Vec<String>>,
    pub(crate) advice: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum NoBase {
    Advice,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Attribute {
    pub(crate) key: String,
    pub(crate) about: Option<Vec<String>>,
    pub(crate) rerun: Option<True>,
    pub(crate) touched: Option<True>,
    pub(crate) no_base: Option<NoBase>,
    pub(crate) all: Option<True>,
    pub(crate) swap: Option<IndexMap<String, String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Diagnostics {
    pub(crate) lines: Option<Vec<DiagLine>>,
    pub(crate) messages: Option<Vec<MessageForm>>,
    pub(crate) summary: Option<Vec<String>>,
    pub(crate) excerpt: Option<Excerpt>,
    pub(crate) unresolved: Option<Unresolved>,
    pub(crate) fixes: Option<Fixes>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct DiagLine {
    pub(crate) pattern: String,
    pub(crate) message: Option<String>,
    pub(crate) error: Option<True>,
    pub(crate) location: Option<True>,
    pub(crate) header: Option<String>,
    pub(crate) test: Option<True>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct MessageForm {
    pub(crate) heading: String,
    pub(crate) text: String,
    pub(crate) info: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Excerpt {
    pub(crate) summary: Option<Vec<String>>,
    pub(crate) failures: Option<Vec<FailureLine>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FailureLine {
    pub(crate) pattern: String,
    pub(crate) section: Option<True>,
    pub(crate) block: Option<ExcerptBlock>,
    pub(crate) most: Option<u32>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ExcerptBlock {
    pub(crate) until: String,
    pub(crate) skip: Option<String>,
    pub(crate) lines: u32,
    pub(crate) keep: Option<String>,
    pub(crate) frame: Option<String>,
    pub(crate) frame_not: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Unresolved {
    pub(crate) pattern: String,
    pub(crate) ecosystem: String,
    pub(crate) relative: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Fixes {
    pub(crate) start: String,
    pub(crate) file: String,
    pub(crate) code: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Provision {
    pub(crate) version: String,
    pub(crate) release: Option<Release>,
    pub(crate) package: Option<PinPackage>,
    pub(crate) path: Option<Vec<String>>,
    pub(crate) expose: Option<Expose>,
    pub(crate) installs: Option<Installs>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Release {
    #[schemars(regex(pattern = r"^https://.*/$"))]
    pub(crate) url: String,
    pub(crate) files: Option<Vec<String>>,
    #[schemars(extend("minProperties" = 1))]
    pub(crate) assets: IndexMap<String, Asset>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Asset {
    pub(crate) file: String,
    #[schemars(regex(pattern = r"^[0-9a-f]{64}$"))]
    pub(crate) sha256: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct PinPackage {
    pub(crate) from: String,
    pub(crate) name: String,
    pub(crate) binary: Option<String>,
    pub(crate) sha256: Option<IndexMap<String, String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Expose {
    pub(crate) when: Condition,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Installs {
    pub(crate) ecosystem: String,
    pub(crate) args: Vec<String>,
    pub(crate) env: Option<IndexMap<String, String>>,
    pub(crate) unset: Option<Vec<String>>,
    pub(crate) manifest: Option<InstallManifest>,
    pub(crate) bin: String,
    pub(crate) launch: Option<Vec<String>>,
    pub(crate) runtime: Option<InstallRuntime>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct InstallManifest {
    pub(crate) file: String,
    pub(crate) text: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct InstallRuntime {
    pub(crate) name: String,
    pub(crate) version: String,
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

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Protocol {
    Lsp,
    Tsserver,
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
    pub(crate) protocol: Protocol,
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
