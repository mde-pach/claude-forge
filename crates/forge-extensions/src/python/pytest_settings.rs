//! The setup action `settings` (pack `python/pytest`): a tool's settings in the file it reads them from, as the
//! action's `layout` says it keeps them, and the plugins they need, proposed as development packages (the unit's
//! package manager's `add-dev` operation adds them, spec 05.82). Each edit only adds: a value the project set is
//! never changed, and a file whose shape these edits do not understand is left alone.
//!
//! What the request does not give, and how this code does without it:
//! - the tool's config places (its tool file's `config.locations`): pytest's, below ([`PLACES`]);
//! - which rules are active: the `entries` a rule expects are not added;
//! - the Compose services the tests connect to: only the `local` dependencies make the local options.

use std::collections::{BTreeMap, BTreeSet};

use forge_sdk::setup::{DevPackage, FileEdit, SetupResponse};
use forge_sdk::{Registry, kind};
use serde::Deserialize;

use crate::support::text::and_list;
use crate::support::{ExtError, Setup, propose, regex};

/// The ecosystem pytest and its plugins are packages of.
const ECOSYSTEM: &str = "pypi";

/// Where pytest reads its settings, in the order it picks them (its tool file's `config.locations`).
const PLACES: &[Place] = &[
    Place { file: "pytest.ini", at: At::Section { name: "pytest", even_without: true } },
    Place { file: ".pytest.ini", at: At::Section { name: "pytest", even_without: true } },
    Place { file: "pyproject.toml", at: At::Table("tool.pytest") },
    Place { file: "tox.ini", at: At::Section { name: "pytest", even_without: false } },
    Place { file: "setup.cfg", at: At::Section { name: "tool:pytest", even_without: false } },
];

/// Registers `settings`.
pub(super) fn register(r: &mut Registry) {
    r.add::<kind::SetupAction>("settings", |req, _| propose(req, code));
}

/// A config place: a file, and where in it the settings are.
struct Place {
    file: &'static str,
    at: At,
}

/// Where in a config file the settings are.
enum At {
    /// An INI section; `even_without`: the file is the tool's even when it has no such section.
    Section { name: &'static str, even_without: bool },
    /// A TOML table (a dotted path).
    Table(&'static str),
}

/// The action's value. Its `with` (the package managers' commands) is not read: the unit's package manager adds
/// the plugins.
#[derive(Debug, Clone, Deserialize)]
struct SettingsValue {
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
    /// `set {settings} in {file}`.
    what: String,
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
    value: String,
}

/// A plugin, offered where the settings do not turn it off, the project has none of `unless_deps`; with its
/// settings where the project has none of `unless_opts` / `unless_keys`, else alone where it is not declared (the
/// tool refuses those settings without it).
#[derive(Debug, Clone, Deserialize)]
struct Plugin {
    package: String,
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
}

/// A setting the tool has in several forms (`set`), added as an option or a key where the project has it in none.
#[derive(Debug, Clone, Deserialize)]
struct Strict {
    set: Forms,
    #[serde(default)]
    option: Option<String>,
    #[serde(default)]
    key: Option<String>,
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

/// The file the tool reads its settings from.
#[derive(Debug, Clone, PartialEq, Eq)]
enum SettingsFile {
    /// An INI file's section.
    Ini { file: String, section: String },
    /// A TOML file's table holding them, natively (lists as lists) or in its `legacy` sub-table.
    Toml { file: String, table: String, form: TomlForm },
    /// A TOML file without the tool's table yet.
    NewToml { file: String, table: String },
}

/// How a TOML table holds the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TomlForm {
    /// The table itself: options a list, numbers as strings (pytest 9's `[tool.pytest]`).
    Native,
    /// Its `legacy` sub-table, INI-style: options one string.
    Legacy,
}

impl SettingsFile {
    fn path(&self) -> &str {
        match self {
            SettingsFile::Ini { file, .. } | SettingsFile::Toml { file, .. } | SettingsFile::NewToml { file, .. } => {
                file
            }
        }
    }
}

/// The tool's settings as the project has them.
#[derive(Debug, Clone)]
struct Settings {
    file: SettingsFile,
    /// The options setting, one token each.
    options: Vec<String>,
    /// The other scalar settings, as text.
    keys: BTreeMap<String, String>,
}

impl Settings {
    /// Whether the options have `name` (`--allow-hosts` matches `--allow-hosts=…`).
    fn has_opt(&self, name: &str) -> bool {
        self.options.iter().any(|t| t.split('=').next() == Some(name))
    }

    /// Whether the options turn `plugin` off, as the layout's `plugin_off` says.
    fn disables(&self, layout: &Layout, plugin: &str) -> bool {
        let Some(off) = &layout.plugin_off else {
            return false;
        };
        let value = off.value.replace("{plugin}", plugin);
        self.options.iter().enumerate().any(|(i, t)| {
            *t == format!("{}{value}", off.option)
                || (*t == off.option && self.options.get(i + 1).is_some_and(|n| *n == value))
        })
    }

    fn has_key(&self, key: &str) -> bool {
        self.keys.contains_key(key)
    }

    fn key_true(&self, key: &str) -> bool {
        self.keys.get(key).is_some_and(|v| matches!(v.to_lowercase().as_str(), "true" | "1" | "yes" | "on"))
    }

    /// Whether the project has a setting in one of its forms.
    fn has(&self, set: &Forms) -> bool {
        set.options.iter().any(|o| self.has_opt(o))
            || set.keys.iter().any(|k| self.has_key(k))
            || set.on.iter().any(|k| self.key_true(k))
    }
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

/// What to add to the settings.
#[derive(Debug, Clone, Default)]
struct Want {
    options: Vec<String>,
    keys: Vec<(String, Setting)>,
}

impl Want {
    fn is_empty(&self) -> bool {
        self.options.is_empty() && self.keys.is_empty()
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

/// PEP 503's normal form of a package name.
fn normalise(name: &str) -> String {
    regex!(r"[-_.]+").replace_all(&name.to_lowercase(), "-").into_owned()
}

fn code(setup: &Setup<'_>) -> Result<SetupResponse, ExtError> {
    let value: SettingsValue = setup.value()?;
    let layout = &value.layout;
    let Some(cfg) = read_settings(setup, layout)? else {
        return Ok(SetupResponse::NothingToDo);
    };
    let deps: BTreeSet<String> = setup.dependencies(ECOSYSTEM).map(|(n, _)| normalise(n)).collect();
    let declared = |n: &str| deps.contains(&normalise(n));
    let mut add: Vec<String> = Vec::new();
    let mut want = Want::default();
    let mut chosen: Vec<(&Plugin, Brings)> = Vec::new();
    for p in &value.plugins {
        if p.unless_deps.iter().any(|d| declared(d)) || cfg.disables(layout, &p.plugin) {
            continue;
        }
        let set = p.unless_opts.iter().any(|o| cfg.has_opt(o)) || p.unless_keys.iter().any(|k| cfg.has_key(k));
        let have = declared(&p.package);
        if set {
            // its settings are there without the plugin: the tool refuses them, so the plugin is offered alone
            if !have {
                add.push(p.package.clone());
                chosen.push((p, Brings::Nothing));
            }
            continue;
        }
        if !have {
            add.push(p.package.clone());
        }
        want.options.extend(p.options.iter().cloned());
        if !p.local_options.is_empty() && value.local.iter().any(|d| declared(d)) {
            want.options.extend(p.local_options.iter().cloned());
        }
        for (k, v) in &p.keys {
            let s = Setting::of(v).ok_or_else(|| ExtError::Unusable {
                what: format!("the setting {k} of {}", p.package),
                why: "neither a boolean nor an integer".to_owned(),
            })?;
            want.keys.push((k.clone(), s));
        }
        let brings = if p.options.is_empty() && p.keys.is_empty() { Brings::Nothing } else { Brings::Settings };
        chosen.push((p, brings));
    }
    for st in value.strict.iter().filter(|st| !cfg.has(&st.set)) {
        want.options.extend(st.option.iter().cloned());
        want.keys.extend(st.key.iter().map(|k| (k.clone(), Setting::Bool(true))));
    }
    let file = cfg.file.path().to_owned();
    let before = setup.read(&file)?.unwrap_or_default();
    let after = if want.is_empty() { None } else { with_settings(&before, &cfg, layout, &want) };
    if after.is_none() {
        // a file it cannot edit: only the plugins that need no setting
        add.retain(|a| chosen.iter().any(|(p, b)| p.package == *a && *b == Brings::Nothing));
    }
    if add.is_empty() && after.is_none() {
        return Ok(SetupResponse::NothingToDo);
    }
    let mut what = Vec::new();
    if !add.is_empty() {
        what.push(format!("add {}", and_list(&add)));
    }
    let mut edits = Vec::new();
    if let Some(content) = after {
        let mut settings = want.options.clone();
        settings.extend(want.keys.iter().map(|(k, _)| k.clone()));
        what.push(value.what.replace("{settings}", &and_list(&settings)).replace("{file}", &file));
        edits.push(FileEdit::Write { path: file, content });
    }
    Ok(SetupResponse::Proposed {
        what: what.join("; "),
        edits,
        packages: add.into_iter().map(|name| DevPackage { name, version: String::new() }).collect(),
    })
}

/// The tool's settings from the file it reads (the first place that holds); else the first TOML place's file, where
/// they are added in a new table; `None` when there is none of those files.
fn read_settings(setup: &Setup<'_>, layout: &Layout) -> Result<Option<Settings>, ExtError> {
    for p in PLACES {
        let Some(text) = setup.read(p.file)? else {
            continue;
        };
        match &p.at {
            At::Section { name, even_without } => {
                let section = ini_section(&text, name);
                if section.is_some() || *even_without {
                    return Ok(Some(ini_settings(&text, p.file, name, section, layout)));
                }
            }
            At::Table(table) => {
                let Some(doc) = text.parse::<toml::Table>().ok() else {
                    return Ok(None);
                };
                let mut parts = table.split('.');
                let mut v = parts.next().and_then(|k| doc.get(k));
                for k in parts {
                    v = v.and_then(|x| x.get(k));
                }
                if let Some(tool) = v.and_then(toml::Value::as_table) {
                    let legacy = layout.legacy.as_deref().and_then(|l| tool.get(l)).and_then(toml::Value::as_table);
                    let (form, opts) = match legacy {
                        Some(o) => (TomlForm::Legacy, o),
                        None => (TomlForm::Native, tool),
                    };
                    let file = SettingsFile::Toml { file: p.file.to_owned(), table: (*table).to_owned(), form };
                    return Ok(Some(toml_settings(opts, file, layout)));
                }
            }
        }
    }
    for p in PLACES {
        if let At::Table(table) = p.at
            && setup.read(p.file)?.is_some()
        {
            let file = SettingsFile::NewToml { file: p.file.to_owned(), table: table.to_owned() };
            return Ok(Some(Settings { file, options: Vec::new(), keys: BTreeMap::new() }));
        }
    }
    Ok(None)
}

fn toml_settings(opts: &toml::Table, file: SettingsFile, layout: &Layout) -> Settings {
    let options = match opts.get(&layout.options) {
        // a list's items are single arguments, but one may hold several ("-p no:x")
        Some(toml::Value::Array(a)) => {
            a.iter().filter_map(toml::Value::as_str).flat_map(str::split_whitespace).map(str::to_owned).collect()
        }
        Some(toml::Value::String(s)) => s.split_whitespace().map(str::to_owned).collect(),
        _ => Vec::new(),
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
    Settings { file, options, keys }
}

fn ini_settings(text: &str, file: &str, section: &str, at: Option<(usize, usize)>, layout: &Layout) -> Settings {
    let mut c = Settings {
        file: SettingsFile::Ini { file: file.to_owned(), section: section.to_owned() },
        options: Vec::new(),
        keys: BTreeMap::new(),
    };
    let Some((head, end)) = at else { return c };
    let lines: Vec<&str> = text.lines().collect();
    for (k, first, last) in ini_keys(&lines, head, end) {
        let v = ini_value(&lines, first, last);
        if k == layout.options {
            c.options = v.split_whitespace().map(str::to_owned).collect();
        } else if k != layout.list {
            c.keys.insert(k, v);
        }
    }
    c
}

/// An INI section's header line and the line after its last.
fn ini_section(text: &str, section: &str) -> Option<(usize, usize)> {
    let lines: Vec<&str> = text.lines().collect();
    let header = format!("[{section}]");
    let head = lines.iter().position(|l| l.trim() == header)?;
    let end =
        lines[head + 1..].iter().position(|l| l.trim_start().starts_with('[')).map_or(lines.len(), |i| head + 1 + i);
    Some((head, end))
}

/// Each key of an INI section: (key, first line, last line of its value).
fn ini_keys(lines: &[&str], head: usize, end: usize) -> Vec<(String, usize, usize)> {
    let mut out: Vec<(String, usize, usize)> = Vec::new();
    for (i, l) in lines.iter().enumerate().take(end).skip(head + 1) {
        if let Some(c) = regex!(r"^([A-Za-z0-9_.-]+)\s*[=:]").captures(l) {
            out.push((c[1].to_owned(), i, i));
        } else if (l.starts_with(' ') || l.starts_with('\t'))
            && !l.trim().is_empty()
            && let Some(last) = out.last_mut()
            && last.2 + 1 == i
        {
            last.2 = i;
        }
    }
    out
}

/// The value of an INI key whose lines are `first..=last`: the text after `=` or `:`, then its continuation
/// lines, trimmed, one per line.
fn ini_value(lines: &[&str], first: usize, last: usize) -> String {
    let head = lines[first].split_once(['=', ':']).map_or("", |(_, v)| v).trim();
    let mut parts = vec![head.to_owned()];
    parts.extend(lines[first + 1..=last].iter().map(|l| l.trim().to_owned()));
    parts.retain(|p| !p.is_empty());
    parts.join("\n")
}

/// The text of the settings file with `want` added; `None` when it cannot be edited as such.
fn with_settings(text: &str, cfg: &Settings, layout: &Layout, want: &Want) -> Option<String> {
    match &cfg.file {
        SettingsFile::Ini { section, .. } => ini_with(text, section, layout, want),
        SettingsFile::Toml { table, form, .. } => toml_with(text, table, *form, layout, want),
        SettingsFile::NewToml { table, .. } => {
            let form = if layout.legacy.is_some() { TomlForm::Legacy } else { TomlForm::Native };
            toml_with(text, table, form, layout, want)
        }
    }
}

fn ini_with(text: &str, section: &str, layout: &Layout, want: &Want) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let (head, end) = match ini_section(text, section) {
        Some(r) => r,
        // an empty file: the section is added
        None if text.trim().is_empty() => {
            return ini_with(&format!("[{section}]\n"), section, layout, want);
        }
        None => return None,
    };
    let keys = ini_keys(&lines, head, end);
    let mut after: Vec<(usize, String)> = Vec::new();
    let mut replace: BTreeMap<usize, String> = BTreeMap::new();
    let mut new_keys: Vec<String> = Vec::new();
    if !want.options.is_empty() {
        let opts = want.options.join(" ");
        match keys.iter().find(|(n, _, _)| *n == layout.options).map(|(_, f, l)| (*f, *l)) {
            Some((first, last)) if last == first => {
                replace.insert(first, format!("{} {opts}", lines[first].trim_end()));
            }
            Some((_, last)) => {
                let l = lines[last];
                after.push((last, format!("{}{opts}", &l[..l.len() - l.trim_start().len()])));
            }
            None => new_keys.push(format!("{} = {opts}", layout.options)),
        }
    }
    new_keys.extend(want.keys.iter().map(|(k, v)| format!("{k} = {}", v.text())));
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

/// The settings added in TOML: in the table itself (native: options a list, a number a string), else in its
/// `legacy` sub-table (INI-style: options one string).
fn toml_with(text: &str, table: &str, form: TomlForm, layout: &Layout, want: &Want) -> Option<String> {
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
    if form == TomlForm::Legacy {
        let legacy = layout.legacy.as_deref()?;
        t = t.entry(legacy).or_insert_with(|| Item::Table(Table::new())).as_table_mut()?;
    }
    if !want.options.is_empty() {
        match t.get_mut(&layout.options) {
            Some(item) => {
                if let Some(s) = item.as_str() {
                    let joined = format!("{} {}", s.trim_end(), want.options.join(" "));
                    *item = value(joined.trim_start());
                } else if let Some(a) = item.as_array_mut() {
                    // a new item formatted as the array's last one
                    let decor = a
                        .iter()
                        .last()
                        .map(|v| v.decor().clone())
                        .filter(|d| d.prefix().and_then(|p| p.as_str()).is_some_and(|p| !p.is_empty()));
                    for o in &want.options {
                        match &decor {
                            Some(d) => {
                                let mut v = Value::from(o.as_str());
                                *v.decor_mut() = d.clone();
                                a.push_formatted(v);
                            }
                            None => a.push(o.as_str()),
                        }
                    }
                } else {
                    return None;
                }
            }
            None if form == TomlForm::Native => {
                let a: toml_edit::Array = want.options.iter().map(String::as_str).collect();
                t.insert(&layout.options, value(a));
            }
            None => {
                t.insert(&layout.options, value(want.options.join(" ")));
            }
        }
    }
    for (k, v) in &want.keys {
        let item = match (v, form) {
            (Setting::Bool(b), _) => value(*b),
            // a native table wants a plugin's number as a string
            (Setting::Int(n), TomlForm::Native) => value(n.to_string()),
            (Setting::Int(n), TomlForm::Legacy) => value(*n),
        };
        t.insert(k, item);
    }
    let out = doc.to_string();
    out.parse::<toml::Table>().ok().map(|_| out)
}
