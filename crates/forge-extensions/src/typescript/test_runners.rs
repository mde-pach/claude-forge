//! The setup action `test-runners` (pack `typescript`): for each JavaScript test runner the project uses, a setup
//! file loaded before each test file and a random order, in the config the runner reads, where it is data (JSON,
//! TOML) or one of the few shapes of code understood (the keys go first in the config's one object). Each edit
//! only adds: a value the project set is never changed, and a file whose shape is not one of these is left alone.
//!
//! What the request does not give, and how this code does without it:
//! - which runner rules are active: a runner counts where one of its configs exists or the unit declares the
//!   package its rule's pack is named after (`typescript/vitest/run` → `vitest`);
//! - the setup's templates (the setup file's text): a setup file that does not exist yet is not created, and the
//!   configs then get only the random order.

use std::collections::BTreeMap;

use forge_core::version::VersionRange;
use forge_sdk::setup::{DevPackage, FileEdit, SetupResponse};
use forge_sdk::version::DepVersion;
use forge_sdk::{Registry, kind};
use regex::Regex;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::support::text::and_list;
use crate::support::{ExtError, Setup, formats, propose};

/// Registers `test-runners`.
pub(super) fn register(r: &mut Registry) {
    r.add::<kind::SetupAction>("test-runners", |req, _| propose(req, code));
}

/// The action's value (its `network.with`, the package managers' commands, is not read: the unit's package manager
/// adds the setup file's package).
#[derive(Debug, Clone, Deserialize)]
struct RunnersValue {
    /// The ecosystem the runners and the setup file's package are packages of (`npm`).
    ecosystem: String,
    runners: Vec<Runner>,
    network: Network,
    /// `add {added} to {file}`.
    what: String,
    /// `create {file} with {added}`.
    what_created: String,
}

/// The setup file's package; not where the project declares one of `unless`.
#[derive(Debug, Clone, Deserialize)]
struct Network {
    package: Package,
    #[serde(default)]
    unless: Vec<String>,
}

/// A package: its name, and what the package manager is given (`nock@^14`).
#[derive(Debug, Clone, Deserialize)]
struct Package {
    name: String,
    spec: String,
}

/// A runner: its config (the first of `configs` that exists, else `otherwise`, created when `create`), edited as
/// `edit` says.
#[derive(Debug, Clone, Deserialize)]
struct Runner {
    edit: Edits,
    rule: String,
    #[serde(default)]
    configs: Vec<String>,
    otherwise: String,
    #[serde(default)]
    create: bool,
    setup: SetupFile,
    #[serde(default)]
    version: Option<RunnerVersion>,
    texts: Texts,
}

/// Where a runner's settings go in its config, by the config's kind: JSON (the object `under` names for the file,
/// else the root), TOML (`table`), else code (the keys go first in the one object the expression `object` opens; a
/// created config is `created`, `{members}` on a line of its own). `setup` is the list key that loads the setup
/// file, `shuffle` the key (a dotted path in code) turned on for a random order; a config with a `skip` key gets
/// nothing.
#[derive(Debug, Clone, Deserialize)]
struct Edits {
    setup: String,
    shuffle: String,
    #[serde(default)]
    object: Option<String>,
    #[serde(default)]
    created: Option<String>,
    #[serde(default)]
    table: Option<String>,
    #[serde(default)]
    under: BTreeMap<String, String>,
    #[serde(default)]
    skip: Vec<String>,
}

/// The setup file, named in the config as `as`.
#[derive(Debug, Clone, Deserialize)]
struct SetupFile {
    file: String,
    #[serde(rename = "as")]
    named: String,
}

/// The runner's package and the versions that first read the setup file and the random order.
#[derive(Debug, Clone, Deserialize)]
struct RunnerVersion {
    package: String,
    setup: String,
    shuffle: String,
}

/// What the settings are called, `{setup}` naming the file; `prefix` before both where the config is the manifest.
#[derive(Debug, Clone, Deserialize)]
struct Texts {
    setup: String,
    shuffle: String,
    #[serde(default)]
    prefix: BTreeMap<String, String>,
}

/// Whether a config edit loads the setup file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Load {
    /// It adds the setup file.
    Setup,
    /// It does not.
    Not,
}

/// Whether a config edit turns the random order on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Order {
    /// It turns it on.
    Shuffle,
    /// It does not.
    Kept,
}

/// A config edit: its new text, and what it added.
#[derive(Debug, Clone)]
struct RunnerEdit {
    text: String,
    load: Load,
    order: Order,
}

fn code(setup: &Setup<'_>) -> Result<SetupResponse, ExtError> {
    let value: RunnersValue = setup.value()?;
    let eco = value.ecosystem.as_str();
    let net = &value.network;
    let network_wanted = !net.unless.iter().any(|d| setup.depends_on(eco, d));
    let has_pkg = setup.depends_on(eco, &net.package.name);
    let mut planned: Vec<(&Runner, String, Option<String>, RunnerEdit)> = Vec::new();
    for r in &value.runners {
        let own = first_existing(setup, &r.configs)?;
        if own.is_none() && !runner_package(&r.rule).is_some_and(|p| setup.depends_on(eco, p)) {
            continue;
        }
        let file = own.unwrap_or_else(|| r.otherwise.clone());
        let text = setup.read(&file)?;
        if text.is_none() && !r.create {
            continue;
        }
        let (setup_ok, shuffle_ok) = match &r.version {
            Some(v) => {
                let have = version(setup, eco, &v.package)?;
                (in_range(&have, &v.setup)?, in_range(&have, &v.shuffle)?)
            }
            None => (true, true),
        };
        // the setup file is loaded only where it exists: its text is the setup's template, not in the request
        let loads = network_wanted && setup_ok && setup.unit().is_file(&r.setup.file);
        let wanted_load = if loads { Some(r.setup.named.as_str()) } else { None };
        let order = if shuffle_ok { Order::Shuffle } else { Order::Kept };
        if let Some(e) = with_runner_setup(&file, text.as_deref(), &r.edit, wanted_load, order) {
            planned.push((r, file, text, e));
        }
    }
    if planned.is_empty() {
        return Ok(SetupResponse::NothingToDo);
    }
    let mut packages = Vec::new();
    if planned.iter().any(|(_, _, _, e)| e.load == Load::Setup) && !has_pkg {
        let p = &net.package;
        let version = p.spec.strip_prefix(&format!("{}@", p.name)).unwrap_or("").to_owned();
        packages.push(DevPackage { name: p.name.clone(), version });
    }
    let mut what = Vec::new();
    if let Some(p) = packages.first() {
        what.push(format!("add {}", p.name));
    }
    let mut edits = Vec::new();
    for (r, file, before, e) in planned {
        let prefix = r.texts.prefix.get(&file).map_or("", String::as_str);
        let mut parts = Vec::new();
        if e.load == Load::Setup {
            parts.push(format!("{prefix}{}", r.texts.setup.replace("{setup}", &r.setup.named)));
        }
        if e.order == Order::Shuffle {
            parts.push(format!("{prefix}{}", r.texts.shuffle));
        }
        let template = if before.is_none() { &value.what_created } else { &value.what };
        what.push(template.replace("{added}", &and_list(&parts)).replace("{file}", &file));
        edits.push(FileEdit::Write { path: file, content: e.text });
    }
    Ok(SetupResponse::Proposed { what: what.join("; "), edits, packages })
}

/// The first of `configs` that is a file of the unit.
fn first_existing(setup: &Setup<'_>, configs: &[String]) -> Result<Option<String>, ExtError> {
    for c in configs {
        if setup.read(c)?.is_some() {
            return Ok(Some(c.clone()));
        }
    }
    Ok(None)
}

/// The package a runner rule's pack is named after (`typescript/vitest/run` → `vitest`).
fn runner_package(rule: &str) -> Option<&str> {
    let mut parts = rule.rsplit('/');
    parts.next()?;
    parts.next()
}

/// The version of a package the project runs: its install's (`node_modules/<name>/package.json`), else the lowest
/// its declaration admits.
fn version(setup: &Setup<'_>, eco: &str, name: &str) -> Result<DepVersion, ExtError> {
    let installed = setup
        .read(&format!("node_modules/{name}/package.json"))?
        .and_then(|t| formats::jsonc(&t))
        .and_then(|v| v.get("version").and_then(Value::as_str).map(DepVersion::coerce));
    if let Some(v) = installed {
        return Ok(v);
    }
    Ok(setup
        .dependencies(eco)
        .find(|(n, _)| *n == name)
        .map_or(DepVersion::Unknown, |(_, v)| DepVersion::npm_lowest(v)))
}

/// Whether `have` is in the range `range` (the value's own).
fn in_range(have: &DepVersion, range: &str) -> Result<bool, ExtError> {
    let r = VersionRange::parse(range)
        .map_err(|e| ExtError::Unusable { what: format!("the version range {range}"), why: e.to_string() })?;
    Ok(have.satisfies(&r))
}

/// A runner's config (`text`, `None`: there is none) with its setup file loaded and a random order on, as `edit`
/// says, where it has neither: by the file's kind, JSON, TOML or code.
fn with_runner_setup(
    file: &str,
    text: Option<&str>,
    edit: &Edits,
    load: Option<&str>,
    order: Order,
) -> Option<RunnerEdit> {
    if file.ends_with(".json") {
        let under = edit.under.get(file).map(String::as_str);
        return json_runner(text.unwrap_or(""), under, edit, load, order);
    }
    if file.ends_with(".toml") {
        return toml_runner(text.unwrap_or(""), edit, load, order);
    }
    code_runner(text, edit, load, order)
}

/// A key path's member in code: `a.b` with `v` is `a: { b: v }`.
fn code_member(path: &str, value: &str) -> String {
    let parts: Vec<&str> = path.split('.').collect();
    let mut m = value.to_owned();
    for (i, p) in parts.iter().enumerate().rev() {
        m = if i + 1 == parts.len() { format!("{p}: {m}") } else { format!("{p}: {{ {m} }}") };
    }
    m
}

/// The members to add, and what they do.
fn members(edit: &Edits, load: Option<&str>, order: Order) -> Option<(Vec<String>, Load)> {
    let mut items = Vec::new();
    if let Some(s) = load {
        items.push(code_member(&edit.setup, &format!("[\"{s}\"]")));
    }
    if order == Order::Shuffle {
        items.push(code_member(&edit.shuffle, "true"));
    }
    let l = if load.is_some() { Load::Setup } else { Load::Not };
    (!items.is_empty()).then_some((items, l))
}

fn code_runner(text: Option<&str>, edit: &Edits, load: Option<&str>, order: Order) -> Option<RunnerEdit> {
    let Some(t) = text else {
        // a created config: the members on lines of their own, where `{members}` is
        let created = edit.created.as_deref()?;
        let (items, l) = members(edit, load, order)?;
        let line = created.lines().find(|l| l.contains("{members}"))?;
        let indent = &line[..line.len() - line.trim_start().len()];
        let block: String = items.iter().map(|i| format!("{indent}{i},\n")).collect();
        return Some(RunnerEdit { text: created.replace(&format!("{line}\n"), &block), load: l, order });
    };
    let word = |w: &str| Regex::new(&format!(r"\b{}\b", regex::escape(w))).is_ok_and(|r| r.is_match(t));
    if edit.skip.iter().any(|k| word(k)) {
        return None;
    }
    let re = Regex::new(edit.object.as_deref()?).ok()?;
    let found: Vec<_> = re.find_iter(t).collect();
    let [m] = found.as_slice() else { return None };
    let has = |path: &str| path.split('.').any(word);
    let load = load.filter(|_| !has(&edit.setup));
    let order = if order == Order::Shuffle && !has(&edit.shuffle) { Order::Shuffle } else { Order::Kept };
    let (items, l) = members(edit, load, order)?;
    Some(RunnerEdit { text: insert_members(t, m.end(), &items, ","), load: l, order })
}

fn toml_runner(text: &str, edit: &Edits, load: Option<&str>, order: Order) -> Option<RunnerEdit> {
    use toml_edit::{Array, DocumentMut, Item, Table, value};
    let mut doc: DocumentMut = text.parse().ok()?;
    let mut t = doc.as_table_mut();
    for part in edit.table.as_deref()?.split('.') {
        t = t.entry(part).or_insert_with(|| Item::Table(Table::new())).as_table_mut()?;
    }
    if edit.skip.iter().any(|k| t.contains_key(k)) {
        return None;
    }
    let load = load.filter(|_| !t.contains_key(&edit.setup));
    let order = if order == Order::Shuffle && !t.contains_key(&edit.shuffle) { Order::Shuffle } else { Order::Kept };
    if load.is_none() && order == Order::Kept {
        return None;
    }
    if let Some(s) = load {
        let a: Array = [s].into_iter().collect();
        t.insert(&edit.setup, value(a));
    }
    if order == Order::Shuffle {
        t.insert(&edit.shuffle, value(true));
    }
    let mut out = doc.to_string();
    if text.is_empty() {
        out = out.trim_start().to_owned();
    }
    Some(RunnerEdit { text: out, load: if load.is_some() { Load::Setup } else { Load::Not }, order })
}

/// The edit on JSON, made in the text (its formatting kept) and then checked: the file must parse to what it was,
/// with only these keys added. `under`: the key of the object the settings go in (added when absent), else the
/// root.
fn json_runner(text: &str, under: Option<&str>, edit: &Edits, load: Option<&str>, order: Order) -> Option<RunnerEdit> {
    let before: Value = serde_json::from_str(text).ok()?;
    let root = before.as_object()?;
    let cfg = match under {
        Some(key) => match root.get(key) {
            Some(Value::Object(o)) => Some(o),
            Some(_) => return None,
            None => None,
        },
        None => Some(root),
    };
    if cfg.is_some_and(|c| edit.skip.iter().any(|k| c.contains_key(k))) {
        return None;
    }
    let (list_key, on_key) = (edit.setup.as_str(), edit.shuffle.as_str());
    let list = cfg.and_then(|c| c.get(list_key));
    let load = match list {
        None => load,
        Some(Value::Array(a)) => load.filter(|s| !a.iter().any(|x| x.as_str() == Some(*s))),
        Some(_) => None,
    };
    let order = if order == Order::Shuffle && !cfg.is_some_and(|c| c.contains_key(on_key)) {
        Order::Shuffle
    } else {
        Order::Kept
    };
    if load.is_none() && order == Order::Kept {
        return None;
    }
    let mut want = before.clone();
    let target = match under {
        Some(key) => want.as_object_mut()?.entry(key).or_insert_with(|| json!({})),
        None => &mut want,
    };
    let t = target.as_object_mut()?;
    if let Some(s) = load {
        match t.get_mut(list_key) {
            Some(Value::Array(a)) => a.insert(0, json!(s)),
            _ => {
                t.insert(list_key.into(), json!([s]));
            }
        }
    }
    if order == Order::Shuffle {
        t.insert(on_key.into(), json!(true));
    }
    let quoted = |s: &str| serde_json::to_string(s).unwrap_or_default();
    let single = |pattern: String, out: &str| -> Option<usize> {
        let re = Regex::new(&pattern).ok()?;
        let found: Vec<_> = re.find_iter(out).collect();
        match found.as_slice() {
            [m] => Some(m.end()),
            _ => None,
        }
    };
    let mut new_keys = Vec::new();
    let mut out = text.to_owned();
    // the file goes first in an existing list
    if let (Some(s), Some(Value::Array(_))) = (load, list) {
        let at = single(format!(r#"{}\s*:\s*\["#, regex::escape(&quoted(list_key))), &out)?;
        out = insert_members(&out, at, &[quoted(s)], "");
    } else if let Some(s) = load {
        new_keys.push(format!("{}: [{}]", quoted(list_key), quoted(s)));
    }
    if order == Order::Shuffle {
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
            (Some(key), Some(_)) => Some(single(format!(r#"{}\s*:\s*\{{"#, regex::escape(&quoted(key))), &out)?),
            (None, _) => Some(out.find('{')? + 1),
        };
        if let Some(at) = at {
            out = insert_members(&out, at, &new_keys, "");
        }
    }
    let after: Value = serde_json::from_str(&out).ok()?;
    (after == want).then_some(RunnerEdit {
        text: out,
        load: if load.is_some() { Load::Setup } else { Load::Not },
        order,
    })
}

/// `t` with `items` inserted as the first members of the object or array whose opening bracket ends at `at`: on
/// lines of their own, indented as the next line, when the members are on lines of their own; inline otherwise.
/// `sep` follows the last one in an object with no other member (`","`; JSON's last member takes none).
fn insert_members(t: &str, at: usize, items: &[String], sep: &str) -> String {
    let rest = &t[at..];
    let spaces = rest.len() - rest.trim_start_matches([' ', '\t']).len();
    let next = &rest[spaces..];
    let (insert, skip) = if next.starts_with(['}', ']']) {
        (format!(" {} ", items.join(", ")), spaces)
    } else if next.starts_with('\n') || next.starts_with("\r\n") {
        let line = next.trim_start_matches(['\r', '\n']);
        let mut indent: String = line.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
        if line.trim_start().starts_with(['}', ']']) {
            indent.push_str("  ");
            let last = items.len().saturating_sub(1);
            let text: String = items
                .iter()
                .enumerate()
                .map(|(i, x)| format!("\n{indent}{x}{}", if i < last { "," } else { sep }))
                .collect();
            (text, 0)
        } else {
            (items.iter().map(|i| format!("\n{indent}{i},")).collect(), 0)
        }
    } else {
        (format!(" {},", items.join(", ")), 0)
    };
    format!("{}{insert}{}", &t[..at], &t[at + skip..])
}
