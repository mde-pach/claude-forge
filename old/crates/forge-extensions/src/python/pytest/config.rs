//! pytest's settings, the `settings` offer action of the python/pytest pack (§3.5): its
//! settings in the file it reads them from (its adapter's config places, §16.2), where the step's
//! `layout` says how it keeps them, and the plugins they need, added with the project's package
//! manager first. Each edit only adds: a value the project set is never changed, and a file whose
//! shape is not the one these edits understand is left alone (`None`).

use std::collections::{BTreeMap, BTreeSet};

use forge_helpers::edits;
use forge_packs::adapter::ConfigPlace;
use forge_packs::offer::OfferStep;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::offer::{Edit, Env, Part, and};

/// A tool's settings, in the file it reads them from (its adapter's config places, §16.2:
/// pytest's pytest.ini, .pytest.ini, pyproject.toml, tox.ini, setup.cfg), and the plugins they
/// need, added with the project's package manager first. How the tool keeps its settings is
/// `layout`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingsOp {
    /// The tool whose adapter's config places say where it reads its settings.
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingsLayout {
    pub options: String,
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginOff {
    pub option: String,
    pub value: String,
}

/// A plugin, offered where the settings do not turn it off (`plugin_off`), the project has
/// none of `unless_deps`, and it is declared or can be added; with its settings where the project
/// has none of `unless_opts` / `unless_keys` (the plugin's own settings), else alone where it is
/// not declared (the tool refuses those settings without it).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingsSet {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on: Vec<String>,
}

/// A tool's settings (pytest's): each plugin the settings do not turn off and the project has
/// none of the settings of, declared or added with the package manager's command (with none,
/// only the plugins it declares), with its settings; the strictness settings it lacks in every
/// form; the list entries the active rules expect. A file it cannot edit: only the plugins
/// that need no setting.
pub fn settings(
    env: &dyn Env,
    s: &OfferStep,
    v: &serde_json::Value,
) -> Result<Option<Part>, String> {
    let op: SettingsOp = crate::offer::value(v)?;
    Ok(settings_part(env, s, &op))
}

fn settings_part(env: &dyn Env, s: &OfferStep, op: &SettingsOp) -> Option<Part> {
    let layout = &op.layout;
    let places = config_places(&op.tool, Some(env.base())).ok()?;
    let cfg = read_settings(&|f| env.read(f), &places, layout)?;
    // the plugins are packages of the ecosystem the tool is installed in
    let eco = forge_packs::adapter::Adapters::of(env.base())
        .get(&op.tool)
        .and_then(|a| a.environment.clone())?;
    let deps: BTreeSet<String> = env.declared(eco.as_str()).into_keys().collect();
    let add_cmd = env.command(&op.with);
    let mut add: Vec<String> = Vec::new();
    let mut want = SettingsSetup::default();
    // the plugins offered, with whether they bring settings
    let mut chosen: Vec<(&SettingsPlugin, bool)> = Vec::new();
    for p in &op.plugins {
        if p.unless_deps.iter().any(|d| deps.contains(d)) {
            continue;
        }
        let set = p.unless_opts.iter().any(|o| cfg.has_opt(o))
            || p.unless_keys.iter().any(|k| cfg.has_key(k));
        let have = deps.contains(&p.package);
        if cfg.disables(layout, &p.plugin) || !(have || add_cmd.is_some()) {
            continue;
        }
        if set {
            // its settings are there without the plugin (they were added, the plugin was not,
            // or it was removed): the tool refuses them, so the plugin is offered alone
            if !have {
                add.push(p.package.clone());
                chosen.push((p, false));
            }
            continue;
        }
        if !have {
            add.push(p.package.clone());
        }
        want.options.extend(p.options.iter().cloned());
        if !p.local_options.is_empty()
            && (op.local.iter().any(|d| deps.contains(d)) || !env.services().is_empty())
        {
            want.options.extend(p.local_options.iter().cloned());
        }
        for (k, v) in &p.keys {
            want.keys.push((k.clone(), setting(v)?));
        }
        let settings = !p.options.is_empty() || !p.keys.is_empty();
        chosen.push((p, settings));
    }
    let mut strict_why = Vec::new();
    for st in &op.strict {
        if cfg.has(&st.set) {
            continue;
        }
        if let Some(o) = &st.option {
            want.options.push(o.clone());
        }
        if let Some(k) = &st.key {
            want.keys.push((k.clone(), Setting::Bool(true)));
        }
        strict_why.push(st.why.clone());
    }
    for (rule, entry) in &op.entries {
        if env.rule_active(rule) && !cfg.lists(entry, &layout.covering) {
            want.entries.push(entry.clone());
        }
    }
    let file = cfg.file.path();
    let before = env.read(file).unwrap_or_default();
    let after = with_settings(&before, &cfg, layout, &want);
    if after.is_none() {
        // a file it cannot edit: only what needs no setting is offered
        add.retain(|a| {
            chosen
                .iter()
                .any(|(p, settings)| p.package == *a && !settings)
        });
        want = SettingsSetup::default();
        strict_why.clear();
        if add.is_empty() {
            return None;
        }
    }
    let mut settings: Vec<String> = want.options.clone();
    settings.extend(want.keys.iter().map(|(k, _)| k.clone()));
    if !want.entries.is_empty() {
        settings.push(layout.list.clone());
    }
    let mut why: Vec<String> = chosen
        .iter()
        .filter(|(p, settings)| add.contains(&p.package) || (*settings && after.is_some()))
        .map(|(p, _)| p.why.clone())
        .collect();
    why.extend(strict_why);
    if !want.entries.is_empty()
        && let Some(w) = &op.entries_why
    {
        why.push(w.clone());
    }
    let mut part = Part::default();
    if let (false, Some(cmd)) = (add.is_empty(), &add_cmd) {
        let packages: Vec<(String, String)> = add.iter().map(|a| (a.clone(), a.clone())).collect();
        part.add(cmd, &packages, s.failed.as_deref());
    }
    if let Some(after) = after {
        let list = and(&settings);
        part.what
            .push(op.what.replace("{settings}", &list).replace("{file}", file));
        // made again on the file as it is once the plugins are added: their command edits the
        // same manifest (`uv add --dev`), and an earlier offer may have too
        let (cfg, layout, want) = (cfg.clone(), layout.clone(), want.clone());
        let redo = crate::offer::Redo::new(move |now| {
            with_settings(now.unwrap_or_default(), &cfg, &layout, &want)
        });
        part.edits.push(Edit::Write {
            file: file.into(),
            before: env.read(file),
            after,
            added: Some(op.added.replace("{settings}", &list)),
            redo: Some(redo),
        });
    }
    part.why = why;
    Some(part)
}

/// A setting's value from the data: an integer or a boolean.
fn setting(v: &serde_json::Value) -> Option<Setting> {
    v.as_bool()
        .map(Setting::Bool)
        .or_else(|| v.as_i64().map(Setting::Int))
}

/// The file a tool reads its settings from, as the tool picks it: the first of its adapter's
/// config places that holds (an INI file's section, a TOML file's table: pytest's pytest.ini,
/// .pytest.ini, pyproject.toml `[tool.pytest]`, tox.ini `[pytest]`, setup.cfg `[tool:pytest]`);
/// else the first TOML place's file, where the settings are added in a new table (its
/// `legacy` sub-table when the layout has one: `[tool.pytest.ini_options]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsFile {
    Ini {
        file: String,
        section: String,
    },
    Toml {
        file: String,
        table: String,
        /// The table itself holds the settings (lists and strings as such), not its `legacy`
        /// sub-table.
        native: bool,
    },
    /// A TOML file without the tool's table yet.
    NewToml {
        file: String,
        table: String,
    },
}

impl SettingsFile {
    pub fn path(&self) -> &str {
        match self {
            SettingsFile::Ini { file, .. }
            | SettingsFile::Toml { file, .. }
            | SettingsFile::NewToml { file, .. } => file,
        }
    }
}

/// A tool's settings as the project has them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub file: SettingsFile,
    /// The options setting (`addopts`), one token each.
    pub options: Vec<String>,
    /// The other scalar settings, as text (`xfail_strict` → `true`).
    pub keys: BTreeMap<String, String>,
    /// The list setting (`filterwarnings`), one entry each.
    pub entries: Vec<String>,
}

impl Settings {
    /// Whether the options have `name` (`--allow-hosts` matches `--allow-hosts=…`).
    pub fn has_opt(&self, name: &str) -> bool {
        self.options
            .iter()
            .any(|t| t.split('=').next() == Some(name))
    }

    /// Whether the options turn `plugin` off, as the layout's `plugin_off` says (pytest's
    /// `-p no:<plugin>`, or `-pno:<plugin>`).
    pub fn disables(&self, layout: &SettingsLayout, plugin: &str) -> bool {
        let Some(off) = &layout.plugin_off else {
            return false;
        };
        let value = off.value.replace("{plugin}", plugin);
        self.options.iter().enumerate().any(|(i, t)| {
            *t == format!("{}{value}", off.option)
                || (*t == off.option && self.options.get(i + 1).is_some_and(|n| *n == value))
        })
    }

    /// Whether a setting is set (to anything).
    pub fn has_key(&self, key: &str) -> bool {
        self.keys.contains_key(key)
    }

    fn key_true(&self, key: &str) -> bool {
        self.keys
            .get(key)
            .is_some_and(|v| matches!(v.to_lowercase().as_str(), "true" | "1" | "yes" | "on"))
    }

    /// Whether the project has a setting in one of its forms: one of `options`, one of `keys`
    /// set either way, one of `on` set true.
    pub fn has(&self, set: &SettingsSet) -> bool {
        set.options.iter().any(|o| self.has_opt(o))
            || set.keys.iter().any(|k| self.has_key(k))
            || set.on.iter().any(|k| self.key_true(k))
    }

    /// Whether the list has `entry`, or one of `covering` (pytest's bare `error`).
    pub fn lists(&self, entry: &str, covering: &[String]) -> bool {
        let e = entry.replace(' ', "");
        self.entries
            .iter()
            .any(|f| f.replace(' ', "") == e || covering.iter().any(|c| f.trim() == c))
    }
}

/// A setting's value as Forge adds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    Bool(bool),
    Int(i64),
}

impl Setting {
    fn text(self) -> String {
        match self {
            Setting::Bool(b) => b.to_string(),
            Setting::Int(n) => n.to_string(),
        }
    }
}

/// What to add to a tool's settings; each item is added as it is (the caller leaves out what
/// the project has).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SettingsSetup {
    pub options: Vec<String>,
    pub keys: Vec<(String, Setting)>,
    pub entries: Vec<String>,
}

impl SettingsSetup {
    pub fn is_empty(&self) -> bool {
        self.options.is_empty() && self.keys.is_empty() && self.entries.is_empty()
    }
}

/// Where `tool` reads its settings (its adapter's `config` places, §16.2), for the repository
/// at `root` (its `.forge/adapters/<tool>.yaml` replacing it).
pub fn config_places(
    tool: &str,
    root: Option<&std::path::Path>,
) -> Result<Vec<ConfigPlace>, String> {
    let adapters = match root {
        Some(r) => forge_packs::adapter::Adapters::of(r),
        None => forge_packs::adapter::Adapters::builtin(),
    };
    adapters
        .get(tool)
        .and_then(|a| a.config.clone())
        .map(|c| c.places)
        .filter(|p| !p.is_empty())
        .ok_or_else(|| format!("{tool}'s adapter says no config places"))
}

/// The tool's settings, from the file it reads (the first of `places` that holds); `None`: no
/// such file and no file of a TOML place, or a file that does not parse.
pub fn read_settings(
    read: &dyn Fn(&str) -> Option<String>,
    places: &[ConfigPlace],
    layout: &SettingsLayout,
) -> Option<Settings> {
    for p in places {
        let Some(t) = read(&p.file) else { continue };
        match (&p.section, &p.table) {
            (Some(section), _) => {
                if p.always || edits::ini_section(&t, section).is_some() {
                    return ini_config(&t, &p.file, section, layout);
                }
            }
            (None, Some(table)) => {
                let doc: toml::Table = t.parse().ok()?;
                let mut parts = table.split('.');
                let mut v = doc.get(parts.next().unwrap_or_default());
                for k in parts {
                    v = v.and_then(|x| x.get(k));
                }
                if let Some(tool) = v.and_then(toml::Value::as_table) {
                    let legacy = layout
                        .legacy
                        .as_deref()
                        .and_then(|l| tool.get(l))
                        .and_then(toml::Value::as_table);
                    let (native, opts) = match legacy {
                        Some(o) => (false, o),
                        None => (true, tool),
                    };
                    let file = SettingsFile::Toml {
                        file: p.file.clone(),
                        table: table.clone(),
                        native,
                    };
                    return Some(toml_config(opts, file, layout));
                }
            }
            (None, None) => {}
        }
    }
    let p = places.iter().find(|p| p.table.is_some())?;
    read(&p.file).map(|_| Settings {
        file: SettingsFile::NewToml {
            file: p.file.clone(),
            table: p.table.clone().unwrap_or_default(),
        },
        options: Vec::new(),
        keys: BTreeMap::new(),
        entries: Vec::new(),
    })
}

fn toml_config(opts: &toml::Table, file: SettingsFile, layout: &SettingsLayout) -> Settings {
    let lines = |v: Option<&toml::Value>, split: fn(&str) -> Vec<String>| -> Vec<String> {
        match v {
            Some(toml::Value::Array(a)) => a
                .iter()
                .filter_map(|x| x.as_str().map(str::to_owned))
                .collect(),
            Some(toml::Value::String(s)) => split(s),
            _ => Vec::new(),
        }
    };
    let words = |s: &str| s.split_whitespace().map(str::to_owned).collect();
    let rows = |s: &str| {
        s.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let options = match opts.get(&layout.options) {
        // a list's items are single arguments, but one may hold several ("-p no:x")
        Some(toml::Value::Array(a)) => a
            .iter()
            .filter_map(toml::Value::as_str)
            .flat_map(str::split_whitespace)
            .map(str::to_owned)
            .collect(),
        v => lines(v, words),
    };
    let keys = opts
        .iter()
        .filter(|(k, _)| **k != layout.options && **k != layout.list)
        .filter_map(|(k, v)| {
            let text = match v {
                toml::Value::String(s) => s.clone(),
                toml::Value::Boolean(b) => b.to_string(),
                toml::Value::Integer(n) => n.to_string(),
                toml::Value::Float(f) => f.to_string(),
                _ => return None,
            };
            Some((k.clone(), text))
        })
        .collect();
    Settings {
        file,
        options,
        keys,
        entries: lines(opts.get(&layout.list), rows),
    }
}

fn ini_config(text: &str, file: &str, section: &str, layout: &SettingsLayout) -> Option<Settings> {
    let lines: Vec<&str> = text.lines().collect();
    let (head, end) = edits::ini_section(text, section).unwrap_or((usize::MAX, 0));
    let mut c = Settings {
        file: SettingsFile::Ini {
            file: file.to_owned(),
            section: section.to_owned(),
        },
        options: Vec::new(),
        keys: BTreeMap::new(),
        entries: Vec::new(),
    };
    if head == usize::MAX {
        return Some(c);
    }
    for (k, first, last) in edits::ini_keys(&lines, head, end) {
        let v = edits::ini_value(&lines, first, last);
        if k == layout.options {
            c.options = v.split_whitespace().map(str::to_owned).collect();
        } else if k == layout.list {
            c.entries = v.lines().map(str::to_owned).collect();
        } else {
            c.keys.insert(k, v);
        }
    }
    Some(c)
}

/// The text of `cfg`'s file with `want` added; `None` when it cannot be edited as such (a
/// TOML file whose tables on the way are not plain tables, an INI file without the section).
pub fn with_settings(
    text: &str,
    cfg: &Settings,
    layout: &SettingsLayout,
    want: &SettingsSetup,
) -> Option<String> {
    if want.is_empty() {
        return None;
    }
    match &cfg.file {
        SettingsFile::Ini { section, .. } => ini_with(text, section, layout, want),
        SettingsFile::Toml { table, native, .. } => toml_with(text, table, *native, layout, want),
        SettingsFile::NewToml { table, .. } => {
            toml_with(text, table, layout.legacy.is_none(), layout, want)
        }
    }
}

fn ini_with(
    text: &str,
    section: &str,
    layout: &SettingsLayout,
    want: &SettingsSetup,
) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let (head, end) = match edits::ini_section(text, section) {
        Some(r) => r,
        // an empty file: the section is added
        None if text.trim().is_empty() => {
            return ini_with(&format!("[{section}]\n"), section, layout, want);
        }
        None => return None,
    };
    let keys = edits::ini_keys(&lines, head, end);
    let find = |k: &str| {
        keys.iter()
            .find(|(n, _, _)| n == k)
            .map(|(_, f, l)| (*f, *l))
    };
    // inserts after a line index: (index, text)
    let mut after: Vec<(usize, String)> = Vec::new();
    let mut replace: BTreeMap<usize, String> = BTreeMap::new();
    let mut new_keys: Vec<String> = Vec::new();
    let cont_indent = |first: usize, last: usize| -> String {
        if last > first {
            let l = lines[last];
            l[..l.len() - l.trim_start().len()].to_string()
        } else {
            "    ".to_string()
        }
    };
    if !want.options.is_empty() {
        let opts = want.options.join(" ");
        match find(&layout.options) {
            Some((first, last)) if last == first => {
                let l = lines[first].trim_end();
                replace.insert(first, format!("{l} {opts}"));
            }
            Some((first, last)) => {
                after.push((last, format!("{}{opts}", cont_indent(first, last))));
            }
            None => new_keys.push(format!("{} = {opts}", layout.options)),
        }
    }
    for (k, v) in &want.keys {
        new_keys.push(format!("{k} = {}", v.text()));
    }
    if !want.entries.is_empty() {
        match find(&layout.list) {
            Some((first, last)) => {
                let ind = cont_indent(first, last);
                let text: Vec<String> = want.entries.iter().map(|f| format!("{ind}{f}")).collect();
                after.push((last, text.join("\n")));
            }
            None => {
                let mut t = format!("{} =", layout.list);
                for f in &want.entries {
                    t.push_str(&format!("\n    {f}"));
                }
                new_keys.push(t);
            }
        }
    }
    if !new_keys.is_empty() {
        after.push((head, new_keys.join("\n")));
    }
    let mut out = String::new();
    for (i, l) in lines.iter().enumerate() {
        out.push_str(replace.get(&i).map_or(*l, String::as_str));
        out.push('\n');
        for (_, t) in after.iter().filter(|(a, _)| *a == i) {
            out.push_str(t);
            out.push('\n');
        }
    }
    Some(out)
}

/// The settings added in TOML: in the table `table` itself (`native`: the options a list, a
/// number a string, as pytest 9's `[tool.pytest]` reads them), else in its `legacy`
/// sub-table (INI-style: the options one string).
fn toml_with(
    text: &str,
    table: &str,
    native: bool,
    layout: &SettingsLayout,
    want: &SettingsSetup,
) -> Option<String> {
    use toml_edit::{DocumentMut, Item, Table, Value, value};
    let mut doc: DocumentMut = text.parse().ok()?;
    let implicit = || {
        let mut t = Table::new();
        t.set_implicit(true);
        Item::Table(t)
    };
    let mut t: &mut Table = doc.as_table_mut();
    for part in table.split('.') {
        t = t.entry(part).or_insert_with(implicit).as_table_mut()?;
    }
    if !native {
        let legacy = layout.legacy.as_deref()?;
        t = t
            .entry(legacy)
            .or_insert_with(|| Item::Table(Table::new()))
            .as_table_mut()?;
    }
    // a new item formatted as the array's last one
    let push = |a: &mut toml_edit::Array, s: &str| {
        // the first item's decor has no leading space; a later one's does
        let decor = a.iter().last().map(|v| v.decor().clone()).filter(|d| {
            d.prefix()
                .and_then(|p| p.as_str())
                .is_some_and(|p| !p.is_empty())
        });
        match decor {
            Some(d) => {
                let mut v = Value::from(s);
                *v.decor_mut() = d;
                a.push_formatted(v);
            }
            None => a.push(s),
        }
    };
    if !want.options.is_empty() {
        match t.get_mut(&layout.options) {
            Some(item) => {
                if let Some(s) = item.as_str() {
                    let joined = format!("{} {}", s.trim_end(), want.options.join(" "));
                    *item = value(joined.trim_start());
                } else if let Some(a) = item.as_array_mut() {
                    for o in &want.options {
                        push(a, o);
                    }
                } else {
                    return None;
                }
            }
            None if native => {
                let a: toml_edit::Array = want.options.iter().map(String::as_str).collect();
                t.insert(&layout.options, value(a));
            }
            None => {
                t.insert(&layout.options, value(want.options.join(" ")));
            }
        }
    }
    for (k, v) in &want.keys {
        let item = match (v, native) {
            (Setting::Bool(b), _) => value(*b),
            // a native table wants a plugin's string setting as a string
            (Setting::Int(n), true) => value(n.to_string()),
            (Setting::Int(n), false) => value(*n),
        };
        t.insert(k, item);
    }
    if !want.entries.is_empty() {
        match t.get_mut(&layout.list) {
            Some(item) => {
                if let Some(a) = item.as_array_mut() {
                    for f in &want.entries {
                        push(a, f);
                    }
                } else if let Some(s) = item.as_str() {
                    let joined = format!("{}\n{}", s.trim_end(), want.entries.join("\n"));
                    *item = value(joined);
                } else {
                    return None;
                }
            }
            None => {
                let mut a = toml_edit::Array::new();
                for f in &want.entries {
                    a.push_formatted(Value::from(f.as_str()).decorated("\n    ", ""));
                }
                a.set_trailing(",\n");
                a.set_trailing_comma(false);
                t.insert(&layout.list, value(a));
            }
        }
    }
    let out = doc.to_string();
    out.parse::<toml::Table>().ok().map(|_| out)
}

#[cfg(test)]
mod tests {
    use super::*;

    // The built-in offer's value reads, and the rules it names exist.
    #[test]
    fn the_builtin_settings_read() {
        let steps = crate::offer::builtin_steps("settings");
        assert!(!steps.is_empty());
        for (o, v) in steps {
            let op: SettingsOp =
                crate::offer::value(&v).unwrap_or_else(|e| panic!("{}: {e}", o.id));
            for r in op.entries.keys() {
                assert!(crate::offer::builtin_rule(r), "{}: unknown rule {r}", o.id);
            }
        }
    }

    /// The pytest offer's layout.
    fn layout() -> SettingsLayout {
        let set = forge_packs::load_builtin(forge_packs::Options::default()).expect("packs");
        set.packs
            .values()
            .flat_map(|p| &p.offers)
            .flat_map(|o| &o.steps)
            .find_map(|s| s.action.get("settings"))
            .map(|v| crate::offer::value::<SettingsOp>(v).unwrap().layout)
            .expect("the pytest offer")
    }

    fn cfg(files: &[(&str, &str)]) -> Option<Settings> {
        let m: BTreeMap<String, String> = files
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        let places = config_places("pytest", None).expect("the pytest data");
        read_settings(&|f| m.get(f).cloned(), &places, &layout())
    }

    fn with_pytest_setup(text: &str, c: &Settings, want: &SettingsSetup) -> Option<String> {
        with_settings(text, c, &layout(), want)
    }

    fn want() -> SettingsSetup {
        SettingsSetup {
            options: vec!["--strict-markers".into(), "--disable-socket".into()],
            keys: vec![
                ("xfail_strict".into(), Setting::Bool(true)),
                ("timeout".into(), Setting::Int(120)),
            ],
            entries: vec!["error::pydantic.warnings.PydanticDeprecationWarning".into()],
        }
    }

    fn set(options: &[&str], keys: &[&str]) -> SettingsSet {
        let v = |x: &[&str]| x.iter().map(|s| s.to_string()).collect();
        SettingsSet {
            options: v(options),
            keys: v(keys),
            on: vec!["strict".into()],
        }
    }

    #[test]
    fn pytest_reads_the_file_pytest_reads() {
        let l = layout();
        let markers = set(&["--strict-markers", "--strict"], &["strict_markers"]);
        let config = set(&["--strict-config"], &["strict_config"]);
        let xfail = set(&[], &["xfail_strict", "strict_xfail"]);
        let py = "[project]\nname = \"x\"\n\n[tool.pytest.ini_options]\naddopts = \"-ra -p no:randomly\"\nxfail_strict = true\n";
        let c = cfg(&[("pyproject.toml", py), ("setup.cfg", "[tool:pytest]\n")]).unwrap();
        assert_eq!(
            c.file,
            SettingsFile::Toml {
                file: "pyproject.toml".into(),
                table: "tool.pytest".into(),
                native: false
            }
        );
        assert!(c.disables(&l, "randomly") && !c.disables(&l, "socket"));
        assert!(c.has(&xfail) && !c.has(&markers));
        let c = cfg(&[
            (
                "pytest.ini",
                "[pytest]\naddopts =\n    --strict-markers\n    -p no:socket\n",
            ),
            ("pyproject.toml", py),
        ])
        .unwrap();
        assert_eq!(c.file.path(), "pytest.ini");
        assert!(c.has(&markers) && c.disables(&l, "socket"));
        let c = cfg(&[("pyproject.toml", "[tool.pytest]\nstrict = true\n")]).unwrap();
        assert!(c.has(&markers) && c.has(&config) && c.has(&xfail));
        let c = cfg(&[
            ("pyproject.toml", "[project]\nname = \"x\"\n"),
            ("tox.ini", "[tox]\n"),
        ])
        .unwrap();
        assert_eq!(
            c.file,
            SettingsFile::NewToml {
                file: "pyproject.toml".into(),
                table: "tool.pytest".into()
            }
        );
        assert!(cfg(&[("setup.py", "")]).is_none());
        // a bare `error` entry covers every other
        let c = cfg(&[("pytest.ini", "[pytest]\nfilterwarnings =\n    error\n")]).unwrap();
        assert!(c.lists("error::X", &l.covering));
    }

    #[test]
    fn pytest_settings_are_added_to_a_new_table() {
        let py = "[project]\nname = \"x\"\n";
        let c = cfg(&[("pyproject.toml", py)]).unwrap();
        assert_eq!(
            with_pytest_setup(py, &c, &want()).unwrap(),
            "[project]\nname = \"x\"\n\n[tool.pytest.ini_options]\naddopts = \"--strict-markers --disable-socket\"\nxfail_strict = true\ntimeout = 120\nfilterwarnings = [\n    \"error::pydantic.warnings.PydanticDeprecationWarning\",\n]\n"
        );
    }

    #[test]
    fn pytest_settings_are_added_to_what_the_project_has() {
        let py = "[tool.pytest.ini_options]\naddopts = \"-ra\"\nfilterwarnings = [\n    \"ignore::DeprecationWarning:botocore.*\",\n]\n\n[tool.ruff]\nline-length = 100\n";
        let c = cfg(&[("pyproject.toml", py)]).unwrap();
        assert_eq!(
            with_pytest_setup(py, &c, &want()).unwrap(),
            "[tool.pytest.ini_options]\naddopts = \"-ra --strict-markers --disable-socket\"\nfilterwarnings = [\n    \"ignore::DeprecationWarning:botocore.*\",\n    \"error::pydantic.warnings.PydanticDeprecationWarning\",\n]\nxfail_strict = true\ntimeout = 120\n\n[tool.ruff]\nline-length = 100\n"
        );
        // pytest 9's table: lists, and a plugin's setting as a string
        let py = "[tool.pytest]\naddopts = [\"-ra\"]\n";
        let c = cfg(&[("pyproject.toml", py)]).unwrap();
        assert_eq!(
            with_pytest_setup(py, &c, &want()).unwrap(),
            "[tool.pytest]\naddopts = [\"-ra\", \"--strict-markers\", \"--disable-socket\"]\nxfail_strict = true\ntimeout = \"120\"\nfilterwarnings = [\n    \"error::pydantic.warnings.PydanticDeprecationWarning\",\n]\n"
        );
    }

    #[test]
    fn pytest_ini_settings_are_added_in_place() {
        let ini = "[pytest]\naddopts = -ra\nfilterwarnings =\n    ignore::UserWarning\ntestpaths = tests\n";
        let c = cfg(&[("pytest.ini", ini)]).unwrap();
        assert_eq!(
            with_pytest_setup(ini, &c, &want()).unwrap(),
            "[pytest]\nxfail_strict = true\ntimeout = 120\naddopts = -ra --strict-markers --disable-socket\nfilterwarnings =\n    ignore::UserWarning\n    error::pydantic.warnings.PydanticDeprecationWarning\ntestpaths = tests\n"
        );
        let cfgfile = "[metadata]\nname = x\n\n[tool:pytest]\naddopts =\n  -ra\n  -q\n";
        let c = cfg(&[("setup.cfg", cfgfile)]).unwrap();
        let w = SettingsSetup {
            options: vec!["--strict-config".into()],
            ..SettingsSetup::default()
        };
        assert_eq!(
            with_pytest_setup(cfgfile, &c, &w).unwrap(),
            "[metadata]\nname = x\n\n[tool:pytest]\naddopts =\n  -ra\n  -q\n  --strict-config\n"
        );
    }
}
