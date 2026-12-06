//! `rules/<name>.yaml` (spec 04 Formats).

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value};

use super::condition::Condition;
use super::{OneOrMany, True};
use crate::model::items::{PatternMode, Phase, Severity};
use crate::model::keys::{Absent, DurationUnit, KeyAssert, KeyIf, KeyOp, KeySet, KeysFile, Pick, Presence, Stricter};
use crate::model::values::{Pattern, Template};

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
    Files(crate::model::files::FilesCheck),
    Run(Run),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AstGrep {
    pub(crate) mode: Option<PatternMode>,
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
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TypeSpec {
    pub(crate) package: Option<OneOrMany<String>>,
    pub(crate) module: Option<OneOrMany<String>>,
    pub(crate) name: Option<OneOrMany<String>>,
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
    pub(crate) mode: Option<PatternMode>,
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

/// A record selector: a value (equal), a list (one of them), `{present: bool}`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum RowTest {
    Present(RowPresent),
    OneOf(Vec<Value>),
    Equals(Value),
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
    pub(crate) codes: Option<Vec<String>>,
    pub(crate) settings: Option<Map<String, Value>>,
    /// Options of the codes that take some.
    pub(crate) options: Option<Map<String, Value>>,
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
    pub(crate) assert: Vec<KeyAssert>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct KeysSetup {
    pub(crate) setup: String,
    pub(crate) action: String,
}

/// One assertion: a key path, an operation, its parameters and the entry parameters (the model's
/// [`KeyAssert`] is read from it).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Assert {
    pub(crate) key: OneOrMany<String>,
    pub(crate) op: Option<KeyOp>,
    pub(crate) present: Option<Presence>,
    #[schemars(length(min = 1))]
    pub(crate) says: Template,
    pub(crate) file: Option<String>,
    // entry parameters
    pub(crate) split: Option<String>,
    pub(crate) value_flags: Option<Vec<String>>,
    pub(crate) each: Option<String>,
    pub(crate) allowed: Option<Pattern>,
    pub(crate) patterns: Option<Vec<Pattern>>,
    pub(crate) matching: Option<Pattern>,
    pub(crate) ignore_space: Option<True>,
    pub(crate) values_matching: Option<Pattern>,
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
    pub(crate) pattern: Option<Pattern>,
    pub(crate) required: Option<True>,
    pub(crate) of: Option<KeyRef>,
    pub(crate) with: Option<OneOrMany<String>>,
    pub(crate) set: Option<KeySet>,
    pub(crate) values: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct KeyRef {
    pub(crate) file: String,
    pub(crate) key: OneOrMany<String>,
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

/// A rule test case: a file's text, or a fixture (`head` committed first, `files` written over it).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum Case {
    Text(String),
    Fixture(Fixture),
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Fixture {
    pub(crate) head: Option<IndexMap<String, String>>,
    #[schemars(extend("minProperties" = 1))]
    pub(crate) files: IndexMap<String, String>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TestDep {
    pub(crate) ecosystem: String,
    pub(crate) name: String,
    pub(crate) version: String,
}
