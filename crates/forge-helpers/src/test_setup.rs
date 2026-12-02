//! The test setup `forge apply` offers (§3.5), as edits of the project's own config files: a
//! tool's settings in the file it reads them from (the `settings` action: pytest's), where its
//! data (`SettingsOp`'s layout) says how the tool keeps them, and a JavaScript test runner's
//! config, where the offer's data (`runners`' `edit`) says its keys go.
//! Each edit only adds: a value the project set is never changed, and a file whose shape is not
//! the one these edits understand is left alone (`None`).

use std::collections::BTreeMap;

use forge_packs::adapter::ConfigPlace;
use forge_packs::offer::{RunnerEdits, SettingsLayout, SettingsSet};

use regex::Regex;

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
pub fn settings(
    read: &dyn Fn(&str) -> Option<String>,
    places: &[ConfigPlace],
    layout: &SettingsLayout,
) -> Option<Settings> {
    for p in places {
        let Some(t) = read(&p.file) else { continue };
        match (&p.section, &p.table) {
            (Some(section), _) => {
                if p.always || section_range(&t, section).is_some() {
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

/// The lines of an INI section: (header line, end line exclusive).
fn section_range(text: &str, section: &str) -> Option<(usize, usize)> {
    let lines: Vec<&str> = text.lines().collect();
    let head = lines
        .iter()
        .position(|l| l.trim() == format!("[{section}]"))?;
    let end = lines[head + 1..]
        .iter()
        .position(|l| l.trim_start().starts_with('['))
        .map_or(lines.len(), |i| head + 1 + i);
    Some((head, end))
}

/// Each key of an INI section: (key, first line, last line of its value).
fn ini_keys(lines: &[&str], head: usize, end: usize) -> Vec<(String, usize, usize)> {
    let key = Regex::new(r"^([A-Za-z0-9_.-]+)\s*[=:]").expect("regex");
    let mut out: Vec<(String, usize, usize)> = Vec::new();
    for (i, l) in lines.iter().enumerate().take(end).skip(head + 1) {
        if let Some(c) = key.captures(l) {
            out.push((c[1].to_string(), i, i));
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

fn ini_value(lines: &[&str], first: usize, last: usize) -> String {
    let head = lines[first]
        .split_once(['=', ':'])
        .map_or("", |(_, v)| v)
        .trim();
    let mut parts = vec![head.to_string()];
    parts.extend(lines[first + 1..=last].iter().map(|l| l.trim().to_string()));
    parts.retain(|p| !p.is_empty());
    parts.join("\n")
}

fn ini_config(text: &str, file: &str, section: &str, layout: &SettingsLayout) -> Option<Settings> {
    let lines: Vec<&str> = text.lines().collect();
    let (head, end) = section_range(text, section).unwrap_or((usize::MAX, 0));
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
    for (k, first, last) in ini_keys(&lines, head, end) {
        let v = ini_value(&lines, first, last);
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
    let (head, end) = match section_range(text, section) {
        Some(r) => r,
        // an empty file: the section is added
        None if text.trim().is_empty() => {
            return ini_with(&format!("[{section}]\n"), section, layout, want);
        }
        None => return None,
    };
    let keys = ini_keys(&lines, head, end);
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

/// A config edit for the JavaScript test runners: its new text, and what it added.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnerEdit {
    pub text: String,
    pub setup: bool,
    pub shuffle: bool,
}

/// A test runner's config (`text`, `None`: there is none) with its setup file loaded and a random
/// order on, as the offer's `edit` says (`forge_packs::offer::RunnerEdits`): where it has
/// neither. By the file's kind: JSON (`.json`: the object `under` names for the file, else the
/// root), TOML (`.toml`: the `table`), else code (the keys go first in the one object `object`
/// opens; a created one is `created`). A key the config has (in code, any word of its path) is
/// left alone, a config with a `skip` key gets nothing, and a file whose shape is not one of these
/// is left alone (`None`).
pub fn with_runner_setup(
    file: &str,
    text: Option<&str>,
    edit: &RunnerEdits,
    setup: Option<&str>,
    shuffle: bool,
) -> Option<RunnerEdit> {
    if file.ends_with(".json") {
        let under = edit.under.get(file).map(String::as_str);
        return json_runner(text.unwrap_or(""), under, edit, setup, shuffle);
    }
    if file.ends_with(".toml") {
        return toml_runner(text.unwrap_or(""), edit, setup, shuffle);
    }
    code_runner(text, edit, setup, shuffle)
}

/// A key path's member in code: `a.b` with `v` is `a: { b: v }`.
fn code_member(path: &str, value: &str) -> String {
    let parts: Vec<&str> = path.split('.').collect();
    let mut m = value.to_string();
    for (i, p) in parts.iter().enumerate().rev() {
        m = if i + 1 == parts.len() {
            format!("{p}: {m}")
        } else {
            format!("{p}: {{ {m} }}")
        };
    }
    m
}

fn code_runner(
    text: Option<&str>,
    edit: &RunnerEdits,
    setup: Option<&str>,
    shuffle: bool,
) -> Option<RunnerEdit> {
    let member_setup = |s: &str| code_member(&edit.setup, &format!("[\"{s}\"]"));
    let member_shuffle = || code_member(&edit.shuffle, "true");
    let Some(t) = text else {
        // a created config: the members on lines of their own, where `{members}` is
        let created = edit.created.as_deref()?;
        let mut items = Vec::new();
        if let Some(s) = setup {
            items.push(member_setup(s));
        }
        if shuffle {
            items.push(member_shuffle());
        }
        if items.is_empty() {
            return None;
        }
        let line = created.lines().find(|l| l.contains("{members}"))?;
        let indent = &line[..line.len() - line.trim_start().len()];
        let block: String = items.iter().map(|i| format!("{indent}{i},\n")).collect();
        return Some(RunnerEdit {
            text: created.replace(&format!("{line}\n"), &block),
            setup: setup.is_some(),
            shuffle,
        });
    };
    let word = |w: &str| {
        Regex::new(&format!(r"\b{}\b", regex::escape(w)))
            .expect("regex")
            .is_match(t)
    };
    if edit.skip.iter().any(|k| word(k)) {
        return None;
    }
    let re = Regex::new(edit.object.as_deref()?).ok()?;
    let found: Vec<_> = re.find_iter(t).collect();
    let [m] = found.as_slice() else {
        return None;
    };
    let has = |path: &str| path.split('.').any(&word);
    let setup = setup.filter(|_| !has(&edit.setup));
    let shuffle = shuffle && !has(&edit.shuffle);
    let mut items = Vec::new();
    if let Some(s) = setup {
        items.push(member_setup(s));
    }
    if shuffle {
        items.push(member_shuffle());
    }
    if items.is_empty() {
        return None;
    }
    Some(RunnerEdit {
        text: insert_members(t, m.end(), &items, ","),
        setup: setup.is_some(),
        shuffle,
    })
}

fn toml_runner(
    text: &str,
    edit: &RunnerEdits,
    setup: Option<&str>,
    shuffle: bool,
) -> Option<RunnerEdit> {
    use toml_edit::{Array, DocumentMut, Item, Table, value};
    let mut doc: DocumentMut = text.parse().ok()?;
    let mut t = doc.as_table_mut();
    for part in edit.table.as_deref()?.split('.') {
        t = t
            .entry(part)
            .or_insert_with(|| Item::Table(Table::new()))
            .as_table_mut()?;
    }
    if edit.skip.iter().any(|k| t.contains_key(k)) {
        return None;
    }
    let setup = setup.filter(|_| !t.contains_key(&edit.setup));
    let shuffle = shuffle && !t.contains_key(&edit.shuffle);
    if setup.is_none() && !shuffle {
        return None;
    }
    if let Some(s) = setup {
        let a: Array = [s].into_iter().collect();
        t.insert(&edit.setup, value(a));
    }
    if shuffle {
        t.insert(&edit.shuffle, value(true));
    }
    let mut out = doc.to_string();
    if text.is_empty() {
        out = out.trim_start().to_string();
    }
    Some(RunnerEdit {
        text: out,
        setup: setup.is_some(),
        shuffle,
    })
}

/// `t` with `items` inserted as the first members of the object or array whose opening bracket
/// ends at `at`: on lines of their own, indented as the next line, when the members are on lines
/// of their own; inline otherwise. `sep` follows each one but the last of an empty object
/// (`","`; JSON's last member takes none).
fn insert_members(t: &str, at: usize, items: &[String], sep: &str) -> String {
    let rest = &t[at..];
    let spaces = rest.len() - rest.trim_start_matches([' ', '\t']).len();
    let next = &rest[spaces..];
    let empty = next.starts_with(['}', ']']);
    let (insert, skip) = if empty {
        (format!(" {} ", items.join(", ")), spaces)
    } else if next.starts_with('\n') || next.starts_with("\r\n") {
        let line = next.trim_start_matches(['\r', '\n']);
        let mut indent: String = line
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        if line.trim_start().starts_with(['}', ']']) {
            indent.push_str("  ");
            let last = items.len() - 1;
            let text: String = items
                .iter()
                .enumerate()
                .map(|(i, x)| format!("\n{indent}{x}{}", if i < last { "," } else { sep }))
                .collect();
            (text, 0)
        } else {
            let text: String = items.iter().map(|i| format!("\n{indent}{i},")).collect();
            (text, 0)
        }
    } else {
        (format!(" {},", items.join(", ")), 0)
    };
    format!("{}{insert}{}", &t[..at], &t[at + skip..])
}

/// [`with_runner_setup`] on JSON: the edit is made in the text (its formatting kept) and then
/// checked: the file must parse to what it was, with only these keys added. `under`: the key of
/// the object the settings go in (added when the file has none), else the root.
fn json_runner(
    text: &str,
    under: Option<&str>,
    edit: &RunnerEdits,
    setup: Option<&str>,
    randomize: bool,
) -> Option<RunnerEdit> {
    use serde_json::{Value, json};
    let before: Value = serde_json::from_str(text).ok()?;
    let root = before.as_object()?;
    let cfg = if let Some(key) = under {
        match root.get(key) {
            Some(Value::Object(o)) => Some(o),
            Some(_) => return None,
            None => None,
        }
    } else {
        Some(root)
    };
    if cfg.is_some_and(|c| edit.skip.iter().any(|k| c.contains_key(k))) {
        return None;
    }
    let (list_key, on_key) = (edit.setup.as_str(), edit.shuffle.as_str());
    let list = cfg.and_then(|c| c.get(list_key));
    let setup = match list {
        None => setup,
        Some(Value::Array(a)) => setup.filter(|s| !a.iter().any(|x| x.as_str() == Some(*s))),
        Some(_) => None,
    };
    let randomize = randomize && !cfg.is_some_and(|c| c.contains_key(on_key));
    if setup.is_none() && !randomize {
        return None;
    }
    let mut want = before.clone();
    let target = if let Some(key) = under {
        want.as_object_mut()?
            .entry(key)
            .or_insert_with(|| json!({}))
    } else {
        &mut want
    };
    let t = target.as_object_mut()?;
    if let Some(s) = setup {
        match t.get_mut(list_key) {
            Some(Value::Array(a)) => a.insert(0, json!(s)),
            _ => {
                t.insert(list_key.into(), json!([s]));
            }
        }
    }
    if randomize {
        t.insert(on_key.into(), json!(true));
    }
    let quoted = |s: &str| serde_json::to_string(s).unwrap_or_default();
    let mut new_keys = Vec::new();
    let mut out = text.to_string();
    // the file goes first in an existing list
    if let (Some(s), Some(Value::Array(_))) = (setup, list) {
        let re = Regex::new(&format!(r#"{}\s*:\s*\["#, regex::escape(&quoted(list_key))))
            .expect("regex");
        let found: Vec<_> = re.find_iter(&out).collect();
        let [m] = found.as_slice() else {
            return None;
        };
        out = insert_members(&out, m.end(), &[quoted(s)], "");
    } else if let Some(s) = setup {
        new_keys.push(format!("{}: [{}]", quoted(list_key), quoted(s)));
    }
    if randomize {
        new_keys.push(format!("{}: true", quoted(on_key)));
    }
    if !new_keys.is_empty() {
        let at = match (under, cfg) {
            (Some(key), None) => {
                // a new object, as the root's first member
                let open = out.find('{')? + 1;
                let inner = format!("{}: {{{}}}", quoted(key), new_keys.join(", "));
                out = insert_members(&out, open, &[inner], "");
                None
            }
            (Some(key), Some(_)) => {
                let re = Regex::new(&format!(r#"{}\s*:\s*\{{"#, regex::escape(&quoted(key))))
                    .expect("regex");
                let found: Vec<_> = re.find_iter(&out).collect();
                let [m] = found.as_slice() else {
                    return None;
                };
                Some(m.end())
            }
            (None, _) => Some(out.find('{')? + 1),
        };
        if let Some(at) = at {
            out = insert_members(&out, at, &new_keys, "");
        }
    }
    let after: Value = serde_json::from_str(&out).ok()?;
    (after == want).then_some(RunnerEdit {
        text: out,
        setup: setup.is_some(),
        shuffle: randomize,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The offer's edit of the runner whose rule is `rule` (packs/typescript/offers).
    fn edits(rule: &str) -> RunnerEdits {
        let set = forge_packs::load_builtin(forge_packs::Options::default()).expect("packs");
        set.packs
            .values()
            .flat_map(|p| &p.offers)
            .flat_map(|o| &o.steps)
            .filter_map(|s| s.test_runners.as_ref())
            .flat_map(|t| &t.runners)
            .find(|r| r.rule == rule)
            .map(|r| r.edit.clone())
            .expect("the runner")
    }

    fn with_vitest_setup(
        text: Option<&str>,
        setup: Option<&str>,
        shuffle: bool,
    ) -> Option<RunnerEdit> {
        let e = edits("typescript/vitest/run");
        with_runner_setup("vitest.config.ts", text, &e, setup, shuffle)
    }

    fn with_bun_test_setup(text: &str, setup: Option<&str>, shuffle: bool) -> Option<RunnerEdit> {
        let e = edits("typescript/bun/test");
        with_runner_setup("bunfig.toml", Some(text), &e, setup, shuffle)
    }

    fn with_jest_setup(
        file: &str,
        text: &str,
        setup: Option<&str>,
        shuffle: bool,
    ) -> Option<RunnerEdit> {
        let e = edits("typescript/jest/run");
        with_runner_setup(file, Some(text), &e, setup, shuffle)
    }

    /// The pytest offer's layout.
    fn layout() -> SettingsLayout {
        let set = forge_packs::load_builtin(forge_packs::Options::default()).expect("packs");
        set.packs
            .values()
            .flat_map(|p| &p.offers)
            .flat_map(|o| &o.steps)
            .find_map(|s| s.settings.as_ref())
            .map(|s| s.layout.clone())
            .expect("the pytest offer")
    }

    fn cfg(files: &[(&str, &str)]) -> Option<Settings> {
        let m: BTreeMap<String, String> = files
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        let places = config_places("pytest", None).expect("the pytest data");
        settings(&|f| m.get(f).cloned(), &places, &layout())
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

    #[test]
    fn vitest_config_gets_setup_files_and_shuffle() {
        let cfg = "import { defineConfig } from \"vitest/config\";\n\nexport default defineConfig({\n  test: {\n    environment: \"node\",\n  },\n});\n";
        let e = with_vitest_setup(Some(cfg), Some("./test/no-network.ts"), true).unwrap();
        assert_eq!(
            e.text,
            "import { defineConfig } from \"vitest/config\";\n\nexport default defineConfig({\n  test: {\n    setupFiles: [\"./test/no-network.ts\"],\n    sequence: { shuffle: true },\n    environment: \"node\",\n  },\n});\n"
        );
        let inline = "export default { test: { globals: true } };\n";
        assert_eq!(
            with_vitest_setup(Some(inline), None, true).unwrap().text,
            "export default { test: { sequence: { shuffle: true }, globals: true } };\n"
        );
        let empty = "export default defineConfig({ test: {} });\n";
        assert_eq!(
            with_vitest_setup(Some(empty), Some("./s.ts"), false)
                .unwrap()
                .text,
            "export default defineConfig({ test: { setupFiles: [\"./s.ts\"] } });\n"
        );
        // a value the project set is kept; what is left is added
        let some = "export default defineConfig({\n  test: {\n    setupFiles: [\"./setup.ts\"],\n  },\n});\n";
        let e = with_vitest_setup(Some(some), Some("./n.ts"), true).unwrap();
        assert!(!e.setup && e.shuffle, "{e:?}");
        // no test object, or two: code Forge does not edit
        assert!(
            with_vitest_setup(
                Some("export default defineConfig({ plugins: [] });\n"),
                Some("./n.ts"),
                true
            )
            .is_none()
        );
        assert!(
            with_vitest_setup(
                Some("const a = { test: {} };\nconst b = { test: {} };\n"),
                None,
                true
            )
            .is_none()
        );
        // none yet: created
        assert!(
            with_vitest_setup(None, Some("./n.ts"), true)
                .unwrap()
                .text
                .contains("setupFiles: [\"./n.ts\"],\n    sequence: { shuffle: true },")
        );
    }

    #[test]
    fn bunfig_gets_preload_and_randomize() {
        let e = with_bun_test_setup("", Some("./test/no-network.ts"), true).unwrap();
        assert_eq!(
            e.text,
            "[test]\npreload = [\"./test/no-network.ts\"]\nrandomize = true\n"
        );
        let some = "[install]\nminimumReleaseAge = 604800\n\n[test]\npreload = [\"./setup.ts\"]\n";
        let e = with_bun_test_setup(some, Some("./n.ts"), true).unwrap();
        assert_eq!(
            e.text,
            "[install]\nminimumReleaseAge = 604800\n\n[test]\npreload = [\"./setup.ts\"]\nrandomize = true\n"
        );
        assert!(!e.setup);
        assert!(
            with_bun_test_setup(
                "[test]\npreload = \"./a.ts\"\nrandomize = false\n",
                Some("./n.ts"),
                true
            )
            .is_none()
        );
    }

    #[test]
    fn jest_config_gets_setup_and_randomize() {
        let f = "<rootDir>/test/no-network.cjs";
        // package.json without a jest key: a new one, first
        let pkg = "{\n  \"name\": \"shop\",\n  \"devDependencies\": {\n    \"jest\": \"^30.0.0\"\n  }\n}\n";
        let e = with_jest_setup("package.json", pkg, Some(f), true).unwrap();
        assert_eq!(
            e.text,
            "{\n  \"jest\": {\"setupFilesAfterEnv\": [\"<rootDir>/test/no-network.cjs\"], \"randomize\": true},\n  \"name\": \"shop\",\n  \"devDependencies\": {\n    \"jest\": \"^30.0.0\"\n  }\n}\n"
        );
        assert!(e.setup && e.shuffle);
        // its jest object: the file goes first in the list it has, randomize is added
        let pkg = "{\n  \"jest\": {\n    \"setupFilesAfterEnv\": [\n      \"@testing-library/jest-dom\"\n    ],\n    \"testEnvironment\": \"node\"\n  }\n}\n";
        assert_eq!(
            with_jest_setup("package.json", pkg, Some(f), true)
                .unwrap()
                .text,
            "{\n  \"jest\": {\n    \"randomize\": true,\n    \"setupFilesAfterEnv\": [\n      \"<rootDir>/test/no-network.cjs\",\n      \"@testing-library/jest-dom\"\n    ],\n    \"testEnvironment\": \"node\"\n  }\n}\n"
        );
        // a value the project set is kept; projects, a config path: nothing
        assert!(
            with_jest_setup(
                "package.json",
                "{\"jest\": {\"randomize\": false}}",
                None,
                true
            )
            .is_none()
        );
        assert!(
            with_jest_setup(
                "package.json",
                "{\"jest\": {\"projects\": [\"a\"]}}",
                Some(f),
                true
            )
            .is_none()
        );
        assert!(
            with_jest_setup("package.json", "{\"jest\": \"./jest.json\"}", Some(f), true).is_none()
        );
        assert_eq!(
            with_jest_setup("jest.config.json", "{}\n", None, true)
                .unwrap()
                .text,
            "{ \"randomize\": true }\n"
        );
        // a module: its one exported object
        let js = "/** @type {import('jest').Config} */\nmodule.exports = {\n  testEnvironment: \"node\",\n};\n";
        assert_eq!(
            with_jest_setup("jest.config.js", js, Some(f), true)
                .unwrap()
                .text,
            "/** @type {import('jest').Config} */\nmodule.exports = {\n  setupFilesAfterEnv: [\"<rootDir>/test/no-network.cjs\"],\n  randomize: true,\n  testEnvironment: \"node\",\n};\n"
        );
        let ts = "import type { Config } from \"jest\";\n\nconst config: Config = {\n  setupFilesAfterEnv: [\"./setup.ts\"],\n};\n\nexport default config;\n";
        let e = with_jest_setup("jest.config.ts", ts, Some(f), true).unwrap();
        assert!(!e.setup && e.shuffle);
        assert!(
            e.text
                .contains("const config: Config = {\n  randomize: true,\n  setupFilesAfterEnv")
        );
        // two objects, or projects: code Forge does not edit
        assert!(
            with_jest_setup(
                "jest.config.js",
                "const a = {};\nmodule.exports = { ...a };\n",
                Some(f),
                true
            )
            .is_none()
        );
        assert!(
            with_jest_setup(
                "jest.config.js",
                "module.exports = { projects: [\"a\"] };\n",
                Some(f),
                true
            )
            .is_none()
        );
    }
}
