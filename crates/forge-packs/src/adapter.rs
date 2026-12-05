//! Tool adapters (§16) and the tool registry, as pack data: `<pack>/adapters/<tool>.yaml`.
//!
//! A rule names an operation of a tool (`forge_do ruff lint {files}`); the adapter of the
//! installed version says how that version does it, or that it cannot. The adapter also holds
//! what Forge knows of the tool itself: where it comes from (`runner`, `environment`, `packages`),
//! how a check command names it (`named`, `run_by`), how a person is told it is missing
//! (`label`, `present`), where a project configures it (`config`) and how the project rules'
//! settings reach that config (`forge_config`), how its findings are audited (`audit`), and
//! whether it serves the types engine (`types_engine`).
//!
//! Three sources, one registry ([`Adapters`]):
//!
//! - the built-in packs' adapters, embedded with the packs; `build.rs` lists them, with what the
//!   loader and the registry read without parsing them, so a hook parses only the adapter it
//!   runs. Two built-in packs adapting one tool is a build error.
//! - local packs' adapters (`.forge/packs/<id>/adapters/<tool>.yaml`): a tool no other pack
//!   adapts (a name a built-in or another local pack adapts is a load error);
//! - the project's adapters (`.forge/adapters/<tool>.yaml`): add a tool or replace any pack's
//!   adapter of it.
//!
//! Every adapter is available whatever packs are active: a rule of an active pack names it.
//! A pinned release is provisioned from the built-in adapters' `provision` (§17,
//! [`crate::provision`]), so a local adapter may not pin a release of its own: it has no
//! `provision`, and its `pinned` and `fallback` are the built-in adapter's, or absent.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Deserialize;

use crate::error::{ErrorKind, LoadError};
use crate::model::Ecosystem;
use crate::tree::{Disk, Tree, join};

/// Local adapters, relative to the repository.
pub const LOCAL_ADAPTERS_DIR: &str = ".forge/adapters";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Runner {
    /// The project's own install (`node_modules/.bin`, `.venv/bin`, its Python environment).
    #[default]
    Project,
    /// The executable on `PATH`.
    Path,
    /// Forge's pinned release (§17).
    Pinned,
}

/// Another tool that drives the check in this tool's place, when its conditions hold (all of
/// those given): `files`, the repository has a file these git pathspecs match (tracked, or
/// untracked and not ignored), with `contains`, one whose text has it; `missing`, that tool is
/// not on `PATH`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Pick {
    /// The tool that drives the check instead (`tofu`).
    #[schemars(length(min = 1))]
    pub tool: String,
    /// Git pathspecs: the repository has a file they match (`["*.tofu"]`).
    #[serde(default)]
    pub files: Vec<String>,
    /// With `files`: one of those files holds this text (`registry.opentofu.org/`).
    #[serde(default)]
    #[schemars(length(min = 1))]
    pub contains: Option<String>,
    /// This tool is not on `PATH` (`kustomize`).
    #[serde(default)]
    #[schemars(length(min = 1))]
    pub missing: Option<String>,
}

/// How a check command names the tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Named {
    /// Its name as a word of the command.
    #[default]
    Word,
    /// Its name where a command starts (after `;`, `&`, `|`, `(`, `then`, `do`, `else`,
    /// `forge_do`): a word others take as an argument (`--type npm`).
    Command,
    /// Only `forge_do <tool>` names it: a name common words or other commands have (a local
    /// adapter of a tool called `test` or `build`).
    ForgeDo,
}

/// When the tool counts as installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Present {
    /// It is found.
    #[default]
    Found,
    /// It is found and a range covers its version (an older major release is another tool).
    Covered,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Usage {
    /// The exit statuses of a usage error (`[2]`).
    pub exit: Vec<i32>,
    /// A POSIX ERE over one output line.
    pub pattern: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Range {
    /// The first release of the range, inclusive (`"0.2.0"`).
    pub from: String,
    /// The first release after it, exclusive; the last range is open.
    #[serde(default)]
    pub to: Option<String>,
    /// The changelog entry or release notes that make this a range.
    pub source: String,
    /// Each operation's arguments after the tool's name, or `null`: this range cannot (`lint: "check --output-format concise"`).
    pub ops: IndexMap<String, Option<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CodeHistory {
    /// The release the code is stable from; an older project tool cannot enforce it.
    pub since: String,
    /// The codes the same rule had, the current one first (`[TC004, TCH004]`).
    pub codes: Vec<String>,
    /// The names the same rule had (`[runtime-import-in-type-checking-block]`).
    pub names: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Codes {
    /// The operation that lists the installed release's rules, for a tool that has one.
    #[serde(default)]
    pub op: Option<String>,
    /// The history of each code Forge's rules expect, by its current code.
    pub history: BTreeMap<String, CodeHistory>,
}

/// The operations of a tool that the repository's running types engine settles for a change, in
/// the tool's place (§15, §16): the errors of the changed files and those the change caused in
/// the files that import them, without starting the tool.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EngineOps {
    /// The engine's language (`typescript`).
    pub lang: String,
    /// The operations the engine settles (`[typecheck]`).
    pub ops: Vec<String>,
    /// The changed files the engine checks, by name (`*.ts`); the others are not its concern.
    pub files: Vec<String>,
    /// A changed file named so needs the tool itself (`tsconfig*.json`, `*.d.ts`).
    pub whole: Vec<String>,
    /// One diagnostic as the tool prints it: `{path}`, `{line}`, `{column}`, `{code}`,
    /// `{message}`.
    pub line: String,
}

impl EngineOps {
    /// Whether a file name matches one of `patterns`, each with at most one `*`.
    pub fn matches(patterns: &[String], name: &str) -> bool {
        patterns.iter().any(|p| match p.split_once('*') {
            Some((pre, post)) => {
                name.len() >= pre.len() + post.len()
                    && name.starts_with(pre)
                    && name.ends_with(post)
            }
            None => name == p,
        })
    }
}

/// Where a project configures the tool, looked for from the directory up to the repository's
/// root, as the tool does.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ToolConfig {
    /// Where the tool reads its settings, in its order: the first that holds is the project's
    /// (ruff: `.ruff.toml`, `ruff.toml`, `pyproject.toml`'s `[tool.ruff]`; pytest: `pytest.ini`,
    /// …, `pyproject.toml`'s `[tool.pytest]`, `setup.cfg`'s `[tool:pytest]`).
    #[schemars(length(min = 1))]
    pub places: Vec<ConfigPlace>,
    /// The tool's own files name its tables without the shared file's prefix (`[rules]` in
    /// `ty.toml`, `[tool.ty.rules]` in `pyproject.toml`): a snippet shown for one of them drops it.
    #[serde(default)]
    pub unprefixed: bool,
}

/// A place of a tool's settings: a file (the tool's own: it holds whenever it exists), or its INI
/// `section` or TOML `table` (dotted) in a shared file; `always`: the file is the tool's config
/// whether or not it has the section; `ends_search`: the file found without its table ends the
/// search (the tool reads no file above it).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConfigPlace {
    /// The file's name (`ruff.toml`, `pyproject.toml`).
    #[schemars(length(min = 1))]
    pub file: String,
    /// The INI section holding the settings (`pytest`, `tool:pytest`).
    #[serde(default)]
    #[schemars(length(min = 1))]
    pub section: Option<String>,
    /// The dotted TOML table holding the settings (`tool.ruff`).
    #[serde(default)]
    #[schemars(length(min = 1))]
    pub table: Option<String>,
    /// `true`: the file is the tool's config whether or not it has the section or table.
    #[serde(default)]
    pub always: bool,
    /// `true`: the file found without its table ends the search upward.
    #[serde(default)]
    pub ends_search: bool,
}

/// The format of a tool's config file, and of its rules' snippets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ConfigFormat {
    /// TOML; a snippet is a table under the shared file's prefix (`[tool.ruff.lint] …`).
    Toml,
    /// JSON (or JSONC); a snippet is the members of the top object (`"rules": {…}`).
    Json,
    /// An ESLint flat config: JavaScript exporting an array of config objects, each written as
    /// JSON; a snippet is the members of one object (`"rules": {…}`).
    EslintFlat,
}

/// How the project rules' settings reach the tool (§11.1): Forge's own file of them, which the
/// project's config includes, or, for a tool that includes no other file, the keys Forge owns in
/// the project's config.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForgeConfig {
    /// The format of the tool's config and of its rules' snippets.
    pub format: ConfigFormat,
    /// TOML: the snippets' table holding the tool's settings (`tool.ruff`); Forge's file and the
    /// tool's own files hold them at the top.
    #[serde(default)]
    pub table: Option<String>,
    /// What Forge's file starts with, in the tool's format, before the rules' snippets
    /// (ruff's classic rule set, named so a release's defaults do not change what is checked).
    #[serde(default)]
    pub base: Option<String>,
    /// How the project's config includes Forge's file `.forge/tools/<file>`.
    #[serde(default)]
    pub include: Option<Include>,
    /// For a tool that includes no other file: the table of the project's config Forge writes
    /// each expected code into, at `level` (ty: `rules`, `"error"`).
    #[serde(default)]
    pub owned: Option<Owned>,
    /// Keys of the project's config that replace, rather than add to, what the file it includes
    /// sets, each with the key that adds instead (ruff: `lint.select` → `lint.extend-select`):
    /// apply names the change, as the project's own config decides.
    #[serde(default)]
    pub replaces: IndexMap<String, String>,
    /// The project config Forge creates in a directory where the tool is used and configured
    /// nowhere (`ruff.toml`, `biome.json`).
    #[schemars(length(min = 1))]
    pub create: String,
    /// The option that makes the tool read another config, which Forge's runs pass with this
    /// person's file of their own rules' settings, `.forge/local/tools/<file>` (§11.1: ruff
    /// `--config`, ty `--config-file`); none: the tool takes no local layer.
    #[serde(default)]
    pub local_arg: Option<String>,
    /// The environment variable the tool reads that config's path from: set in the agent's
    /// session, so its plain run of the tool agrees with Forge's (`TY_CONFIG_FILE`).
    #[serde(default)]
    pub local_env: Option<String>,
}

impl ForgeConfig {
    /// The name of Forge's files of the tool's settings, below `.forge/tools/` and
    /// `.forge/local/tools/`: the included file's, else the config the tool reads (`ty.toml`).
    pub fn file(&self) -> &str {
        self.include
            .as_ref()
            .map_or(self.create.as_str(), |i| i.file.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Include {
    /// The name of Forge's file below `.forge/tools/` (`ruff.toml`, `biome.json`).
    #[schemars(length(min = 1))]
    pub file: String,
    /// The key of the project's config that names it, at the top of the tool's settings
    /// (`extend`, `extends`); none for an ESLint flat config (an import and a spread).
    #[serde(default)]
    pub key: Option<String>,
    /// The key holds a list of files (Biome's and oxlint's `extends`); a single file otherwise.
    #[serde(default)]
    pub list: bool,
    /// The path names a file relative to the config's directory with a leading `./` (tsconfig,
    /// Biome).
    #[serde(default)]
    pub dot: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Owned {
    /// The table below the tool's settings holding one key per code (`rules`).
    #[schemars(length(min = 1))]
    pub table: String,
    /// The value each code is set to, as written in the file (`"error"`).
    #[schemars(length(min = 1))]
    pub level: String,
}

/// How an audit hands an example to the tool.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum AuditExample {
    /// On stdin, with its path as the operation's argument.
    Stdin,
    /// Written as one file, its path the argument.
    File,
    /// Written as files (one, or a fixture of several), their paths the arguments.
    Files,
    /// Written as one file and named by a config Forge writes beside it (tsc's, extending the
    /// project's), the config's path the argument.
    Config(ExampleConfig),
}

/// The config an audit writes for its example: `file`, its name (`{stem}`: a name of the
/// example's own, so examples run side by side), and `text`, its content (`{file}`: the
/// example's path, relative to the config).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExampleConfig {
    /// The config's file name, `{stem}` a name of the example's own (`tsconfig.{stem}.json`).
    #[schemars(length(min = 1))]
    pub file: String,
    /// The config's text, `{file}` the example's path relative to it.
    pub text: String,
}

/// How an audit reads the tool's output (§11.2): the diagnostics, each a `code` and a `level`,
/// read as a check's findings are (§16.5): lines matched by `read`'s patterns, or a JSON
/// document's items and fields. Without `severity` every diagnostic is an error; a diagnostic
/// that is advice under it is a warning.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AuditRead {
    /// `lines` (the default) or `json`.
    #[serde(default)]
    pub format: crate::reader::ReaderFormat,
    /// With `format: json`: where the diagnostics are and their fields (`code`, `level`).
    #[serde(default)]
    pub json: Option<crate::reader::JsonRead>,
    /// Line patterns whose groups give each diagnostic's `code` and `level`.
    #[serde(default)]
    pub read: Vec<crate::reader::LinePattern>,
    /// Which levels are errors and which warnings.
    #[serde(default)]
    pub severity: Option<crate::reader::Severity>,
    /// A diagnostic whose `on` matches says the example could not be judged (it does not
    /// parse): the audit is skipped with `says`.
    #[serde(default)]
    pub skips: Vec<AuditSkip>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AuditSkip {
    /// The text the pattern is matched on, from the diagnostic's fields (`"{fatal}"`).
    pub on: String,
    /// A regular expression on that text.
    pub pattern: String,
    /// The note the skipped audit gives (`{tool}`, `{message}`).
    pub says: String,
}

impl AuditRead {
    fn check(&self) -> Result<(), String> {
        use crate::reader::ReaderFormat;
        let json = self.format == ReaderFormat::Json;
        if json != self.json.is_some() {
            return Err("audit.report: format: json and json go together".into());
        }
        if self.format == ReaderFormat::Annotations {
            return Err("audit.report: lines or json".into());
        }
        if !json && self.read.is_empty() {
            return Err("audit.report: lines need read".into());
        }
        if let Some(j) = &self.json {
            crate::reader::check_json(j).map_err(|e| format!("audit.report: {e}"))?;
        }
        for p in self
            .read
            .iter()
            .map(|p| &p.pattern)
            .chain(self.skips.iter().map(|s| &s.pattern))
        {
            regex::Regex::new(p).map_err(|e| format!("audit.report: {p:?} does not parse: {e}"))?;
        }
        Ok(())
    }
}

/// Where a diagnostic a pack switches off (`tool_off`, §5.2) is written off in the tool's
/// config, by `forge init`: in the init templates named one of `files`, the value `value` at the
/// key path `path`, whose `{1}`, `{2}` … are the parts of the diagnostic's name split at `/`
/// (`lint/style/useImportType`: `{2}` is `style`), or, when `expects` has groups, its groups
/// (`^([a-z]+)\(([a-z-]+)\)$` on `typescript(consistent-type-imports)`: `{1}` is `typescript`).
/// A name must match `expects`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SwitchOff {
    /// A regular expression a diagnostic's name matches.
    pub expects: String,
    /// The init templates the diagnostic is written off in (`[biome.json, biome.jsonc]`).
    #[schemars(length(min = 1))]
    pub files: Vec<String>,
    /// The key path, `{1}`, `{2}` … the name's parts, or the groups of `expects` when it has
    /// some (`[linter, rules, "{2}", "{3}"]`).
    #[schemars(length(min = 1))]
    pub path: Vec<String>,
    /// The value written there (`"off"`).
    pub value: serde_json::Value,
}

impl SwitchOff {
    /// The key path of `name` (`None`: a part it names is missing, or `expects` has groups and
    /// does not match it).
    pub fn path_of(&self, name: &str) -> Option<Vec<String>> {
        let re = regex::Regex::new(&self.expects).ok()?;
        let parts: Vec<&str> = if re.captures_len() > 1 {
            let c = re.captures(name)?;
            c.iter()
                .skip(1)
                .map(|g| g.map_or("", |m| m.as_str()))
                .collect()
        } else {
            name.split('/').collect()
        };
        self.path
            .iter()
            .map(|seg| {
                let mut out = seg.clone();
                for (i, p) in parts.iter().enumerate() {
                    out = out.replace(&format!("{{{}}}", i + 1), p);
                }
                (!out.contains('{')).then_some(out)
            })
            .collect()
    }
}

/// Dependencies that place the tool: its package, by ecosystem id (§5.3).
pub type PlaceDeps = IndexMap<String, String>;

/// Source files without a packaging file of their own (a directory of scripts).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlaceSources {
    /// Globs of the source files (`["**/*.py"]`).
    pub files: Vec<String>,
    /// Packaging files: a directory with one of them is placed by it, not by its sources.
    pub without: Vec<String>,
}

/// Where an audited tool applies: a directory with one of `files`, `sources` or a dependency
/// on the tool (`deps`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AuditPlaces {
    /// The tool's config files: a directory holding one is a place (`[ruff.toml, pyproject.toml]`).
    #[serde(default)]
    pub files: Vec<String>,
    /// Source files that make a place without a packaging file.
    #[serde(default)]
    pub sources: Option<PlaceSources>,
    /// A directory declaring the tool's package is a place (`{pypi: ruff}`).
    #[serde(default)]
    pub deps: PlaceDeps,
}

/// When Forge's copy of a tool is on the agent's PATH: every fact has one of its values.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SessionPath {
    /// Facts of the repository root and their values (`{python.pm: [uv, pyproject, none]}`).
    pub facts: IndexMap<String, Vec<String>>,
}

impl SessionPath {
    /// Whether the facts hold.
    pub fn holds(&self, facts: &std::collections::BTreeMap<String, String>) -> bool {
        self.facts
            .iter()
            .all(|(name, want)| facts.get(name).is_some_and(|v| want.contains(v)))
    }
}

/// The audit of a `tool` target (§11): the tool run on the rule's examples.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Audit {
    /// The operation run on each example (`lint-json-stdin`).
    pub op: String,
    /// How the example is handed to the tool: `stdin`, `file`, `files` or `config: {file, text}`.
    pub example: AuditExample,
    /// How the tool's output is read into diagnostics.
    pub report: AuditRead,
    /// Why a rule is not enforced when the project's config does not report its code.
    pub unsatisfied: String,
    /// Where the tool applies: the directories whose config is audited.
    pub places: AuditPlaces,
    /// How the config the tool runs with says a code is on (§11): a rule without examples is
    /// audited by it.
    #[serde(default)]
    pub effective: Option<Effective>,
}

/// The config the tool runs with: printed by an operation, or read by Forge from the project's
/// config and the files it includes (the adapter's `forge_config.include`), and where each code's
/// level is in it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Effective {
    /// The operation that prints it (`{args}`: an empty file of the rule's scope, which Forge
    /// writes); absent: Forge reads the files.
    #[serde(default)]
    pub op: Option<String>,
    /// The operation prints text: the codes on are those `code` captures (its `code` group) on
    /// the lines after the one starting `after`, up to the one starting `until`.
    #[serde(default)]
    pub text: Option<EffectiveText>,
    /// The config is JSON (TOML read as JSON): where a code's level is, by the code's form.
    #[serde(default)]
    pub at: Vec<CodeAt>,
    /// The levels at which a code is on and blocks (`error`, `deny`, `2`); a list's first item
    /// and an object's `level` are read as the level.
    #[serde(default)]
    pub on: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EffectiveText {
    pub after: String,
    pub until: String,
    pub code: String,
}

/// A form of code (`code`, a pattern; its named groups fill the pointers), and where its level
/// is: JSON pointers tried in order, the first present decides (`/linter/rules/{group}/{name}`,
/// then the group's own level).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CodeAt {
    pub code: String,
    #[schemars(length(min = 1))]
    pub pointers: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Adapter {
    /// The tool's name, equal to the file's (`ruff`).
    pub tool: String,
    /// Forge's pinned release (`"0.0.86"`), run from Forge's tool cache; never asked of the binary.
    #[serde(default)]
    pub pinned: Option<String>,
    /// A project tool's fallback: Forge's pinned release, run where the project does not
    /// configure the tool, with Forge's config (ruff, §11.2).
    #[serde(default)]
    pub fallback: Option<String>,
    /// The newest release it is proven on (required with ranges).
    #[serde(default)]
    pub verified: String,
    /// Where the tool comes from: `project` (the default), `path` or `pinned`.
    #[serde(default)]
    pub runner: Runner,
    /// It runs on Node's runtime only: a launcher with a runtime of its own runs it through its
    /// `node_run` (Playwright's test runner under bun's runtime exits 0 having run nothing).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub node: bool,
    /// The ecosystem whose project environment it is installed in (§16.2: `pypi`, the
    /// project's Python environment: the active virtualenv, `.venv`, `PATH`; a declared tool it
    /// lacks runs through uv).
    #[serde(default)]
    pub environment: Option<Ecosystem>,
    /// Its package, by ecosystem id: the dependency a project declares it as, and for a pinned
    /// tool, what runs it where Forge's tool cache is not given (`pypi`: uvx).
    #[serde(default)]
    pub packages: IndexMap<String, String>,
    /// The names it is found as on `PATH`, in order (default: its name).
    #[serde(default)]
    pub path_names: Vec<String>,
    /// How a check command names it: `word` (the default), `command` or `forge-do`.
    #[serde(default)]
    pub named: Named,
    /// The builtin calls that run it (`forge_lock npm`), which do not name it.
    #[serde(default)]
    pub run_by: Vec<String>,
    /// How it is named to the person when missing (default: its name, or its pick's).
    #[serde(default)]
    pub label: Option<String>,
    /// `found` (the default) or `covered`: it counts as installed only when a range covers its version.
    #[serde(default)]
    pub present: Present,
    /// The tools that drive the check in its place, the first whose conditions hold; else it.
    #[serde(default)]
    pub pick: Vec<Pick>,
    /// The arguments that print its version (default `--version`; `"version --client"`).
    #[serde(default)]
    pub version_args: Option<String>,
    /// The version is a CLI plugin's (`docker compose version`): the plugin is installed,
    /// upgraded or removed without the executable changing, so the version is asked on each run,
    /// never cached by the executable.
    #[serde(default)]
    pub plugin: bool,
    /// A regular expression recognising a check command that runs the tool itself, when not just its name (bun's package-manager commands).
    #[serde(default)]
    pub direct: Option<String>,
    /// Absent only for a tool without operations.
    #[serde(default)]
    pub usage: Option<Usage>,
    /// Empty for a tool Forge finds and reports but drives no operation of (`python`).
    #[serde(default)]
    pub ranges: Vec<Range>,
    /// The history of the rule codes Forge's rules expect, and the operation listing the release's rules.
    #[serde(default)]
    pub codes: Option<Codes>,
    /// The operations the running types engine settles for a change, without starting the tool (§15.8).
    #[serde(default)]
    pub engine: Option<EngineOps>,
    /// Where a project configures the tool, in the tool's order.
    #[serde(default)]
    pub config: Option<ToolConfig>,
    /// How the project rules' settings reach the tool through the project's config (§11.1).
    #[serde(default)]
    pub forge_config: Option<ForgeConfig>,
    /// How a pack switches one of its diagnostics off (`tool_off`, §5.2): where `forge init`
    /// writes it.
    #[serde(default)]
    pub switch_off: Option<SwitchOff>,
    /// How a `tool` target is audited (§11); only a tool with one can be a `tool` target's.
    #[serde(default)]
    pub audit: Option<Audit>,
    /// The types engine's server it is (§15): which engine, how it starts, what its pack's code
    /// asks it with. Only a built-in adapter's.
    #[serde(default)]
    pub types_engine: Option<crate::types_engine::TypesEngine>,
    /// Forge's own copy of the tool goes on the agent's PATH at session start where the
    /// repository root's facts hold (§8.2, §17): `{facts: {<fact>: [value]}}`.
    #[serde(default)]
    pub session_path: Option<SessionPath>,
    /// The grammar of its commands, by command name (§9.7).
    #[serde(default)]
    pub commands: IndexMap<String, crate::cli::Cli>,
    /// How an operation's output becomes a check's findings, by operation (§16.5).
    #[serde(default)]
    pub findings: IndexMap<String, crate::reader::Reader>,
    /// How its output names files and failures where a check reads it as diagnostics (§16.5).
    #[serde(default)]
    pub diagnostics: Option<crate::diagnostics::Diagnostics>,
    /// Where Forge's pinned copy comes from (§17): a built-in adapter's only.
    #[serde(default)]
    pub provision: Option<crate::provision::Provision>,
    /// The tool is an MCP server every session of a project gets (§17.8): a built-in adapter's
    /// only, with its `provision`.
    #[serde(default)]
    pub mcp: Option<crate::mcp::Mcp>,
    /// How Forge's language-server hub runs it for an MCP server's language (§17.8). Only a
    /// built-in adapter's.
    #[serde(default)]
    pub lsp: Option<crate::mcp::Lsp>,
    /// Where it was loaded from (`packs/python/adapters/ruff.yaml`).
    #[serde(skip)]
    pub file: String,
}

/// What a version of a tool does for an operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpLookup {
    /// The arguments after the tool's name.
    Args(String),
    /// Its range cannot; `need`: the first version at or after it that can.
    Cannot { need: Option<String> },
    /// No range covers the version; `first`: the oldest one covered.
    NotCovered { first: String },
}

/// Compares versions by their first three numbers (`forge_version_lt`).
pub use crate::version::compare as cmp_version;

impl Adapter {
    /// Its package in the ecosystem whose environment it is installed in.
    pub fn environment_package(&self) -> Option<&str> {
        self.packages
            .get(self.environment.as_ref()?.as_str())
            .map(String::as_str)
    }

    /// The built-in adapter of `tool`.
    pub fn builtin(tool: &str) -> Option<Arc<Adapter>> {
        builtin_adapter(tool)
    }

    /// Whether Forge drives operations of it (a tool without ranges is only found and reported).
    pub fn adapted(&self) -> bool {
        !self.ranges.is_empty()
    }

    /// Whether it is a tool Forge runs or finds (operations, or an environment), not only the
    /// grammar of commands.
    pub fn is_tool(&self) -> bool {
        self.adapted() || self.environment.is_some()
    }

    /// How `version` does `op`.
    pub fn lookup(&self, version: &str, op: &str) -> OpLookup {
        let first = self
            .ranges
            .iter()
            .map(|r| r.from.as_str())
            .min_by(|a, b| cmp_version(a, b))
            .unwrap_or("0")
            .to_string();
        let below = |r: &Range| {
            r.to.as_deref()
                .is_none_or(|to| cmp_version(version, to) == Ordering::Less)
        };
        let covering = self
            .ranges
            .iter()
            .find(|r| below(r) && cmp_version(version, &r.from) != Ordering::Less);
        let Some(range) = covering else {
            return OpLookup::NotCovered { first };
        };
        match range.ops.get(op) {
            Some(Some(args)) => OpLookup::Args(args.clone()),
            _ => {
                let need = self
                    .ranges
                    .iter()
                    .filter(|r| below(r) && matches!(r.ops.get(op), Some(Some(_))))
                    .map(|r| r.from.clone())
                    .min_by(|a, b| cmp_version(a, b));
                OpLookup::Cannot { need }
            }
        }
    }

    /// Whether a range covers `version`.
    pub fn covers(&self, version: &str) -> bool {
        !matches!(self.lookup(version, ""), OpLookup::NotCovered { .. })
    }

    /// The operations any range has.
    pub fn ops(&self) -> Vec<String> {
        let mut ops: Vec<String> = self
            .ranges
            .iter()
            .flat_map(|r| r.ops.keys().cloned())
            .collect();
        ops.sort();
        ops.dedup();
        ops
    }

    pub fn version_args(&self) -> &str {
        self.version_args.as_deref().unwrap_or("--version")
    }

    /// The names it is found as on `PATH`.
    pub fn path_names(&self) -> Vec<&str> {
        if self.path_names.is_empty() {
            vec![self.tool.as_str()]
        } else {
            self.path_names.iter().map(String::as_str).collect()
        }
    }

    /// What is wrong with it beyond its fields' types: ranges oldest first without gaps, the
    /// last one open, a usage pattern, `verified`, the engine's operations its own.
    pub fn check(&self) -> Result<(), String> {
        if let Some(d) = &self.diagnostics {
            d.check()?;
        }
        if let Some(o) = &self.switch_off {
            regex::Regex::new(&o.expects)
                .map_err(|e| format!("switch_off: expects {:?} does not parse: {e}", o.expects))?;
        }
        for (name, cli) in &self.commands {
            cli.check(name).map_err(|e| format!("commands: {e}"))?;
        }
        if let Some(m) = &self.mcp {
            if self
                .provision
                .as_ref()
                .and_then(|p| p.package.as_ref())
                .is_none()
            {
                return Err(
                    "mcp: the server is a package Forge provisions (provision: package)".into(),
                );
            }
            m.check()?;
        }
        if let Some(p) = &self.provision {
            p.check(self.pinned.as_deref(), self.fallback.as_deref())?;
            if let Some(k) = &p.package
                && let Some(own) = self.packages.get(k.from.as_str())
                && &k.name != own
            {
                return Err(format!(
                    "provision: package {} is not its {} package {own}",
                    k.name, k.from
                ));
            }
        }
        if let Some(p) = self
            .config
            .iter()
            .flat_map(|c| &c.places)
            .find(|p| p.section.is_some() && p.table.is_some())
        {
            return Err(format!("config: {}: a section or a table", p.file));
        }
        if let Some(l) = &self.lsp {
            match &l.server {
                None if l.run.is_empty() => return Err("lsp: run, or a server".into()),
                Some(_) if !l.run.is_empty() => return Err("lsp: run, or a server".into()),
                Some(name) => {
                    let s = self
                        .types_engine
                        .iter()
                        .flat_map(|t| &t.servers)
                        .find(|s| s.name == *name)
                        .ok_or_else(|| format!("lsp: server {name} is no types_engine server"))?;
                    if !matches!(s.run.as_slice(), [crate::types_engine::Run::Pinned(_)]) {
                        return Err(format!("lsp: server {name} does not run the pinned tool"));
                    }
                }
                None => {}
            }
        }
        if let Some(p) = self
            .config
            .iter()
            .flat_map(|c| &c.places)
            .find(|p| p.ends_search && p.table.is_none())
        {
            return Err(format!("config: {}: ends_search is a table's", p.file));
        }
        for p in &self.pick {
            if p.files.is_empty() && p.missing.is_none() {
                return Err(format!("pick {}: it needs files or missing", p.tool));
            }
            if p.contains.is_some() && p.files.is_empty() {
                return Err(format!("pick {}: contains needs files", p.tool));
            }
        }
        if self.ranges.is_empty() {
            if !self.findings.is_empty() {
                return Err("findings: a tool without operations".into());
            }
            return Ok(());
        }
        if self.verified.is_empty() {
            return Err("verified: required with ranges".into());
        }
        for w in self.ranges.windows(2) {
            if w[0].to.as_deref() != Some(w[1].from.as_str()) {
                return Err(format!(
                    "ranges: {} does not end where {} starts",
                    w[0].from, w[1].from
                ));
            }
        }
        if self.ranges.last().is_some_and(|r| r.to.is_some()) {
            return Err("ranges: the last range is open (no `to`)".into());
        }
        let ops = self.ops();
        for op in self.engine.iter().flat_map(|e| &e.ops) {
            if !ops.contains(op) {
                return Err(format!("engine: operation {op} is not one of the tool's"));
            }
        }
        if let Some(a) = &self.audit {
            if !ops.contains(&a.op) {
                return Err(format!(
                    "audit: operation {} is not one of the tool's",
                    a.op
                ));
            }
            a.report.check()?;
            if let Some(op) = a.effective.as_ref().and_then(|e| e.op.as_ref())
                && !ops.contains(op)
            {
                return Err(format!(
                    "audit: effective: operation {op} is not one of the tool's"
                ));
            }
        }
        for (op, reader) in &self.findings {
            if !ops.contains(op) {
                return Err(format!("findings: operation {op} is not one of the tool's"));
            }
            let words: Vec<&str> = self
                .ranges
                .iter()
                .filter_map(|r| r.ops.get(op).and_then(|w| w.as_deref()))
                .collect();
            reader.check(op, &words, &ops)?;
        }
        Ok(())
    }
}

/// Parses an adapter file (`shown`: where it is, for errors and [`Adapter::file`]), named after
/// its tool.
pub fn parse(text: &str, shown: &str) -> Result<Adapter, LoadError> {
    let err = |kind, message: String| LoadError {
        file: shown.to_string(),
        kind,
        message,
    };
    let parsed =
        crate::yaml::parse_strict(text).map_err(|e| err(ErrorKind::Yaml, e.to_string()))?;
    let mut a: Adapter = serde_json::from_value(parsed.value)
        .map_err(|e| err(ErrorKind::Schema, format!("invalid adapter: {e}")))?;
    let stem = shown
        .rsplit('/')
        .next()
        .unwrap_or(shown)
        .trim_end_matches(".yaml");
    if a.tool != stem {
        return Err(err(
            ErrorKind::Layout,
            format!("holds the adapter of {}; name it {}.yaml", a.tool, a.tool),
        ));
    }
    a.check()
        .map_err(|e| err(ErrorKind::Schema, format!("invalid adapter: {e}")))?;
    if let Some(p) = &a.session_path {
        let known = crate::validate::builtin_facts();
        for (name, want) in &p.facts {
            let bad = match known.get(name) {
                None => Some(format!("session_path names unknown fact {name}")),
                Some(vs) => want
                    .iter()
                    .find(|v| !vs.contains(v))
                    .map(|v| format!("session_path: fact {name} has no value {v:?}")),
            };
            if let Some(m) = bad {
                return Err(err(ErrorKind::Schema, format!("invalid adapter: {m}")));
            }
        }
    }
    a.file = shown.to_string();
    Ok(a)
}

/// A built-in adapter as `build.rs` read it, without parsing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltinAdapter {
    pub tool: &'static str,
    /// Below `packs/`.
    pub path: &'static str,
    /// The pattern of a check command that runs it itself (§16.1), when not its name.
    pub direct: Option<&'static str>,
    /// `project`, `path` or `pinned`.
    pub runner: &'static str,
    /// `word` or `command`.
    pub named: &'static str,
    pub run_by: &'static [&'static str],
    /// It has operations (ranges).
    pub adapted: bool,
    /// It audits tool targets.
    pub audit: bool,
    /// The types engine it serves (its `types_engine.engine`).
    pub types_engine: Option<&'static str>,
    /// Its `types_engine` section as JSON.
    pub types: Option<&'static str>,
    /// It has a `session_path`.
    pub session_path: bool,
    /// A tool Forge runs or finds (ranges or an environment), not only commands' grammar.
    /// It has a `pick`.
    pub pick: bool,
    pub is_tool: bool,
    /// Its `diagnostics`, as JSON.
    pub diagnostics: Option<&'static str>,
    /// Its `mcp` server's name, and the section as JSON.
    pub mcp_server: Option<&'static str>,
    pub mcp: Option<&'static str>,
}

include!(concat!(env!("OUT_DIR"), "/adapters.rs"));

/// The built-in adapters, by tool name.
pub fn builtin_index() -> &'static [BuiltinAdapter] {
    BUILTIN_ADAPTERS
}

fn builtin_adapter(tool: &str) -> Option<Arc<Adapter>> {
    static PARSED: LazyLock<Mutex<HashMap<String, Arc<Adapter>>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    if let Some(a) = PARSED.lock().ok()?.get(tool) {
        return Some(a.clone());
    }
    let entry = BUILTIN_ADAPTERS.iter().find(|b| b.tool == tool)?;
    let text = std::str::from_utf8(crate::builtin_file(entry.path)?).ok()?;
    let a = Arc::new(parse(text, &format!("packs/{}", entry.path)).ok()?);
    PARSED.lock().ok()?.insert(tool.to_string(), a.clone());
    Some(a)
}

/// One tool as the registry knows it, without parsing its adapter when it is a built-in one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolEntry {
    pub tool: String,
    pub runner: Runner,
    pub named: Named,
    pub run_by: Vec<String>,
    pub adapted: bool,
    pub direct: Option<String>,
    pub audit: bool,
    pub session_path: bool,
    /// It has a `pick` (another tool may drive its checks).
    pub pick: bool,
}

impl ToolEntry {
    fn of_builtin(b: &BuiltinAdapter) -> ToolEntry {
        ToolEntry {
            tool: b.tool.to_string(),
            runner: match b.runner {
                "path" => Runner::Path,
                "pinned" => Runner::Pinned,
                _ => Runner::Project,
            },
            named: match b.named {
                "command" => Named::Command,
                "forge-do" => Named::ForgeDo,
                _ => Named::Word,
            },
            run_by: b.run_by.iter().map(|s| s.to_string()).collect(),
            adapted: b.adapted,
            direct: b.direct.map(str::to_string),
            audit: b.audit,
            session_path: b.session_path,
            pick: b.pick,
        }
    }

    fn of(a: &Adapter) -> ToolEntry {
        ToolEntry {
            tool: a.tool.clone(),
            runner: a.runner,
            named: a.named,
            run_by: a.run_by.clone(),
            adapted: a.adapted(),
            direct: a.direct.clone(),
            audit: a.audit.is_some(),
            session_path: a.session_path.is_some(),
            pick: !a.pick.is_empty(),
        }
    }
}

/// The adapters of a repository: the built-in packs', then its local packs' and its own
/// (`.forge/adapters/`), which replace a pack's.
#[derive(Debug, Clone, Default)]
pub struct Adapters {
    /// The local adapters, by tool.
    local: IndexMap<String, Arc<Adapter>>,
    /// Why the repository's local adapters could not be read (they are then left out).
    error: Option<LoadError>,
}

impl Adapters {
    /// The built-in adapters alone.
    pub fn builtin() -> Arc<Adapters> {
        static BUILTIN: LazyLock<Arc<Adapters>> = LazyLock::new(|| Arc::new(Adapters::default()));
        BUILTIN.clone()
    }

    /// The adapters of `repo`, read once per process; local adapters that cannot be read are
    /// left out and their error kept ([`Adapters::error`]).
    pub fn of(repo: &Path) -> Arc<Adapters> {
        static BY_REPO: LazyLock<Mutex<HashMap<PathBuf, Arc<Adapters>>>> =
            LazyLock::new(|| Mutex::new(HashMap::new()));
        if let Some(a) = BY_REPO.lock().ok().and_then(|m| m.get(repo).cloned()) {
            return a;
        }
        let a = Arc::new(Adapters::load(repo).unwrap_or_else(|e| Adapters {
            local: IndexMap::new(),
            error: Some(e),
        }));
        if let Ok(mut m) = BY_REPO.lock() {
            m.insert(repo.to_path_buf(), a.clone());
        }
        a
    }

    /// The adapters of `repo`: the built-in ones, its local packs' and `.forge/adapters/`.
    pub fn load(repo: &Path) -> Result<Adapters, LoadError> {
        let mut local: IndexMap<String, Arc<Adapter>> = IndexMap::new();
        let packs = Disk(repo.join(crate::LOCAL_PACKS_DIR));
        let packs_shown = format!("{}/", crate::LOCAL_PACKS_DIR);
        for rel in pack_adapter_files(&packs) {
            let shown = format!("{packs_shown}{rel}");
            let a = read_adapter(&packs, &rel, &shown)?;
            let taken = local
                .get(&a.tool)
                .map(|o| o.file.clone())
                .or_else(|| builtin_entry(&a.tool).map(|b| format!("packs/{}", b.path)));
            if let Some(other) = taken {
                return Err(LoadError {
                    file: shown,
                    kind: ErrorKind::Layout,
                    message: format!(
                        "adapter {} is also {other}'s; replace an adapter in {LOCAL_ADAPTERS_DIR}/",
                        a.tool
                    ),
                });
            }
            check_pins(&a, &shown)?;
            // a command another adapter's grammar covers is replaced in .forge/adapters/
            for name in a.commands.keys() {
                let other = crate::cli::builtin_index()
                    .iter()
                    .find(|b| b.name == name)
                    .map(|b| b.tool.to_string())
                    .or_else(|| {
                        local
                            .values()
                            .find(|o| o.commands.contains_key(name))
                            .map(|o| o.tool.clone())
                    });
                if let Some(other) = other {
                    return Err(LoadError {
                        file: shown,
                        kind: ErrorKind::Layout,
                        message: format!(
                            "command {name} is also adapter {other}'s; replace that adapter in {LOCAL_ADAPTERS_DIR}/"
                        ),
                    });
                }
            }
            local.insert(a.tool.clone(), Arc::new(a));
        }
        let own = Disk(repo.join(LOCAL_ADAPTERS_DIR));
        for (f, is_dir) in own.list("").unwrap_or_default() {
            if is_dir || !f.ends_with(".yaml") {
                continue;
            }
            let shown = format!("{LOCAL_ADAPTERS_DIR}/{f}");
            let a = read_adapter(&own, &f, &shown)?;
            check_pins(&a, &shown)?;
            local.insert(a.tool.clone(), Arc::new(a));
        }
        // the facts their commands name are the repository's (its local packs' ecosystem data)
        if local.values().any(|a| !a.commands.is_empty()) {
            let vocab = crate::ecosystem::of(repo)?.fact_values();
            for a in local.values() {
                crate::validate::adapter_facts(a, &vocab).map_err(|message| LoadError {
                    file: a.file.clone(),
                    kind: ErrorKind::Schema,
                    message: format!("invalid adapter: {message}"),
                })?;
            }
        }
        Ok(Adapters { local, error: None })
    }

    /// Why the repository's local adapters were left out.
    pub fn error(&self) -> Option<&LoadError> {
        self.error.as_ref()
    }

    /// Whether only the built-in adapters are here.
    pub fn builtin_only(&self) -> bool {
        self.local.is_empty()
    }

    /// The local adapters (local packs' and `.forge/adapters/`).
    pub fn local_adapters(&self) -> impl Iterator<Item = &Arc<Adapter>> {
        self.local.values()
    }

    /// The adapter of `tool`: the project's, else a pack's.
    pub fn get(&self, tool: &str) -> Option<Arc<Adapter>> {
        match self.local.get(tool) {
            Some(a) => Some(a.clone()),
            None => builtin_adapter(tool),
        }
    }

    /// Every adapter, parsed, by tool name.
    pub fn all(&self) -> Result<Vec<Arc<Adapter>>, LoadError> {
        let mut out: Vec<Arc<Adapter>> = Vec::new();
        for b in BUILTIN_ADAPTERS {
            if self.local.contains_key(b.tool) {
                continue;
            }
            let text = crate::builtin_file(b.path)
                .and_then(|t| std::str::from_utf8(t).ok())
                .unwrap_or_default();
            let a = match builtin_adapter(b.tool) {
                Some(a) => a,
                // the error of the file
                None => Arc::new(parse(text, &format!("packs/{}", b.path))?),
            };
            out.push(a);
        }
        out.extend(self.local.values().cloned());
        out.sort_by(|a, b| a.tool.cmp(&b.tool));
        Ok(out)
    }

    /// Every tool, as the registry knows it, by tool name: adapters with only commands' grammar
    /// are left out.
    pub fn entries(&self) -> Vec<ToolEntry> {
        let mut out: Vec<ToolEntry> = BUILTIN_ADAPTERS
            .iter()
            .filter(|b| b.is_tool && !self.local.contains_key(b.tool))
            .map(ToolEntry::of_builtin)
            .collect();
        out.extend(
            self.local
                .values()
                .filter(|a| a.is_tool())
                .map(|a| ToolEntry::of(a)),
        );
        out.sort_by(|a, b| a.tool.cmp(&b.tool));
        out
    }

    /// The adapter serving the types engine of `lang` (§15), if any: a built-in one (a local
    /// adapter has no `types_engine`), unless a local adapter replaces its tool.
    pub fn types_engine(&self, lang: &str) -> Option<Arc<Adapter>> {
        BUILTIN_ADAPTERS
            .iter()
            .filter(|b| !self.local.contains_key(b.tool))
            .find(|b| b.types_engine == Some(lang))
            .and_then(|b| builtin_adapter(b.tool))
    }
}

/// The built-in adapter serving the types engine `engine`, and its section as JSON.
pub fn builtin_types_engine(engine: &str) -> Option<(&'static str, &'static str)> {
    BUILTIN_ADAPTERS
        .iter()
        .find(|b| b.types_engine == Some(engine))
        .and_then(|b| Some((b.tool, b.types?)))
}

fn builtin_entry(tool: &str) -> Option<&'static BuiltinAdapter> {
    BUILTIN_ADAPTERS.iter().find(|b| b.tool == tool)
}

fn read_adapter(tree: &dyn Tree, rel: &str, shown: &str) -> Result<Adapter, LoadError> {
    let bytes = tree
        .read(rel)
        .map_err(|e| LoadError {
            file: shown.to_string(),
            kind: ErrorKind::Io,
            message: e,
        })?
        .unwrap_or_default();
    let text = std::str::from_utf8(&bytes).map_err(|_| LoadError {
        file: shown.to_string(),
        kind: ErrorKind::Io,
        message: "not UTF-8".into(),
    })?;
    // a local adapter is validated against the adapter schema first (the built-in ones are, by
    // the test suite: a hook parses them without compiling the schema)
    let parsed = crate::yaml::parse_strict(text).map_err(|e| LoadError {
        file: shown.to_string(),
        kind: ErrorKind::Yaml,
        message: e.to_string(),
    })?;
    crate::schema::validate(crate::schema::Kind::Adapter, &parsed.value).map_err(|e| {
        LoadError {
            file: shown.to_string(),
            kind: ErrorKind::Schema,
            message: e,
        }
    })?;
    parse(text, shown)
}

/// A local adapter pins nothing of its own: Forge provisions only the releases the built-in
/// adapters' `provision` pins (§17), so it has no `provision` and keeps their `pinned`.
fn check_pins(a: &Adapter, shown: &str) -> Result<(), LoadError> {
    if a.lsp.is_some() {
        return Err(LoadError {
            file: shown.to_string(),
            kind: ErrorKind::Schema,
            message: format!(
                "invalid adapter: {} has an lsp section; Forge's hub runs only its built-in packs' servers (§17.8)",
                a.tool
            ),
        });
    }
    if a.types_engine.is_some() {
        return Err(LoadError {
            file: shown.to_string(),
            kind: ErrorKind::Schema,
            message: format!(
                "invalid adapter: {} has a types_engine section; the types engine runs only its built-in packs' servers, which their code asks (§15)",
                a.tool
            ),
        });
    }
    if a.mcp.is_some() {
        return Err(LoadError {
            file: shown.to_string(),
            kind: ErrorKind::Schema,
            message: format!(
                "invalid adapter: {} has an mcp section; Forge sets up only its built-in packs' MCP servers (§17.8)",
                a.tool
            ),
        });
    }
    if a.provision.is_some() {
        return Err(LoadError {
            file: shown.to_string(),
            kind: ErrorKind::Schema,
            message: format!(
                "invalid adapter: {} has a provision section; Forge downloads only what its built-in packs pin (§17)",
                a.tool
            ),
        });
    }
    let builtin = builtin_adapter(&a.tool);
    let same = |mine: &Option<String>, theirs: Option<&Option<String>>| {
        mine.is_none() || theirs.is_some_and(|t| t == mine)
    };
    let pinned_runner =
        a.runner != Runner::Pinned || builtin.as_ref().is_some_and(|b| b.runner == Runner::Pinned);
    if same(&a.pinned, builtin.as_ref().map(|b| &b.pinned))
        && same(&a.fallback, builtin.as_ref().map(|b| &b.fallback))
        && pinned_runner
    {
        return Ok(());
    }
    Err(LoadError {
        file: shown.to_string(),
        kind: ErrorKind::Schema,
        message: format!(
            "invalid adapter: {} pins a release Forge does not (§17: a local adapter keeps the built-in adapter's pinned, fallback and runner)",
            a.tool
        ),
    })
}

/// Every `adapters/*.yaml` of the packs in a tree (a pack is a directory with a `pack.yaml`),
/// in path order.
pub(crate) fn pack_adapter_files(tree: &dyn Tree) -> Vec<String> {
    let mut out = Vec::new();
    for dir in crate::tree::pack_dirs(tree) {
        let adapters = join(&dir, "adapters");
        for (f, is_dir) in tree.list(&adapters).unwrap_or_default() {
            if !is_dir && f.ends_with(".yaml") {
                out.push(join(&adapters, &f));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn off(expects: &str, path: &[&str]) -> SwitchOff {
        SwitchOff {
            expects: expects.into(),
            files: vec!["x.json".into()],
            path: path.iter().map(|s| s.to_string()).collect(),
            value: serde_json::json!("off"),
        }
    }

    #[test]
    fn a_switch_off_path_from_the_name_parts_or_the_groups() {
        // no group: the name's parts split at `/` (Biome's)
        let biome = off(
            "^lint/[a-zA-Z]+/[a-zA-Z]+$",
            &["linter", "rules", "{2}", "{3}"],
        );
        assert_eq!(
            biome.path_of("lint/style/useImportType"),
            Some(vec![
                "linter".into(),
                "rules".into(),
                "style".into(),
                "useImportType".into()
            ])
        );
        assert_eq!(biome.path_of("lint/style"), None);
        // groups: `expects`'s groups (oxlint's `<plugin>(<rule>)`)
        let oxlint = off(r"^(typescript|react)\(([a-z-]+)\)$", &["rules", "{1}/{2}"]);
        assert_eq!(
            oxlint.path_of("typescript(consistent-type-imports)"),
            Some(vec![
                "rules".into(),
                "typescript/consistent-type-imports".into()
            ])
        );
        assert_eq!(oxlint.path_of("next(no-img-element)"), None);
    }
}
