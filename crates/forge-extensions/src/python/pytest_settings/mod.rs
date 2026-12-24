//! The setup action `settings` (pack `python/pytest`): a tool's settings in the file it reads them from, as the
//! action's `layout` says it keeps them, and the plugins they need, which the setup waits for until the project
//! declares them (spec 05.82). Each edit only adds: a value the project set is
//! never changed, and a file whose shape these edits do not understand is left alone.
//!
//! The tool's config places are the request's (its tool file's `config.locations`). The request does not say which
//! Compose services the tests connect to: only the `local` dependencies make the local options.

use std::collections::BTreeMap;

use forge_sdk::setup::{DevPackage, FileEdit, SetupResponse};
use serde::Deserialize;

use crate::support::{ExtError, Setup};
use forge_core::template::{Hole, Template, one_of};

mod file;

use file::{Settings, read_settings, with_settings};

/// The ecosystem pytest and its plugins are packages of.
const ECOSYSTEM: &str = "pypi";

/// The action's value.
#[derive(Debug, Clone, Deserialize)]
struct SettingsValue {
    /// The tool (declared by the code entry) whose config places hold the settings.
    tool: String,
    /// How the tool keeps its settings.
    layout: Layout,
    /// The plugins offered.
    plugins: Vec<Plugin>,
    /// Settings the tool has in several forms, each added where the project has it in none.
    #[serde(default)]
    strict: Vec<Strict>,
    /// Dependencies by which the tests connect to this machine (a datastore, a local server).
    #[serde(default)]
    local: Vec<String>,
}

/// How a tool keeps its settings: `options`, the setting of command-line options; `list`, a setting that is a list
/// of entries; in a TOML place's table, `legacy`, the sub-table holding INI-style settings. `plugin_off`: how an
/// option switches a plugin off.
#[derive(Debug, Clone, Deserialize)]
struct Layout {
    options: String,
    list: String,
    #[serde(default)]
    legacy: Option<String>,
    #[serde(default)]
    plugin_off: Option<PluginOff>,
}

/// An option that switches a plugin off: `option` and `value` (`{plugin}`: its name), as two words or one.
#[derive(Debug, Clone, Deserialize)]
struct PluginOff {
    option: String,
    value: Template<PluginHole>,
}

/// What the value that switches a plugin off holds.
#[derive(Debug, Clone, Copy, strum::EnumString, strum::VariantNames)]
#[strum(serialize_all = "snake_case")]
enum PluginHole {
    /// `{plugin}`: its name.
    Plugin,
}

impl Hole for PluginHole {
    fn parse(name: &str) -> Result<PluginHole, String> {
        one_of(name)
    }
}

/// A plugin, offered where the settings do not turn it off, the project has none of `unless_deps`; with its
/// settings where the project has none of `unless_opts` / `unless_keys`, else alone where it is not declared (the
/// tool refuses those settings without it).
#[derive(Debug, Clone, Deserialize)]
struct Plugin {
    package: String,
    /// The oldest release whose settings these are, as a PEP 440 requirement (`>=0.7`); empty: any.
    #[serde(default)]
    version: String,
    plugin: String,
    #[serde(default)]
    unless_opts: Vec<String>,
    #[serde(default)]
    unless_keys: Vec<String>,
    #[serde(default)]
    unless_deps: Vec<String>,
    #[serde(default)]
    options: Vec<String>,
    #[serde(default)]
    local_options: Vec<String>,
    #[serde(default)]
    keys: BTreeMap<String, serde_json::Value>,
    /// What a test then fails for, said when its settings are added (05.70).
    why: String,
}

/// A setting the tool has in several forms (`set`), added as an option or a key where the project has it in none.
#[derive(Debug, Clone, Deserialize)]
struct Strict {
    set: Forms,
    #[serde(default)]
    option: Option<String>,
    #[serde(default)]
    key: Option<String>,
    /// What a test then fails for, said when it is added (05.70).
    why: String,
}

/// The forms a setting is had in: one of `options`, one of `keys` set to anything, one of `on` set true.
#[derive(Debug, Clone, Default, Deserialize)]
struct Forms {
    #[serde(default)]
    options: Vec<String>,
    #[serde(default)]
    keys: Vec<String>,
    #[serde(default)]
    on: Vec<String>,
}

/// A setting's value as Forge adds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Setting {
    Bool(bool),
    Int(i64),
}

impl Setting {
    fn of(v: &serde_json::Value) -> Option<Setting> {
        v.as_bool().map(Setting::Bool).or_else(|| v.as_i64().map(Setting::Int))
    }

    fn text(self) -> String {
        match self {
            Setting::Bool(b) => b.to_string(),
            Setting::Int(n) => n.to_string(),
        }
    }
}

/// What to add to the settings, and why.
#[derive(Debug, Clone, Default)]
struct Want {
    options: Vec<String>,
    keys: Vec<(String, Setting)>,
    whys: Vec<String>,
}

impl Want {
    fn is_empty(&self) -> bool {
        self.options.is_empty() && self.keys.is_empty()
    }

    /// Adds a plugin's settings: its options (and its local ones, when the tests connect to this machine), its keys.
    fn plugin(&mut self, p: &Plugin, local: bool) -> Result<(), ExtError> {
        self.options.extend(p.options.iter().cloned());
        if local {
            self.options.extend(p.local_options.iter().cloned());
        }
        for (k, v) in &p.keys {
            let s = Setting::of(v).ok_or_else(|| ExtError::Unusable {
                what: format!("the setting {k} of {}", p.package),
                why: "neither a boolean nor an integer".to_owned(),
            })?;
            self.keys.push((k.clone(), s));
        }
        if p.brings() == Brings::Settings {
            self.whys.push(p.why.clone());
        }
        Ok(())
    }
}

impl Plugin {
    /// Whether the project has one of the settings that need the plugin (`unless_opts`, `unless_keys`).
    fn set_in(&self, cfg: &Settings) -> bool {
        self.unless_opts.iter().any(|o| cfg.has_opt(o)) || self.unless_keys.iter().any(|k| cfg.has_key(k))
    }

    fn brings(&self) -> Brings {
        if self.options.is_empty() && self.keys.is_empty() { Brings::Nothing } else { Brings::Settings }
    }
}

/// Whether a plugin offered brings settings of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Brings {
    /// Options or keys.
    Settings,
    /// Nothing but itself.
    Nothing,
}

pub(crate) fn code(setup: &Setup<'_>) -> Result<SetupResponse, ExtError> {
    let value: SettingsValue = setup.value()?;
    let layout = &value.layout;
    let Some(cfg) = read_settings(setup, &value.tool, layout)? else {
        return Ok(SetupResponse::NothingToDo);
    };
    // The request's names are normalised, as the data's are written (PEP 503).
    let declared = |n: &str| setup.req.depends_on(ECOSYSTEM, n);
    let local = value.local.iter().any(|d| declared(d));
    let mut add: Vec<(DevPackage, Brings)> = Vec::new();
    let mut want = Want::default();
    let offered = value.plugins.iter().filter(|p| !p.unless_deps.iter().any(|d| declared(d)));
    for p in offered.filter(|p| !cfg.disables(layout, &p.plugin)) {
        // its settings are there without the plugin: the tool refuses them, so the plugin is offered alone
        let alone = p.set_in(&cfg);
        if !alone {
            want.plugin(p, local)?;
        }
        if !declared(&p.package) {
            let package = DevPackage { name: p.package.clone(), version: p.version.clone() };
            add.push((package, if alone { Brings::Nothing } else { p.brings() }));
        }
    }
    for st in value.strict.iter().filter(|st| !cfg.has(&st.set)) {
        want.options.extend(st.option.iter().cloned());
        want.keys.extend(st.key.iter().map(|k| (k.clone(), Setting::Bool(true))));
        want.whys.push(st.why.clone());
    }
    let file = cfg.file.path().to_owned();
    let before = setup.read(&file)?.unwrap_or_default();
    let after = if want.is_empty() { None } else { with_settings(&before, &cfg, layout, &want) };
    if after.is_none() {
        // a file it cannot edit: only the plugins that need no setting
        add.retain(|(_, b)| *b == Brings::Nothing);
    }
    let edit = after.map(|content| FileEdit::Write { path: file, content });
    let packages: Vec<DevPackage> = add.into_iter().map(|(a, _)| a).collect();
    if packages.is_empty() && edit.is_none() {
        return Ok(SetupResponse::NothingToDo);
    }
    Ok(SetupResponse::Proposed { edits: edit.into_iter().collect(), packages, whys: want.whys })
}
