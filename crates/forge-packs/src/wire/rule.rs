//! `rules/<name>.yaml` (spec 04 Formats).

use std::borrow::Cow;

use indexmap::IndexMap;
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value, json};

use super::call::Call;
use super::condition::Condition;
use super::file_test::{DataRef, Held};
use super::files::Entry;
use super::settings::Settings;
use super::{OneOrMany, True};
use crate::fields::part;
use crate::model::file_test::Scalar;
use crate::model::grep::InstallKind;
use crate::model::items::{Phase, Ratchet, Severity, TypeTest};
use crate::model::package::PackageOf;
use crate::model::support::InEach;
use crate::model::tool_findings::{Findings, WrittenFindings};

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
    pub(crate) severity: Option<Severity>,
    /// How the rule is checked; at least one.
    #[schemars(length(min = 1))]
    pub(crate) enforce: Vec<Enforcement>,
    /// The action that repairs what the rule finds.
    pub(crate) fix: Option<Action>,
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

/// The files the rule judges. A `grep` leaves `@prose` out unless `files` names it.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields, extend("minProperties" = 1))]
pub(crate) struct Scope {
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    #[schemars(with = "crate::fields::Flat<Reads>")]
    pub(crate) reads: Reads,
    /// Files of no project too: those the agent writes outside the repository.
    pub(crate) outside_repository: Option<True>,
    /// Only the files no formatter of the active rules formats.
    pub(crate) unformatted: Option<True>,
}

/// The files something reads: all that is written here holds for each.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub(crate) struct Reads {
    /// The files of this language.
    pub(crate) language: Option<String>,
    /// The files that match; beside `language`, of those. A glob is relative to the unit, or to the repository when it
    /// starts with `/`; `@role` is the files of a role, `@role/**/*.sql` those of them that match; `!` takes out.
    pub(crate) files: Option<OneOrMany<String>>,
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    #[schemars(with = "crate::fields::Flat<Held>")]
    pub(crate) held: Held,
}

/// One way to check. Every entry has the files it is about, what it `says`, and one check: `ast-grep`, `grep`,
/// `installs`, `tool`, `run`, `shell`, `format`, `check`, `forbidden`, `needs` or `beside`.
#[derive(Debug, Clone)]
pub(crate) enum Enforcement {
    AstGrep(Box<AstGrep>),
    Grep(Box<Grep>),
    Tool(Box<ToolEnforcement>),
    Settings(Box<Settings>),
    Files(Box<super::files::Files>),
    Run(Box<Run>),
    Format(Box<Format>),
}

/// A form of an entry: the checks that tell it, its schema, and how it is read.
type Form = (&'static [&'static str], fn(&mut SchemaGenerator) -> Schema, fn(&Value) -> Result<Enforcement, String>);

const FORMS: [Form; 7] = [
    (&["ast-grep"], |g| g.subschema_for::<AstGrep>(), |w| part(w, "").map(Enforcement::AstGrep)),
    (&["grep", "installs"], |g| g.subschema_for::<Grep>(), |w| part(w, "").map(Enforcement::Grep)),
    (&["tool"], |g| g.subschema_for::<ToolEnforcement>(), |w| part(w, "").map(Enforcement::Tool)),
    (&["check"], |g| g.subschema_for::<Settings>(), |w| part(w, "").map(Enforcement::Settings)),
    (
        &["forbidden", "needs", "beside"],
        |g| g.subschema_for::<super::files::Files>(),
        |w| part(w, "").map(Enforcement::Files),
    ),
    (&["run", "shell"], |g| g.subschema_for::<Run>(), |w| part(w, "").map(Enforcement::Run)),
    (&["format"], |g| g.subschema_for::<Format>(), |w| part(w, "").map(Enforcement::Format)),
];

impl JsonSchema for Enforcement {
    fn schema_name() -> Cow<'static, str> {
        "Enforcement".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let written = |keys: &[&str]| keys.iter().map(|key| json!({"required": [key]})).collect::<Vec<_>>();
        let checks: Vec<&str> = FORMS.iter().flat_map(|(keys, ..)| keys.iter().copied()).collect();
        let forms = FORMS.iter().rev().fold(json!({"oneOf": written(&checks)}), |other, (keys, schema, _)| {
            json!({"if": {"anyOf": written(keys)}, "then": schema(generator), "else": other})
        });
        let mut forms = Schema::try_from(forms).unwrap_or_default();
        let checks = checks.iter().map(|check| format!("`{check}`")).collect::<Vec<_>>().join(", ");
        let what = "One way to check. Every entry has the files it is about, what it `says`, and one of these";
        forms.insert("description".to_owned(), format!("{what}: {checks}.").into());
        forms
    }
}

// each form read with its own error
impl<'de> Deserialize<'de> for Enforcement {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Enforcement, D::Error> {
        let written = Value::deserialize(d)?;
        let form = FORMS.iter().find(|(keys, ..)| keys.iter().any(|key| written.get(key).is_some()));
        let read = form.map_or_else(|| Err("no check is written here".to_owned()), |(_, _, read)| read(&written));
        read.map_err(serde::de::Error::custom)
    }
}

/// A form of code.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub(crate) struct AstGrep {
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    #[schemars(with = "crate::fields::Flat<Entry>")]
    pub(crate) entry: Entry,
    /// An ast-grep rule, as ast-grep writes them.
    #[serde(rename = "ast-grep")]
    pub(crate) search: AstSearch,
    /// The matches are counted: the change may not add one, or take one away. Left out, none may be there.
    pub(crate) mode: Option<Ratchet>,
    /// Only where none of the rule's `tool` entries can run.
    pub(crate) stand_in: Option<True>,
    /// What replaces the match, where `$NAME` is a part of it, or one that `transform` makes.
    pub(crate) fix: Option<String>,
}

/// An ast-grep rule, and what the language server must say of its metavariables.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("dependentRequired" = {"typed_by": ["where"]}))]
pub(crate) struct AstSearch {
    pub(crate) rule: Map<String, Value>,
    pub(crate) constraints: Option<Map<String, Value>>,
    pub(crate) utils: Option<Map<String, Value>>,
    /// ast-grep's `transform`: a new `$NAME` made from a part of another, for `fix`.
    #[schemars(extend("minProperties" = 1))]
    pub(crate) transform: Option<Map<String, Value>>,
    /// What the language server must say of a metavariable.
    #[serde(rename = "where")]
    #[schemars(extend("minProperties" = 1))]
    pub(crate) where_: Option<IndexMap<String, TypeTest>>,
    /// The packages that give it these types, each installed, or the entry does not apply: `pypi:asyncpg-stubs`.
    #[schemars(length(min = 1))]
    pub(crate) typed_by: Option<Vec<PackageOf>>,
}

/// A line of text, or a record.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields, extend(
    "oneOf" = [{"required": ["grep"]}, {"required": ["installs"]}],
    "dependentRequired" = {
        "after": ["records"], "installs": ["records"], "rows": ["table"], "unless_key": ["table"], "mode": ["grep"],
        "table": ["grep"]
    }
))]
pub(crate) struct Grep {
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    #[schemars(with = "crate::fields::Flat<Entry>")]
    pub(crate) entry: Entry,
    /// What a line matches; with `records`, a record; with `table`, `{key}` and `{<field>}` are those of the row. The
    /// files of `@prose` are left out unless `files` names it, here or in the scope.
    pub(crate) grep: Option<String>,
    /// The matches are counted: the change may not add one, or take one away. Left out, none may be there.
    pub(crate) mode: Option<Ratchet>,
    /// The file is read as records, continued lines joined (`RUN npm ci`): a data file of the pack says how they are
    /// written. A finding stands at the last group its message names, else where the match starts.
    pub(crate) records: Option<String>,
    /// Only the records that follow one that matches this, in the same stage.
    pub(crate) after: Option<String>,
    /// In place of a pattern, the commands that install: the first of each record; those that do not keep to the lock
    /// file; those that name packages. `{command}` is the command, `{locked}` the one to use.
    pub(crate) installs: Option<InstallKind>,
    /// A data file of the pack: a pattern that names a field of it is looked for once for each of its rows.
    pub(crate) table: Option<String>,
    /// Only the rows whose fields are these; `null` is an empty field. A row whose field named in `says` is empty is left
    /// out.
    #[schemars(extend("minProperties" = 1))]
    pub(crate) rows: Option<IndexMap<String, Scalar>>,
    /// Not when this group of the pattern is a key of the table.
    #[schemars(range(min = 1))]
    pub(crate) unless_key: Option<u32>,
}

/// A tool Forge runs, with these codes and settings switched on for this rule: in its configuration, for the files of the
/// rule's scope; or on its command line where an operation says `select`, in one run for all such rules.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("anyOf" = [{"required": ["codes"]}, {"required": ["settings"]}]))]
pub(crate) struct ToolEnforcement {
    pub(crate) tool: String,
    /// The codes, as the tool names them.
    #[schemars(length(min = 1))]
    pub(crate) codes: Option<Vec<String>>,
    /// The settings of the tool the rule needs, as its configuration writes them.
    #[schemars(extend("minProperties" = 1))]
    pub(crate) settings: Option<Map<String, Value>>,
    /// The options of these codes, by code.
    #[schemars(extend("minProperties" = 1))]
    pub(crate) options: Option<Map<String, Value>>,
}

/// A tool's operation, Forge's own code or a shell command, on the whole project.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields, extend("dependentRequired" = {"files_via": ["on_files"]}))]
pub(crate) struct Run {
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    #[schemars(with = "crate::fields::Flat<Entry>")]
    pub(crate) entry: Entry,
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    #[schemars(with = "crate::fields::Flat<Judging>")]
    pub(crate) whole: Judging,
    /// When in a check it runs; left out, `lint`.
    pub(crate) phase: Option<Phase>,
    /// What runs instead when only some files changed; their paths are added to it, or stand at `{files}`.
    pub(crate) on_files: Option<Judging>,
    /// Beside `on_files`: which files a changed file stands for, by the `related` entry of a data file, as `pytest` runs
    /// the tests that import it.
    pub(crate) files_via: Option<DataRef>,
    /// It also runs, whole and at the end of a turn, when one of these files outside the scope changed: a file of the
    /// unit, or the configuration its tool reads for it, wherever that is. Of a file several tools share
    /// (`pyproject.toml`), only a change at the key of this one counts (its `config.files`).
    pub(crate) when_changed: Option<OneOrMany<String>>,
}

/// The files are as this formatter writes them; a file the agent changes is written with it.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub(crate) struct Format {
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    #[schemars(with = "crate::fields::Flat<Entry>")]
    pub(crate) entry: Entry,
    /// The tool: its file says which of its operations check, write and read standard input.
    pub(crate) format: String,
    /// When it runs; left out, `format`.
    pub(crate) phase: Option<Phase>,
}

/// An action whose findings are judged.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields, extend(
    "dependentSchemas" = {"only_new": {"required": ["run"]}, "new_file": {"required": ["only_new"]}}
))]
pub(crate) struct Judging {
    #[serde(flatten, deserialize_with = "crate::fields::flat")]
    #[schemars(with = "crate::fields::Flat<Action>")]
    pub(crate) action: Action,
    /// Only what the project did not have before the change, wherever it is.
    pub(crate) only_new: Option<True>,
    /// Beside `only_new`: a finding in a file the change created is only advice.
    pub(crate) new_file: Option<NewFile>,
}

/// Something Forge runs: `run` or `shell`, and what goes with it.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields, extend(
    "oneOf" = [{"required": ["run"]}, {"required": ["shell"]}],
    "dependentRequired" = {"args": ["run"], "codes": ["run"], "with": ["run"], "findings": ["shell"]}
))]
pub(crate) struct Action {
    /// A tool's operation (`ruff/lint`), or Forge's own code (`forge/lock-sync`).
    pub(crate) run: Option<Call>,
    /// A shell command. `{op:tool/operation}` in it is that operation's command, `{scratch}` the folder of this run, empty
    /// at first and removed after it.
    #[schemars(length(min = 1))]
    pub(crate) shell: Option<String>,
    /// Beside a tool's operation: more words of its command.
    pub(crate) args: Option<Vec<String>>,
    /// Beside `run: forge/<name>`: what the code is given.
    pub(crate) with: Option<Map<String, Value>>,
    /// Beside a tool's operation: only the findings of these codes. The rules that take codes of one operation share its
    /// run; one that says `select` is told their codes.
    pub(crate) codes: Option<FindingCodes>,
    /// Beside `shell`: how what it prints is read. A tool's operation says it in the tool file.
    #[schemars(with = "Option<Findings>")]
    pub(crate) findings: Option<Box<WrittenFindings>>,
    /// It runs once in each of these: `file` (`{file}`: each one of the scope, or each that changed), `directory` (those of
    /// its files), or the directory that holds this file or folder (`go.mod`, `app/`). A finding that names no path is about
    /// the file, or the directory, of its run.
    pub(crate) in_each: Option<InEach>,
    /// How long it can take, from `1s` to `10m`; left out, `5m`.
    #[schemars(regex(pattern = r"^[0-9]+(s|m|h)$"))]
    pub(crate) timeout: Option<String>,
}

/// The codes, or the data entry (`<data>.<key>`) that lists them.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
pub(crate) enum FindingCodes {
    These(Vec<String>),
    Data { data: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum NewFile {
    Advice,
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

/// The files of an example, by path.
pub(crate) type CaseFiles = IndexMap<String, CaseFile>;

/// The text of a file, or the text of one that git marks executable.
#[derive(Debug, Clone, JsonSchema)]
#[schemars(untagged)]
pub(crate) enum CaseFile {
    Text(String),
    Executable(ExecutableFile),
}

/// A file that git marks executable.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ExecutableFile {
    pub(crate) text: String,
    #[serde(rename = "executable")]
    pub(crate) _executable: True,
}

// a text is the one, a mapping the other, each read with its own error
impl<'de> Deserialize<'de> for CaseFile {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<CaseFile, D::Error> {
        let read = match Value::deserialize(d)? {
            Value::String(text) => Ok(CaseFile::Text(text)),
            file => part(&file, "").map(CaseFile::Executable),
        };
        read.map_err(serde::de::Error::custom)
    }
}

/// An example where the rule's tool cannot run.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FailCase {
    pub(crate) head: Option<CaseFiles>,
    #[schemars(extend("minProperties" = 1))]
    pub(crate) files: CaseFiles,
    /// What the failure says.
    #[schemars(length(min = 1))]
    pub(crate) says: String,
}

/// A rule test case: a file's text, or files (`head` committed first, `files` written over it).
#[derive(Debug, Clone, JsonSchema)]
#[schemars(untagged)]
pub(crate) enum Case {
    Text(String),
    Files(Fixture),
}

/// The files of an example.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Fixture {
    /// The repository before the change.
    pub(crate) head: Option<CaseFiles>,
    /// What the change writes.
    #[schemars(extend("minProperties" = 1))]
    pub(crate) files: CaseFiles,
}

// a text is the one, a mapping the other, each read with its own error
impl<'de> Deserialize<'de> for Case {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Case, D::Error> {
        let read = match Value::deserialize(d)? {
            Value::String(text) => Ok(Case::Text(text)),
            files => part(&files, "").map(Case::Files),
        };
        read.map_err(serde::de::Error::custom)
    }
}
