//! `rules/<name>.yaml` (spec 04 Formats).

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value};

use super::condition::Condition;
use super::{OneOrMany, True};

/// A rule: a convention the project holds, with the enforcements that check it. Its id is `<pack id>/<file stem>`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RuleFile {
    /// One line: what the agent reads with each finding that has no message of its own.
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) description: String,
    /// The files the rule judges.
    pub(crate) scope: Option<Scope>,
    /// Where the rule applies (run time: it may read machine facts).
    pub(crate) when: Option<Condition>,
    /// The skip note of a run where `when` does not hold on this machine.
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) unmet: Option<String>,
    pub(crate) severity: Option<Severity>,
    /// How the rule is checked; at least one.
    #[schemars(length(min = 1))]
    pub(crate) enforce: Vec<Enforcement>,
    pub(crate) fix: Option<Fix>,
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) hint: Option<String>,
    pub(crate) accept_hint: Option<True>,
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) review: Option<String>,
    pub(crate) replaces: Option<Vec<String>>,
    pub(crate) tests: Option<RuleTests>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Severity {
    Error,
    Advice,
    AdviceInTurn,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Scope {
    pub(crate) language: Option<String>,
    /// Globs and `@role`s, relative to each unit; `/glob` anchored at the repository root; `!` excludes.
    pub(crate) files: Option<Vec<String>>,
    pub(crate) scratch: Option<True>,
}

/// One enforcement: a map with exactly one kind key.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[allow(clippy::large_enum_variant)]
pub(crate) enum Enforcement {
    AstGrep(AstGrep),
    Grep(Grep),
    Tool(ToolEnforcement),
    Keys(Keys),
    Files(Files),
    Run(Run),
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Mode {
    Forbid,
    NoIncrease,
    NoDecrease,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AstGrep {
    pub(crate) mode: Option<Mode>,
    pub(crate) rule: Map<String, Value>,
    pub(crate) constraints: Option<Map<String, Value>>,
    pub(crate) utils: Option<Map<String, Value>>,
    #[serde(rename = "where")]
    pub(crate) where_: Option<IndexMap<String, Where>>,
    pub(crate) needs: Option<Vec<Need>>,
    pub(crate) stand_in: Option<True>,
}

/// A type-service question about a metavariable.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Where {
    Type(OneOrMany<TypeSpec>),
    Declared(OneOrMany<TypeSpec>),
    Deprecated(True),
    Not(Box<Where>),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TypeSpec {
    pub(crate) package: Option<OneOrMany<String>>,
    pub(crate) module: Option<OneOrMany<String>>,
    pub(crate) name: Option<OneOrMany<String>>,
    pub(crate) unknown: Option<Unknown>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Unknown {
    Match,
    NoMatch,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Need {
    pub(crate) ecosystem: String,
    pub(crate) name: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Grep {
    pub(crate) mode: Option<Mode>,
    pub(crate) pattern: Option<String>,
    pub(crate) patterns: Option<Vec<GrepPattern>>,
    pub(crate) ignore_case: Option<bool>,
    pub(crate) prose: Option<True>,
    pub(crate) table: Option<String>,
    pub(crate) records: Option<String>,
    pub(crate) key: Option<Vec<String>>,
    pub(crate) after: Option<RecordAfter>,
    pub(crate) installs: Option<Installs>,
    pub(crate) says: Option<String>,
    pub(crate) stand_in: Option<True>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct GrepPattern {
    pub(crate) pattern: String,
    pub(crate) rows: Option<IndexMap<String, RowTest>>,
    pub(crate) says: Option<String>,
    pub(crate) unless: Option<GrepUnless>,
    pub(crate) at: Option<u32>,
}

/// A record selector: a value (equal), `{not: value}`, a list (one of them), `{present: bool}`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum RowTest {
    Not(RowNot),
    Present(RowPresent),
    OneOf(Vec<Value>),
    Equals(Value),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RowNot {
    pub(crate) not: Value,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RowPresent {
    pub(crate) present: bool,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct GrepUnless {
    pub(crate) group: u32,
    pub(crate) field: Option<String>,
    pub(crate) matches: Option<String>,
    pub(crate) rows: Option<IndexMap<String, RowTest>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RecordAfter {
    pub(crate) key: Vec<String>,
    pub(crate) pattern: String,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum InstallsWhich {
    Any,
    Unlocked,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Installs {
    pub(crate) which: InstallsWhich,
    pub(crate) says: IndexMap<String, String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ToolEnforcement {
    pub(crate) tool: String,
    #[schemars(length(min = 1))]
    pub(crate) codes: Vec<String>,
    pub(crate) settings: Option<Map<String, Value>>,
    /// Options of the codes that take some.
    pub(crate) options: Option<Map<String, Value>>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum KeysFormat {
    Jsonc,
    Json,
    Yaml,
    Toml,
    Ini,
    KvLines,
    Text,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Pick {
    Each,
    First,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Absent {
    Empty,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Keys {
    pub(crate) files: Option<Vec<KeysFile>>,
    pub(crate) config: Option<String>,
    pub(crate) pick: Option<Pick>,
    pub(crate) absent: Option<Absent>,
    pub(crate) setup: Option<KeysSetup>,
    #[schemars(length(min = 1))]
    pub(crate) assert: Vec<Assert>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct KeysFile {
    pub(crate) file: String,
    pub(crate) format: Option<KeysFormat>,
    pub(crate) table: Option<String>,
    pub(crate) always: Option<True>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct KeysSetup {
    pub(crate) setup: String,
    pub(crate) action: String,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum KeyOp {
    NoNewEntries,
    NoRemovedEntries,
    CoverageByPrefix,
    StaysOn,
    StaysOff,
    Unchanged,
    NoLoosen,
    AtLeast,
    VersionAtLeast,
    ContainsAny,
    Satisfies,
    SameMajor,
    InSet,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Presence {
    Required,
    Forbidden,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Stricter {
    Higher,
    Lower,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum DurationUnit {
    Days,
    Minutes,
    Seconds,
}

/// One assertion: a key path, an operation, its parameters and the entry parameters.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Assert {
    pub(crate) key: OneOrMany<String>,
    pub(crate) op: Option<KeyOp>,
    pub(crate) present: Option<Presence>,
    #[schemars(length(min = 1))]
    pub(crate) says: String,
    pub(crate) file: Option<String>,
    // entry parameters
    pub(crate) split: Option<String>,
    pub(crate) value_flags: Option<Vec<String>>,
    pub(crate) each: Option<String>,
    pub(crate) allowed: Option<String>,
    pub(crate) patterns: Option<Vec<String>>,
    pub(crate) matching: Option<String>,
    pub(crate) ignore_space: Option<True>,
    pub(crate) values_matching: Option<String>,
    pub(crate) object_key: Option<String>,
    pub(crate) inherit: Option<True>,
    #[serde(rename = "if")]
    pub(crate) if_: Option<KeyIf>,
    // operation parameters
    pub(crate) by: Option<OneOrMany<String>>,
    pub(crate) all: Option<String>,
    pub(crate) by_default: Option<Vec<String>>,
    pub(crate) value: Option<Value>,
    pub(crate) unless: Option<Value>,
    pub(crate) levels: Option<Vec<OneOrMany<String>>>,
    pub(crate) stricter: Option<Stricter>,
    pub(crate) unset: Option<String>,
    pub(crate) at_least: Option<String>,
    pub(crate) unit: Option<DurationUnit>,
    pub(crate) durations: Option<True>,
    pub(crate) version: Option<String>,
    pub(crate) pattern: Option<String>,
    pub(crate) required: Option<True>,
    pub(crate) of: Option<KeyRef>,
    pub(crate) with: Option<OneOrMany<String>>,
    pub(crate) set: Option<KeySet>,
    pub(crate) values: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct KeyIf {
    pub(crate) key: String,
    pub(crate) any: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct KeyRef {
    pub(crate) file: String,
    pub(crate) key: OneOrMany<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct KeySet {
    pub(crate) file: String,
    pub(crate) format: Option<KeysFormat>,
    pub(crate) workspaces: Option<True>,
    pub(crate) unless: Option<KeyIf>,
    #[schemars(length(min = 1))]
    pub(crate) keys: Vec<KeySetKey>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct KeySetKey {
    pub(crate) key: String,
    #[serde(rename = "as")]
    pub(crate) as_: String,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Phase {
    Format,
    Lint,
    Codegen,
    Typecheck,
    Migration,
    Test,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Base {
    Change,
    Branch,
}

/// A `files` enforcement: common fields and exactly one form (`pair`, `immutable`, `forbidden`, `related`).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("oneOf" = [{"required": ["pair"]}, {"required": ["immutable"]}, {"required": ["forbidden"]}, {"required": ["related"]}]))]
pub(crate) struct Files {
    pub(crate) phase: Option<Phase>,
    pub(crate) base: Option<Base>,
    #[schemars(length(min = 1))]
    pub(crate) says: String,
    pub(crate) files: Option<Vec<String>>,
    pub(crate) matching: Option<Vec<String>>,
    pub(crate) content: Option<ContentTest>,
    pub(crate) compare: Option<Compare>,
    pub(crate) pair: Option<Pair>,
    pub(crate) immutable: Option<Immutable>,
    pub(crate) forbidden: Option<Forbidden>,
    pub(crate) related: Option<Related>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ContentTest {
    pub(crate) pattern: String,
    pub(crate) lines: Option<u32>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Compare {
    pub(crate) skip: Option<Vec<String>>,
    pub(crate) comments: Option<True>,
    pub(crate) blocks: Option<Vec<Block>>,
    pub(crate) indent: Option<True>,
    pub(crate) only: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Block {
    pub(crate) from: String,
    pub(crate) through: Option<String>,
    pub(crate) until: Option<String>,
    pub(crate) balance: Option<String>,
}

/// A file set of a pair: files narrowed by `matching` and `content`, or `any` of several sets.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FileSet {
    pub(crate) files: Option<Vec<String>>,
    pub(crate) matching: Option<Vec<String>>,
    pub(crate) content: Option<ContentTest>,
    pub(crate) compare: Option<Compare>,
    pub(crate) added: Option<True>,
    pub(crate) deleted: Option<True>,
    pub(crate) key: Option<String>,
    pub(crate) any: Option<Vec<FileSet>>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Report {
    Each,
    Once,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Pair {
    pub(crate) changed: Option<FileSet>,
    pub(crate) group: Option<Group>,
    pub(crate) needs: Option<Vec<FileSet>>,
    pub(crate) companion: Option<Companion>,
    #[serde(rename = "if")]
    pub(crate) if_: Option<Vec<FileSet>>,
    pub(crate) report: Option<Report>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Group {
    pub(crate) nearest: String,
    pub(crate) unless: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Companion {
    pub(crate) first: Vec<String>,
    pub(crate) line: String,
    pub(crate) unmatched: String,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum ChangeKind {
    Modified,
    Deleted,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Immutable {
    pub(crate) files: Option<Vec<String>>,
    pub(crate) matching: Option<Vec<String>>,
    pub(crate) content: Option<ContentTest>,
    pub(crate) compare: Option<Compare>,
    pub(crate) changes: Option<Vec<ChangeKind>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Forbidden {
    pub(crate) files: Option<Vec<String>>,
    pub(crate) matching: Option<Vec<String>>,
    pub(crate) content: Option<ContentTest>,
    pub(crate) compare: Option<Compare>,
    pub(crate) attribute: Option<String>,
    pub(crate) unless_attribute: Option<String>,
    pub(crate) added_only: Option<True>,
    pub(crate) size_over: Option<u64>,
    pub(crate) copy_of: Option<CopyOf>,
    pub(crate) marker: Option<Vec<String>>,
    pub(crate) directories: Option<True>,
    pub(crate) sibling: Option<Sibling>,
    pub(crate) depends_on: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CopyOf {
    pub(crate) pattern: String,
    pub(crate) original: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Sibling {
    pub(crate) name: String,
    pub(crate) ignored: Option<True>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Related {
    pub(crate) files: Option<Vec<String>>,
    pub(crate) matching: Option<Vec<String>>,
    pub(crate) content: Option<ContentTest>,
    pub(crate) compare: Option<Compare>,
    pub(crate) named: Option<Vec<String>>,
    pub(crate) names: Names,
    pub(crate) related: RelatedFiles,
    pub(crate) package: Option<Vec<String>>,
    pub(crate) mention: Option<String>,
    pub(crate) established: Option<True>,
    pub(crate) comments: Option<True>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Names {
    #[schemars(length(min = 1))]
    pub(crate) first: Vec<NameSource>,
    pub(crate) new: Option<True>,
    pub(crate) known: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct NameSource {
    pub(crate) pattern: Option<String>,
    pub(crate) within: Option<Block>,
    pub(crate) has: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RelatedFiles {
    pub(crate) templates: Option<Vec<String>>,
    pub(crate) files: Option<Vec<String>>,
    pub(crate) same: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Run {
    pub(crate) phase: Phase,
    pub(crate) whole: Action,
    pub(crate) files: Option<Action>,
    pub(crate) when_changed: Option<Vec<String>>,
    pub(crate) config_files: Option<Vec<String>>,
    pub(crate) fail_on_warnings: Option<True>,
    #[schemars(range(min = 1, max = 600))]
    pub(crate) timeout: Option<u32>,
    pub(crate) base: Option<Base>,
    pub(crate) format_stdin: Option<Action>,
    pub(crate) files_via: Option<FilesVia>,
    pub(crate) when: Option<Condition>,
}

/// `{data: <key>}` or `tool` (the tool selects its own files).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum FilesVia {
    Data(FilesViaData),
    Tool(FilesViaTool),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FilesViaData {
    pub(crate) data: String,
}

/// One rule of a `files_via` data's `related` entry: a file whose name matches `named` is replaced by the files its
/// `related` templates name (04.129).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RelatedRule {
    #[schemars(length(min = 1))]
    pub(crate) named: Vec<String>,
    #[schemars(length(min = 1))]
    pub(crate) related: Vec<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum FilesViaTool {
    Tool,
}

/// What a run or a fix executes: exactly one of a tool operation, an engine function, a pack extension, a shell
/// command.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum Action {
    Tool(ToolAction),
    Function(FunctionAction),
    Extension(ExtensionAction),
    Shell(ShellAction),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ToolAction {
    pub(crate) tool: String,
    pub(crate) op: String,
    pub(crate) args: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FunctionAction {
    pub(crate) function: String,
    pub(crate) with: Option<Map<String, Value>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ExtensionAction {
    pub(crate) extension: String,
    pub(crate) with: Option<Map<String, Value>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ShellAction {
    #[schemars(length(min = 1))]
    pub(crate) shell: String,
    pub(crate) tools: Option<Vec<String>>,
    pub(crate) read: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Fix {
    pub(crate) apply: Action,
    pub(crate) check: Option<Action>,
    pub(crate) when_changed: Option<Vec<String>>,
    pub(crate) requires: Option<Vec<String>>,
    pub(crate) unless_new_dependency: Option<String>,
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) applied: Option<String>,
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) needed: Option<String>,
    pub(crate) reports: Option<True>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RuleTests {
    #[serde(rename = "match")]
    pub(crate) match_: Option<Vec<Case>>,
    pub(crate) no_match: Option<Vec<Case>>,
    pub(crate) deps: Option<Vec<TestDep>>,
}

/// A rule test case: a file's text, or a fixture (`head` committed first, `files` written over it); either may
/// name the tool `code` the audit expects.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum Case {
    Text(String),
    Fixture(Fixture),
    Coded(CodedText),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Fixture {
    pub(crate) head: Option<IndexMap<String, String>>,
    #[schemars(extend("minProperties" = 1))]
    pub(crate) files: IndexMap<String, String>,
    pub(crate) code: Option<String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CodedText {
    pub(crate) code: String,
    pub(crate) text: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TestDep {
    pub(crate) ecosystem: String,
    pub(crate) name: String,
    pub(crate) version: String,
}
