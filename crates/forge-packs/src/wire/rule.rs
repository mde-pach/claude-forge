//! `rules/<name>.yaml` (spec 04 Formats).

use std::borrow::Cow;

use indexmap::IndexMap;
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value};

use super::True;
use super::call::Call;
use super::condition::Condition;
use super::settings::Settings;
use crate::fields::part;
use crate::model::grep::{Installs, RecordAfter};
use crate::model::items::{PatternMode, Phase, Severity, TypeTest};
use crate::model::package::PackageOf;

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
    #[schemars(regex(pattern = r"^[^\n\t]+$"))]
    pub(crate) review: Option<String>,
    pub(crate) replaces: Option<Vec<String>>,
    /// The tools it is about without running them (a `grep`'s config file, a norm's flag): their versions' span
    /// bounds it as the tools it runs do (06.158).
    pub(crate) tools: Option<Vec<String>>,
    pub(crate) tests: Option<RuleTests>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Scope {
    pub(crate) language: Option<String>,
    /// Globs and `@role`s, relative to each unit; `/glob` anchored at the repository root; `!` excludes.
    pub(crate) files: Option<Vec<String>>,
    pub(crate) scratch: Option<True>,
    /// Only the files no formatter rule active in the unit judges.
    pub(crate) unformatted: Option<True>,
}

/// One enforcement: checks of `settings`, what a phase runs (`run`, `shell`), or a map with exactly one kind key.
#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub(crate) enum Enforcement {
    AstGrep(AstGrep),
    Grep(Grep),
    Tool(ToolEnforcement),
    Settings(Settings),
    Files(Box<super::files::Files>),
    Run(Box<Run>),
}

/// An enforcement written under the key of its kind.
#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(rename = "EnforcementKind")]
#[allow(clippy::large_enum_variant)]
enum Kind {
    AstGrep(AstGrep),
    Grep(Grep),
    Tool(ToolEnforcement),
    Files(Box<super::files::Files>),
}

impl JsonSchema for Enforcement {
    fn schema_name() -> Cow<'static, str> {
        "Enforcement".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "One enforcement: checks of `settings`, what a phase runs (`run`, `shell`), or a map with exactly one kind key.",
            "if": {"required": ["settings"]},
            "then": generator.subschema_for::<Settings>(),
            "else": {
                "if": {"anyOf": [{"required": ["run"]}, {"required": ["shell"]}]},
                "then": generator.subschema_for::<Run>(),
                "else": generator.subschema_for::<Kind>(),
            },
        })
    }
}

// each form read with its own error
impl<'de> Deserialize<'de> for Enforcement {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Enforcement, D::Error> {
        let written = Value::deserialize(d)?;
        let read = if written.get("settings").is_some() {
            part(&written, "").map(Enforcement::Settings)
        } else if ["run", "shell"].iter().any(|key| written.get(key).is_some()) {
            part(&written, "").map(|run| Enforcement::Run(Box::new(run)))
        } else {
            part(&written, "").map(|kind| match kind {
                Kind::AstGrep(a) => Enforcement::AstGrep(a),
                Kind::Grep(g) => Enforcement::Grep(g),
                Kind::Tool(t) => Enforcement::Tool(t),
                Kind::Files(f) => Enforcement::Files(f),
            })
        };
        read.map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AstGrep {
    pub(crate) mode: Option<PatternMode>,
    pub(crate) rule: Map<String, Value>,
    pub(crate) constraints: Option<Map<String, Value>>,
    pub(crate) utils: Option<Map<String, Value>>,
    #[serde(rename = "where")]
    pub(crate) where_: Option<IndexMap<String, TypeTest>>,
    /// The packages the type service needs installed to answer (`pypi:asyncpg-stubs`).
    pub(crate) needs: Option<Vec<PackageOf>>,
    pub(crate) stand_in: Option<True>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Grep {
    pub(crate) mode: Option<PatternMode>,
    pub(crate) pattern: Option<String>,
    pub(crate) patterns: Option<Vec<GrepPattern>>,
    pub(crate) ignore_case: Option<True>,
    pub(crate) prose: Option<True>,
    pub(crate) table: Option<String>,
    pub(crate) records: Option<String>,
    pub(crate) key: Option<Vec<String>>,
    pub(crate) after: Option<RecordAfter>,
    pub(crate) installs: Option<Installs>,
}

/// One `patterns` entry (04.33–04.36).
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct GrepPattern {
    /// The pattern; with `rows`, `{key}` and `{<field>}` of each selected record are filled in.
    pub(crate) pattern: String,
    /// The records of the table it is rendered for.
    pub(crate) rows: Option<Rows>,
    /// Its message.
    pub(crate) says: Option<String>,
    /// A group whose match leaves the finding out.
    pub(crate) unless: Option<GrepUnless>,
}

/// The records of a table whose fields pass every test (04.34).
pub(crate) type Rows = IndexMap<String, RowTest>;

/// A record selector: a value (equal), a list (one of them), `{present: bool}`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum RowTest {
    /// The field is present, or absent.
    Present(RowPresent),
    /// The field is one of these.
    OneOf(Vec<Value>),
    /// The field is this.
    Equals(Value),
}

/// `{present: bool}`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RowPresent {
    /// Whether the field is present.
    pub(crate) present: bool,
}

/// An entry's `unless` (04.36): the finding is left out when its group is the key of a record `rows` selects.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct GrepUnless {
    /// The group.
    pub(crate) group: u32,
    /// The records whose keys the group may be.
    pub(crate) rows: Option<Rows>,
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

/// What a phase runs: the action, on the whole project, and what is said of it.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub(crate) struct Run {
    /// What runs on the whole project.
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    pub(crate) whole: Judging,
    pub(crate) phase: Phase,
    /// What runs instead on the changed files alone.
    pub(crate) on_files: Option<Judging>,
    /// The formatter as a filter: a file's text on its standard input, formatted on its output.
    pub(crate) format_stdin: Option<Filter>,
    /// It is due when one of these files changed.
    pub(crate) when_changed: Option<Vec<String>>,
    /// The tool's configuration files it lints with the changed files.
    pub(crate) config_files: Option<Vec<String>>,
    pub(crate) fail_on_warnings: Option<True>,
    /// How long it may run, a duration: `90s`, `5m`.
    pub(crate) timeout: Option<String>,
    /// Which files `on_files` is given.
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

/// An action whose findings are judged.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields, extend(
    "dependentSchemas" = {"only_new": {"required": ["run"]}, "new_file": {"required": ["only_new"]}}
))]
pub(crate) struct Judging {
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    pub(crate) action: Action,
    /// Beside a tool's operation: only the findings the base did not have, wherever they are (06.83).
    pub(crate) only_new: Option<True>,
    /// Beside `only_new`: what a new finding about a file the base did not have is.
    pub(crate) new_file: Option<NewFile>,
}

/// A formatter reading a file's text on its standard input: a tool's operation that `formats`, or a shell command.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend(
    "oneOf" = [{"required": ["run"]}, {"required": ["shell"]}],
    "dependentRequired" = {"tools": ["shell"]}
))]
pub(crate) struct Filter {
    /// The tool's operation that formats (`ruff/format`).
    pub(crate) run: Option<Call>,
    /// A shell command.
    #[schemars(length(min = 1))]
    pub(crate) shell: Option<String>,
    /// Beside `shell`: the tools on its PATH.
    pub(crate) tools: Option<Vec<String>>,
}

/// What a run or a fix does: `run` or `shell`, and what says more of it.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend(
    "oneOf" = [{"required": ["run"]}, {"required": ["shell"]}],
    "dependentRequired" = {
        "args": ["run"], "codes": ["run"], "with": ["run"], "tools": ["shell"]
    }
))]
pub(crate) struct Action {
    /// A tool's operation (`ruff/lint`), or Forge's own code (`forge/lock-sync`).
    pub(crate) run: Option<Call>,
    /// Beside a tool's operation: its arguments.
    pub(crate) args: Option<Vec<String>>,
    /// Beside a tool's operation: only the findings of these codes.
    pub(crate) codes: Option<FindingCodes>,
    /// Beside `run: forge/<name>`: what the code is given.
    pub(crate) with: Option<Map<String, Value>>,
    /// A shell command.
    #[schemars(length(min = 1))]
    pub(crate) shell: Option<String>,
    /// Beside `shell`: the tools on its PATH.
    pub(crate) tools: Option<Vec<String>>,
}

/// The codes, or the data entry (`<data>.<key>`) that lists them.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged)]
pub(crate) enum FindingCodes {
    These(Vec<String>),
    Data(FilesViaData),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum NewFile {
    Advice,
}

/// The action that repairs what the rule finds.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub(crate) struct Fix {
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    pub(crate) action: Action,
    /// What it finds is the rule's lint result after an edit.
    pub(crate) reports: Option<True>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RuleTests {
    #[serde(rename = "match")]
    pub(crate) match_: Option<Vec<Case>>,
    pub(crate) no_match: Option<Vec<Case>>,
    /// Cases where the rule's tool fails, and what the failure must say (06.73).
    pub(crate) fails: Option<Vec<FailCase>>,
    /// The packages the case's project declares, each at one version (`pypi:asyncpg 0.32.0`).
    pub(crate) deps: Option<Vec<PackageOf>>,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FailCase {
    pub(crate) head: Option<IndexMap<String, String>>,
    #[schemars(extend("minProperties" = 1))]
    pub(crate) files: IndexMap<String, String>,
    #[schemars(length(min = 1))]
    pub(crate) says: String,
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
