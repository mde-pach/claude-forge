//! The tool's settings file: the settings read from the first config place that holds them, and its text with
//! settings added (to an INI section, or a TOML table natively or in its `legacy` sub-table).

use std::collections::BTreeMap;
use std::ops::ControlFlow;

use forge_core::ini;
use forge_core::keypath::{Segments, is_on};
use forge_sdk::action::ConfigPlace;

use super::{Forms, Layout, Setting, Want};
use crate::support::{ExtError, Setup};

/// The file the tool reads its settings from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum SettingsFile {
    /// An INI file's section.
    Ini { file: String, section: String },
    /// A TOML file's table holding them, natively (lists as lists) or in its `legacy` sub-table.
    Toml { file: String, table: Segments, form: TomlForm },
    /// A TOML file without the tool's table yet.
    NewToml { file: String, table: Segments },
}

/// How a TOML table holds the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TomlForm {
    /// The table itself: options a list, numbers as strings (pytest 9's `[tool.pytest]`).
    Native,
    /// Its `legacy` sub-table, INI-style: options one string.
    Legacy,
}

impl SettingsFile {
    pub(super) fn path(&self) -> &str {
        match self {
            SettingsFile::Ini { file, .. } | SettingsFile::Toml { file, .. } | SettingsFile::NewToml { file, .. } => {
                file
            }
        }
    }
}

/// The tool's settings as the project has them.
#[derive(Debug, Clone)]
pub(super) struct Settings {
    pub(super) file: SettingsFile,
    /// The options setting, one token each.
    options: Vec<String>,
    /// The other scalar settings, as text.
    keys: BTreeMap<String, String>,
}

impl Settings {
    /// Whether the options have `name` (`--allow-hosts` matches `--allow-hosts=…`).
    pub(super) fn has_opt(&self, name: &str) -> bool {
        self.options.iter().any(|t| t.split('=').next() == Some(name))
    }

    /// Whether the options turn `plugin` off, as the layout's `plugin_off` says.
    pub(super) fn disables(&self, layout: &Layout, plugin: &str) -> bool {
        let Some(off) = &layout.plugin_off else {
            return false;
        };
        let value = forge_core::template::fill(&off.value, &[("plugin", plugin)]);
        self.options.iter().enumerate().any(|(i, t)| {
            *t == format!("{}{value}", off.option)
                || (*t == off.option && self.options.get(i + 1).is_some_and(|n| *n == value))
        })
    }

    pub(super) fn has_key(&self, key: &str) -> bool {
        self.keys.contains_key(key)
    }

    fn key_on(&self, key: &str) -> bool {
        self.keys.get(key).is_some_and(|v| is_on(&serde_json::Value::from(v.as_str())))
    }

    /// Whether the project has a setting in one of its forms.
    pub(super) fn has(&self, set: &Forms) -> bool {
        set.options.iter().any(|o| self.has_opt(o))
            || set.keys.iter().any(|k| self.has_key(k))
            || set.on.iter().any(|k| self.key_on(k))
    }
}

/// The tool's settings from the file it reads (the first of its config places that holds); else the first TOML
/// place's file, where they are added in a new table; `None` when there is none of those files.
pub(super) fn read_settings(setup: &Setup<'_>, tool: &str, layout: &Layout) -> Result<Option<Settings>, ExtError> {
    let places = setup.req.config(tool)?;
    for p in places {
        let Some(text) = setup.read(&p.file)? else {
            continue;
        };
        if let ControlFlow::Break(found) = place_settings(p, &text, layout) {
            return Ok(found);
        }
    }
    for p in places {
        if let Some(table) = &p.table
            && setup.read(&p.file)?.is_some()
        {
            let file = SettingsFile::NewToml { file: p.file.clone(), table: table.clone() };
            return Ok(Some(Settings { file, options: Vec::new(), keys: BTreeMap::new() }));
        }
    }
    Ok(None)
}

/// The settings a config place's text holds: `Break` with them (with none for a file that does not parse),
/// `Continue` when it holds none.
fn place_settings(p: &ConfigPlace, text: &str, layout: &Layout) -> ControlFlow<Option<Settings>> {
    let read = match p.read(text) {
        Ok(read) => read,
        // a file that does not parse holds settings nobody can read: nothing is added elsewhere
        Err(_) if p.table.is_some() || p.always => return ControlFlow::Break(None),
        Err(_) => return ControlFlow::Continue(()),
    };
    let opts = read.as_ref().and_then(serde_json::Value::as_object);
    if let Some(section) = &p.section {
        if read.is_none() && !p.always {
            return ControlFlow::Continue(());
        }
        let file = SettingsFile::Ini { file: p.file.clone(), section: section.clone() };
        return ControlFlow::Break(Some(settings(opts.unwrap_or(&serde_json::Map::new()), file, layout)));
    }
    let Some(table) = &p.table else {
        return ControlFlow::Continue(());
    };
    let Some(tool) = opts else {
        return ControlFlow::Continue(());
    };
    let (form, opts) = match layout.legacy.as_deref().and_then(|l| tool.get(l)).and_then(serde_json::Value::as_object) {
        Some(o) => (TomlForm::Legacy, o),
        None => (TomlForm::Native, tool),
    };
    let file = SettingsFile::Toml { file: p.file.clone(), table: table.clone(), form };
    ControlFlow::Break(Some(settings(opts, file, layout)))
}

/// The settings of a TOML table or an INI section, as read: the options setting split into tokens, the other
/// scalar settings as text.
fn settings(opts: &serde_json::Map<String, serde_json::Value>, file: SettingsFile, layout: &Layout) -> Settings {
    use serde_json::Value as J;
    let options = match opts.get(&layout.options) {
        // a list's items are single arguments, but one may hold several ("-p no:x")
        Some(J::Array(a)) => {
            a.iter().filter_map(J::as_str).flat_map(str::split_whitespace).map(str::to_owned).collect()
        }
        Some(J::String(s)) => s.split_whitespace().map(str::to_owned).collect(),
        _ => Vec::new(),
    };
    let keys = opts
        .iter()
        .filter(|(k, _)| **k != layout.options && **k != layout.list)
        .filter_map(|(k, v)| {
            let text = match v {
                J::String(s) => s.clone(),
                J::Bool(b) => b.to_string(),
                J::Number(n) => n.to_string(),
                _ => return None,
            };
            Some((k.clone(), text))
        })
        .collect();
    Settings { file, options, keys }
}

/// The table with `options` added to its options setting `key`: to its string, or to its array (formatted as its
/// last item); else as a new setting (native: a list; legacy: one string). `None` when it is neither.
fn toml_options(t: &mut dyn toml_edit::TableLike, form: TomlForm, key: &str, options: &[String]) -> Option<()> {
    use toml_edit::{Value, value};
    let Some(item) = t.get_mut(key) else {
        let new = match form {
            TomlForm::Native => value(options.iter().map(String::as_str).collect::<toml_edit::Array>()),
            TomlForm::Legacy => value(options.join(" ")),
        };
        t.insert(key, new);
        return Some(());
    };
    if let Some(s) = item.as_str() {
        let joined = format!("{} {}", s.trim_end(), options.join(" "));
        *item = value(joined.trim_start());
        return Some(());
    }
    let a = item.as_array_mut()?;
    // a new item formatted as the array's last one
    let decor = a
        .iter()
        .last()
        .map(|v| v.decor().clone())
        .filter(|d| d.prefix().and_then(|p| p.as_str()).is_some_and(|p| !p.is_empty()));
    for o in options {
        let Some(d) = &decor else {
            a.push(o.as_str());
            continue;
        };
        let mut v = Value::from(o.as_str());
        *v.decor_mut() = d.clone();
        a.push_formatted(v);
    }
    Some(())
}

/// The text of the settings file with `want` added; `None` when it cannot be edited as such.
pub(super) fn with_settings(text: &str, cfg: &Settings, layout: &Layout, want: &Want) -> Option<String> {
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
    let mut out = text.to_owned();
    if !want.options.is_empty() {
        out = ini::extend(&out, section, &layout.options, &want.options.join(" ")).ok()?;
    }
    for (k, v) in &want.keys {
        out = ini::add_key(&out, section, k, &v.text()).ok()?;
    }
    Some(out)
}

/// The settings added in TOML: in the table itself (native: options a list, a number a string), else in its
/// `legacy` sub-table (INI-style: options one string).
fn toml_with(text: &str, table: &Segments, form: TomlForm, layout: &Layout, want: &Want) -> Option<String> {
    use toml_edit::{DocumentMut, value};
    let mut doc: DocumentMut = text.parse().ok()?;
    let table = match form {
        TomlForm::Legacy => table.child(layout.legacy.as_deref()?),
        TomlForm::Native => table.clone(),
    };
    let t = forge_core::toml_doc::table_mut(doc.as_table_mut(), &table)?;
    if !want.options.is_empty() {
        toml_options(t, form, &layout.options, &want.options)?;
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
    forge_core::toml_doc::parse(&out).ok().map(|_| out)
}
