//! Offers (§3.5): the setup `forge apply` proposes to the person, as pack data. A pack's
//! `offers/<name>.yaml` (id `<pack>/<name>`; the directory's other files are the templates its
//! offers write) is one question: when it applies (`when`), what it proposes (the steps'
//! `what`, `why`), and what accepting does, in order: file edits in a few generic forms
//! (`toml`, `json`, `lines`, `yaml_items`, `template`, `tool_config`), commands (`run`, `tool`,
//! `add`), `delete`, and two named operations for config that is code or spread over several
//! files (`settings`, `test_runners`). A project's `.forge/offers/<name>.yaml` adds an offer or
//! replaces a pack's (by id), and `forge.yaml`'s `disable` turns one off.
//!
//! Texts are templates: `{files}` (the files the steps with that `what` edit), `{why}` (the
//! steps' reasons), `{from}` (the pack a `tool_config` template came from), `{settings}`,
//! `{file}`, `{added}`, `{setup}`, `{module}`.

use std::collections::BTreeMap;

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::{OneOrMany, Origin};

/// When an offer is asked: after Forge's files are written (`setup`, the default, which
/// `forge status` lists while it is open), or before they are planned (`plan`: what it writes
/// changes the plan, which is made again once it is accepted).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum OfferStage {
    #[default]
    Setup,
    Plan,
}

impl OfferStage {
    fn is_setup(&self) -> bool {
        *self == OfferStage::Setup
    }
}

/// One offer: its file as written plus what loading adds (file, hash, origin, pack).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "offer", extend("$id" = "forge:offer"))]
pub struct Offer {
    #[schemars(pattern(r"^[a-z][a-z0-9-]*(/[a-z][a-z0-9-]*)+$"))]
    pub id: String,
    /// Whose setup, for the person (`uv`, `test runner`).
    #[schemars(length(min = 1))]
    pub name: String,
    /// The order apply asks the offers in (lower first; then by id).
    pub order: u32,
    #[serde(default, skip_serializing_if = "OfferStage::is_setup")]
    pub stage: OfferStage,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<OfferWhen>,
    /// The reason in the question, with `{why}`: the applying steps' reasons. Without it, those
    /// reasons alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub why: Option<String>,
    /// What the person reads instead of the standard texts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texts: Option<OfferTexts>,
    #[schemars(length(min = 1))]
    pub steps: Vec<OfferStep>,
    // ---- added by the loader
    /// The offer file: below the built-in packs root, or relative to the repository.
    #[serde(default)]
    #[schemars(skip)]
    pub file: String,
    #[serde(default)]
    #[schemars(skip)]
    pub hash: String,
    #[serde(default)]
    #[schemars(skip)]
    pub origin: Origin,
    /// Pack id: the id without its last segment.
    #[serde(default)]
    #[schemars(skip)]
    pub pack: String,
}

/// The standard texts' replacements: `ask` (the question, `{what}`, `{why}`), `incomplete`
/// (without a terminal and without `--yes`), `done` (accepted: `{done}`, what the steps did).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OfferTexts {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub incomplete: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<String>,
}

/// Conditions on the repository and the plan, all holding. Paths are from the repository's
/// root.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OfferWhen {
    /// One of these rules is active.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
    /// One of these packs is active.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub packs: Vec<String>,
    /// Every named fact of the root has the value (or one of the values).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub facts: BTreeMap<String, OneOrMany<String>>,
    /// Each of these files exists.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// One of these files exists.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub any_files: Vec<String>,
    /// None of these exists.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub absent: Vec<String>,
    /// The repository has files of one of these roles (§15.4).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<String>,
    /// None of these dependencies is declared at the root.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lacks: Vec<DepName>,
    /// The root's manifest pins this package manager, in this version range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pins: Option<Pins>,
    /// The root's Compose files run a service the code depends on (§5.3).
    #[serde(default, skip_serializing_if = "is_false")]
    pub services: bool,
    /// The project does not configure this tool at its root (its adapter's `config`, §16).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unconfigured: Option<String>,
    /// (A step's.) Each of these earlier steps, by id, makes an edit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub after: Vec<String>,
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DepName {
    pub ecosystem: crate::model::Ecosystem,
    #[schemars(length(min = 1))]
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Pins {
    #[schemars(length(min = 1))]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

/// One step: its condition, exactly one action, and its texts. A step that has nothing to do
/// (an edit adding nothing) is left out; an offer none of whose steps applies is not made.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OfferStep {
    /// For a later step's `when.after`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<OfferWhen>,
    // ---- the action
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toml: Option<TomlKeys>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub json: Option<JsonKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<Lines>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yaml_items: Option<YamlItems>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<Template>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_config: Option<ToolConfig>,
    /// A command run in the repository (found on PATH).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1))]
    pub run: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<ToolOp>,
    /// A file deleted, when it exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delete: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub add: Option<AddDeps>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<SettingsOp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test_runners: Option<TestRunnersOp>,
    // ---- texts
    /// What it does, in the question and `forge status` (steps with the same `what` are said
    /// once, `{files}` naming all their files).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub what: Option<String>,
    /// `what` when the step creates its only file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub what_created: Option<String>,
    /// Why, in the question.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// An edit: what it added, as `<file>: added <added>` (none: `<file> created`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added: Option<String>,
    /// What it did, once done (a command; a file written, in place of `added`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<String>,
    /// A command: what to do when it failed, after its error.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed: Option<String>,
}

impl OfferStep {
    /// The actions it names (a valid step names one).
    pub fn actions(&self) -> usize {
        [
            self.toml.is_some(),
            self.json.is_some(),
            self.lines.is_some(),
            self.yaml_items.is_some(),
            self.template.is_some(),
            self.tool_config.is_some(),
            self.run.is_some(),
            self.tool.is_some(),
            self.delete.is_some(),
            self.add.is_some(),
            self.settings.is_some(),
            self.test_runners.is_some(),
        ]
        .into_iter()
        .filter(|b| *b)
        .count()
    }
}

/// Keys a TOML table lacks, as `key = value` lines (values as TOML text, a comment allowed)
/// under the table's header, else in a new table at the end; the file is created when absent.
/// A table written without its header (dotted keys, inline) gets nothing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TomlKeys {
    pub file: String,
    /// Dotted (`tool.uv`).
    pub table: String,
    #[schemars(length(min = 1))]
    pub keys: IndexMap<String, String>,
}

/// A top-level key a JSON object lacks, inserted first, its formatting kept; not where it has
/// one of `unless`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JsonKey {
    pub file: String,
    pub key: String,
    /// JSON text, written as it is.
    pub value: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unless: Vec<String>,
}

/// Lines a text file lacks, appended (after a blank line and `header`, when given); the file is
/// created when absent. A group adds nothing where the file matches its `unless`; the file
/// gets nothing where it matches `skip`. With `patterns` (ignore files), a line is had also
/// without a leading `/` or `**/`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Lines {
    /// The file; or, with `per`, each file of a role's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per: Option<PerRole>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skip: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub patterns: bool,
    #[schemars(length(min = 1))]
    pub groups: Vec<LineGroup>,
}

/// The file each file of `role` reads: the first of `first` that exists (`{path}`: the role
/// file's path, `{dir}`: its directory with a trailing `/`, empty at the root), else `otherwise`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PerRole {
    pub role: String,
    pub first: Vec<String>,
    pub otherwise: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LineGroup {
    #[schemars(length(min = 1))]
    pub add: Vec<String>,
    /// A regular expression on the file's text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unless: Option<String>,
}

/// Each item of a top-level YAML block list (`list:`) without `key` gets `block` (its lines
/// at the item's keys' indentation) after its last line. A file of another shape, or whose
/// result does not read back with `key` on every item, gets nothing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct YamlItems {
    pub file: String,
    pub list: String,
    pub key: String,
    pub block: String,
}

/// A file created from a template beside the offer file, where it does not exist.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Template {
    pub file: String,
    pub from: String,
}

/// A tool's config file created from the first active pack's `init/` template of that name,
/// with every active `tool:` target's snippet for the tool merged in (its adapter's
/// `own_config`, §16).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ToolConfig {
    pub tool: String,
    pub file: String,
}

/// An adapter's operation (§16) run in the repository.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ToolOp {
    pub name: String,
    pub op: String,
    /// The command as the person reads it.
    pub shown: String,
    /// Run only when this operation runs and fails (the state it checks is stale).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<String>,
    /// Done only when this file exists afterwards.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creates: Option<String>,
    /// The error said is the last line starting with `error` (stderr, then stdout).
    #[serde(default, skip_serializing_if = "is_false")]
    pub error_lines: bool,
}

/// Dependencies added with the command of the first active pack of `with`
/// (`what`: `add <packages> with `<command>``, done: `<packages> added`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddDeps {
    #[schemars(length(min = 1))]
    pub packages: Vec<Package>,
    /// Pack id → the command's words before the packages.
    #[schemars(length(min = 1))]
    pub with: IndexMap<String, Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub services: Option<ServiceModules>,
}

/// A package: its name, and what the command is given (`nock@^14`) when it differs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Package {
    Name(String),
    Spec { name: String, spec: String },
}

impl Package {
    pub fn name(&self) -> &str {
        match self {
            Package::Name(n) | Package::Spec { name: n, .. } => n,
        }
    }
    pub fn spec(&self) -> &str {
        match self {
            Package::Name(n) => n,
            Package::Spec { spec, .. } => spec,
        }
    }
}

/// The Testcontainers modules of the Compose dependency services (§5.3): as extras of the first
/// package (`extras`), or one package each (`package`, with `{module}`). `rename`: a module's
/// name here; `skip`: modules without one.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ServiceModules {
    #[serde(default, skip_serializing_if = "is_false")]
    pub extras: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub rename: IndexMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skip: Vec<String>,
}

/// A tool's settings, in the file it reads them from (its adapter's config places, §16.2:
/// pytest's pytest.ini, .pytest.ini, pyproject.toml, tox.ini, setup.cfg), and the plugins they
/// need, added with the project's package manager first. How the tool keeps its settings is
/// `layout`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SettingsOp {
    /// The tool whose adapter's config places say where it reads its settings.
    #[schemars(length(min = 1))]
    pub tool: String,
    pub layout: SettingsLayout,
    /// Pack id → the command adding a dev dependency.
    pub with: IndexMap<String, Vec<String>>,
    pub plugins: Vec<SettingsPlugin>,
    /// Settings the tool has in several forms, each added where the project has it in none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub strict: Vec<StrictSetting>,
    /// Rule id → the entry of the list setting it expects.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub entries: IndexMap<String, String>,
    /// Why, for an entry added.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entries_why: Option<String>,
    /// Dependencies by which the tests connect to this machine (a datastore, a local server).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub local: Vec<String>,
    /// `set {settings} in {file}`.
    pub what: String,
    /// `pytest's {settings}`.
    pub added: String,
}

/// How a tool keeps its settings: `options`, the setting of command-line options (words; a
/// list in a native TOML table), `list`, a setting that is a list of entries (one per line in
/// INI), and in a TOML place's table, `legacy`, the sub-table holding INI-style settings (the
/// options one string, numbers as numbers): without it, or where the project has none, the
/// table itself is native (the options a list, a number a string). `plugin_off`: how an
/// option switches a plugin off (`-p` `no:{plugin}`, joined or not).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SettingsLayout {
    #[schemars(length(min = 1))]
    pub options: String,
    #[schemars(length(min = 1))]
    pub list: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legacy: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin_off: Option<PluginOff>,
    /// Entries of the list that cover every other (pytest's bare `error`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub covering: Vec<String>,
}

/// An option that switches a plugin off: `option` and `value` (`{plugin}`: its name), as two
/// words or one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PluginOff {
    pub option: String,
    pub value: String,
}

/// A plugin, offered where the settings do not turn it off (`plugin_off`), the project has
/// none of `unless_opts` / `unless_keys` / `unless_deps`, and it is declared or can be added.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SettingsPlugin {
    pub package: String,
    pub plugin: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unless_opts: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unless_keys: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unless_deps: Vec<String>,
    /// Options it adds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    /// More options where the tests connect to this machine (`local`, or a Compose service).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub local_options: Vec<String>,
    /// Settings, as integers or booleans.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub keys: IndexMap<String, serde_json::Value>,
    /// What a test then fails on.
    pub why: String,
}

/// A setting the tool has in several forms (`set`), added as an option or a key where the
/// project has it in none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StrictSetting {
    pub set: SettingsSet,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub option: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    pub why: String,
}

/// The forms a setting is had in: one of `options`, one of `keys` set to anything, one of `on`
/// set true.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SettingsSet {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on: Vec<String>,
}

/// Named operation: the JavaScript test runners' configs, edited where they are data or one of
/// the few shapes of code understood: a setup file loaded before each test file (`network`),
/// and a random order (`shuffle`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TestRunnersOp {
    pub runners: Vec<TestRunner>,
    pub network: Network,
    /// Why, for a random order.
    pub shuffle_why: String,
    /// `add {added} to {file}`.
    pub what: String,
    /// `create {file} with {added}`.
    pub what_created: String,
}

/// The setup file's dependency, added with the project's package manager; not where the project
/// declares one of `unless`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Network {
    pub package: Package,
    pub with: IndexMap<String, Vec<String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unless: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed: Option<String>,
    pub why: String,
}

/// A runner, where `rule` is active: its config (the first of `configs` that exists, else
/// `otherwise`, which is created when `create`), edited by its editor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TestRunner {
    /// How its config is edited.
    pub edit: RunnerEdits,
    pub rule: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub configs: Vec<String>,
    pub otherwise: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub create: bool,
    /// The setup file: created from the template, named in the config as `as`.
    pub setup: SetupFile,
    /// The runner's npm package, and the versions that first read the setup file and the
    /// random order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<RunnerVersion>,
    /// What the settings are called, `{setup}` naming the file; `prefix` before both where the
    /// config is in the manifest.
    pub texts: RunnerTexts,
}

/// Where a runner's settings go in its config, by the config's kind: JSON (`.json`: the object
/// `under` names for the file, else the root), TOML (`.toml`: `table`), else code (the keys go
/// first in the one object the expression `object` opens, which ends at its `{`; a config the
/// offer creates is `created`, `{members}` on a line of its own). `setup` is the list key that
/// loads the setup file, `shuffle` the key (a dotted path in code) turned on for a random
/// order; a config with a `skip` key gets nothing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunnerEdits {
    pub setup: String,
    pub shuffle: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub under: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skip: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetupFile {
    pub file: String,
    pub template: String,
    #[serde(rename = "as")]
    pub as_: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunnerVersion {
    pub package: String,
    pub setup: String,
    pub shuffle: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunnerTexts {
    pub setup: String,
    pub shuffle: String,
    /// Manifest file → the prefix (`package.json: "jest."`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub prefix: BTreeMap<String, String>,
}

/// What loading checks beyond the schema: one action per step, `after` naming earlier steps,
/// templates as file names beside the offer.
pub fn validate(o: &Offer) -> Result<(), String> {
    let mut ids: Vec<&str> = Vec::new();
    for (i, s) in o.steps.iter().enumerate() {
        if s.actions() != 1 {
            return Err(format!(
                "invalid offer: /steps/{i}: give exactly one action (toml, json, lines, yaml_items, template, tool_config, run, tool, delete, add, settings, test_runners)"
            ));
        }
        if let Some(a) = s
            .when
            .iter()
            .flat_map(|w| &w.after)
            .find(|a| !ids.contains(&a.as_str()))
        {
            return Err(format!(
                "invalid offer: /steps/{i}/when/after: no earlier step has id {a}"
            ));
        }
        if let Some(l) = &s.lines
            && l.file.is_some() == l.per.is_some()
        {
            return Err(format!("invalid offer: /steps/{i}/lines: give file or per"));
        }
        for re in s.lines.iter().flat_map(|l| {
            l.skip
                .iter()
                .chain(l.groups.iter().filter_map(|g| g.unless.as_ref()))
        }) {
            regex::Regex::new(re).map_err(|e| format!("invalid offer: /steps/{i}: {e}"))?;
        }
        if let Some(j) = &s.json {
            serde_json::from_str::<serde_json::Value>(&j.value)
                .map_err(|e| format!("invalid offer: /steps/{i}/json/value: {e}"))?;
        }
        let templates = s.template.iter().map(|t| &t.from).chain(
            s.test_runners
                .iter()
                .flat_map(|t| t.runners.iter().map(|r| &r.setup.template)),
        );
        if let Some(t) = templates
            .into_iter()
            .find(|t| t.contains('/') || !t.contains('.'))
        {
            return Err(format!(
                "invalid offer: /steps/{i}: template {t} is a file name beside the offer"
            ));
        }
        if let Some(id) = &s.id {
            ids.push(id);
        }
    }
    Ok(())
}

/// A built-in offer's step, by the offer's id (`python/uv/setup`) and the step's (`cooldown`):
/// what a keys target's `setup` makes (§6.2).
pub fn builtin_step(offer: &str, step: &str) -> Result<OfferStep, String> {
    let (pack, name) = offer
        .rsplit_once('/')
        .ok_or_else(|| format!("offer {offer}: not a built-in offer id"))?;
    let file = format!("{pack}/offers/{name}.yaml");
    let text =
        crate::builtin_file(&file).ok_or_else(|| format!("offer {offer}: no packs/{file}"))?;
    let doc = crate::yaml::parse_strict(&String::from_utf8_lossy(text))
        .map_err(|e| format!("packs/{file}: {e}"))?;
    let o: Offer = serde_json::from_value(doc.value).map_err(|e| format!("packs/{file}: {e}"))?;
    o.steps
        .into_iter()
        .find(|s| s.id.as_deref() == Some(step))
        .ok_or_else(|| format!("packs/{file}: no step {step}"))
}
