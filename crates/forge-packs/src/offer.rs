//! Offers (§3.5): the setup `forge apply` proposes to the person, as pack data. A pack's
//! `offers/<name>.yaml` (id `<pack>/<name>`; the directory's other files are the templates its
//! offers write) is one question: when it applies (`when`), what it proposes (the steps'
//! `what`, `why`), and what accepting does, in order: file edits in a few generic forms
//! (`toml`, `json`, `lines`, `yaml_items`, `template`, `tool_config`), commands (`run`, `tool`,
//! `add`), `delete`, and the actions a built-in pack's code makes for config that is code or
//! spread over several files (a step whose key names an action of a pack's `offer_code`:
//! pytest's `settings`, the JavaScript runners' `test_runners`). A project's
//! `.forge/offers/<name>.yaml` adds an offer or replaces a pack's (by id), and `forge.yaml`'s
//! `disable` turns one off.
//!
//! Texts are templates: `{files}` (the files the steps with that `what` edit), `{why}` (the
//! steps' reasons), `{from}` (the pack a `tool_config` template came from), `{services}`, and
//! an action's own.

use std::collections::BTreeMap;

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::{OneOrMany, Origin};

/// A pack's offer code (pack.yaml `offer_code`, §3.5), by kind, each name → its description:
/// `actions`, what an offer step whose key is the name makes (the function of that name in the
/// pack's module of the extensions' crate), and `services`, what knows the services the project's
/// code depends on (`when.services`, `{services}`, `add.services`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OfferCodeDecl {
    /// Offer actions by name, each with a one-line description: an offer step whose key is the name runs the pack's function of that name (`settings`).
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    #[schemars(extend("propertyNames" = {"pattern": "^[a-z][a-z0-9_]*$"}))]
    pub actions: IndexMap<String, String>,
    /// Services code by name, with its description: what knows the services the project's code depends on (`compose-services`).
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    #[schemars(extend("propertyNames" = {"pattern": "^[a-z][a-z0-9-]*$"}))]
    pub services: IndexMap<String, String>,
}

impl OfferCodeDecl {
    pub fn is_empty(&self) -> bool {
        self.actions.is_empty() && self.services.is_empty()
    }
}

/// A built-in pack's offer code, as the build indexed it (`kind`: `actions` or `services`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OfferCode {
    pub kind: &'static str,
    pub name: &'static str,
    pub pack: &'static str,
    pub description: &'static str,
}

include!(concat!(env!("OUT_DIR"), "/offer_code.rs"));

/// The built-in packs' offer code.
pub fn builtin_code() -> &'static [OfferCode] {
    BUILTIN_OFFER_CODE
}

/// The offer action called `name`, when a built-in pack declares one.
pub fn find_action(name: &str) -> Option<&'static OfferCode> {
    BUILTIN_OFFER_CODE
        .iter()
        .find(|c| c.kind == "actions" && c.name == name)
}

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
    /// `<pack id>/<file name>` (`python/uv/setup`).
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
    /// The question asked, with `{what}` and `{why}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<String>,
    /// What is said when it cannot be asked (no terminal, no `--yes`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub incomplete: Option<String>,
    /// What is said once accepted, with `{done}` (what the steps did).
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
    /// Each of these paths exists.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exists: Vec<String>,
    /// One of these paths exists.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exists_any: Vec<String>,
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
    /// The package's name in that ecosystem.
    #[schemars(length(min = 1))]
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Pins {
    /// The package manager pinned (`pnpm`, from `package.json`'s `packageManager`).
    #[schemars(length(min = 1))]
    pub name: String,
    /// The range the pinned version must be in (`">=10"`); any version when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

/// One step: its condition, exactly one action, and its texts. A step that has nothing to do
/// (an edit adding nothing) is left out; an offer none of whose steps applies is not made. An
/// action is one of the generic forms, or a key naming a pack's offer action (its value is the
/// action's, read by its code).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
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
    /// A pack's offer action (`offer_code.actions`) by its name, with its value.
    #[serde(flatten)]
    #[schemars(with = "BTreeMap<String, serde_json::Map<String, serde_json::Value>>")]
    pub action: IndexMap<String, serde_json::Value>,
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
        ]
        .into_iter()
        .filter(|b| *b)
        .count()
            + self.action.len()
    }
}

/// Keys a TOML table lacks, as `key = value` lines (values as TOML text, a comment allowed)
/// under the table's header, else in a new table at the end; the file is created when absent.
/// A table written without its header (dotted keys, inline) gets nothing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TomlKeys {
    /// The TOML file (`pyproject.toml`).
    pub file: String,
    /// Dotted (`tool.uv`).
    pub table: String,
    /// Each key and its value as TOML text (`exclude-newer: '"7 days"'`).
    #[schemars(length(min = 1))]
    pub keys: IndexMap<String, String>,
}

/// A top-level key a JSON object lacks, inserted first, its formatting kept; not where it has
/// one of `unless`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JsonKey {
    /// The JSON file (`package.json`).
    pub file: String,
    /// The top-level key inserted.
    pub key: String,
    /// JSON text, written as it is.
    pub value: String,
    /// Other top-level keys: a file that has one of them gets nothing.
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
    /// Each file of a role, and the file it reads, in place of `file`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per: Option<PerRole>,
    /// A line written before the appended lines (a comment naming why).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<String>,
    /// A regular expression: a file whose text matches it gets nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skip: Option<String>,
    /// `true`: the lines are ignore-file patterns, so `/x` and `**/x` count as `x`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub patterns: bool,
    /// The lines to add, in groups, each with its own `unless`.
    #[schemars(length(min = 1))]
    pub groups: Vec<LineGroup>,
}

/// The file each file of `role` reads: the first of `first` that exists (`{path}`: the role
/// file's path, `{dir}`: its directory with a trailing `/`, empty at the root), else `otherwise`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PerRole {
    /// The role whose files are visited (`dockerfile`).
    pub role: String,
    /// Candidate files, the first existing is edited (`{dir}.dockerignore`, `{path}.dockerignore`).
    pub first: Vec<String>,
    /// The file created when none of `first` exists.
    pub otherwise: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LineGroup {
    /// The lines the file must have.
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
    /// The YAML file (`.github/dependabot.yml`).
    pub file: String,
    /// The top-level list whose items are edited (`updates`).
    pub list: String,
    /// The key an item must have; an item without it gets `block` (`cooldown`).
    pub key: String,
    /// The YAML lines added to such an item, at its keys' indentation.
    pub block: String,
}

/// A file created from a template beside the offer file, where it does not exist.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Template {
    /// The file created, from the repository's root.
    pub file: String,
    /// The template's file name, beside the offer file.
    pub from: String,
}

/// A tool's config file created from the first active pack's `init/` template of that name,
/// with every active `tool:` target's snippet for the tool merged in (its adapter's
/// `own_config`, §16).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ToolConfig {
    /// The tool whose config is written (`ruff`).
    pub tool: String,
    /// The config file, also the `init/` template's name (`ruff.toml`).
    pub file: String,
}

/// An adapter's operation (§16) run in the repository.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ToolOp {
    /// The tool, by its adapter's name (`npm`).
    pub name: String,
    /// The adapter's operation run (`lock`).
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
    /// Also add the modules of the services the code depends on, as these say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub services: Option<ServiceModules>,
}

/// A package: its name, and what the command is given (`nock@^14`) when it differs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Package {
    Name(String),
    Spec {
        /// The package's name (`nock`).
        name: String,
        /// What the command is given (`nock@^14`).
        spec: String,
    },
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

/// The modules of the services the project's code depends on (§5.3; a service's kind, its
/// module unless renamed): written into the first package (`extras`, with `{package}` and
/// `{modules}`, the modules joined by `,`), or one package each (`package`, with `{module}`).
/// `rename`: a module's name here; `skip`: modules without one.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ServiceModules {
    /// The first package with the modules as extras (`"{package}[{modules}]"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extras: Option<String>,
    /// One package per module (`"@testcontainers/{module}"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    /// A service kind's module name here, when it differs (`postgres: postgresql`).
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub rename: IndexMap<String, String>,
    /// Service kinds that have no module here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skip: Vec<String>,
}

/// What loading checks beyond the schema: one action per step, an action key naming a pack's
/// offer action, `after` naming earlier steps, templates as file names beside the offer.
pub fn validate(o: &Offer) -> Result<(), String> {
    let mut ids: Vec<&str> = Vec::new();
    for (i, s) in o.steps.iter().enumerate() {
        if let Some(k) = s.action.keys().find(|k| find_action(k).is_none()) {
            return Err(format!(
                "invalid offer: /steps/{i}: {k} is neither a step's key nor an action a built-in pack's offer_code declares"
            ));
        }
        if s.actions() != 1 {
            return Err(format!(
                "invalid offer: /steps/{i}: give exactly one action (toml, json, lines, yaml_items, template, tool_config, run, tool, delete, add, or a pack's offer action)"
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
        if let Some(t) = s
            .template
            .iter()
            .map(|t| &t.from)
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
