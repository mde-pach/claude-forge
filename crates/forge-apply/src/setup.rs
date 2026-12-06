//! Setups (spec 05.66–05.93): what Forge proposes to change in the project's own files. A proposal is made from
//! the repository as it is ([`propose`]); once accepted ([`accept`]) its edits are written by the one writer as
//! [`Ownership::SetupWritten`] changes, its commands run through the caller's [`SetupRunner`], and everything it
//! changed is put back when an action fails (05.75). Nothing records an accepted setup's changes (05.78); the
//! include line, Forge's only setup-made artifact, is the change set's ([`crate::diff`]), not this module's.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::ids::{SetupId, ToolId};
use forge_model::Plan;
use forge_packs::CodeRef;
use forge_packs::ids::{ActionId, OpName};
use forge_packs::model::code::kind;
use forge_packs::model::items::{Setup, SetupStep};
use forge_sdk::setup::{DevPackage, FileEdit, SetupResponse};
use forge_tools::ToolSpecs;
use forge_tools::config::{self, DialectKind, JsonDoc, Within};
use forge_tools::format::Format;
use serde_json::{Map, Value};
use toml_edit::{DocumentMut, Item, Table};

use crate::actual::Actual;
use crate::artifact::{Audience, Consent, FileMode, Ownership, Proposal};
use crate::change::{After, Change, Edit};
use crate::place::{ArtifactPath, Bases, KeyPath};
use crate::write::{WriteError, perform_all};

/// What the caller runs for setups: package managers, tool operations and pack extensions, through forge-tools and
/// forge-sdk with the World.
pub trait SetupRunner {
    /// The packages of `packages` the unit does not declare yet (05.82); empty when its package manager is unknown
    /// or has no `add-dev` operation (05.84).
    fn missing_packages(&self, unit: &str, packages: &[DevPackage]) -> Vec<DevPackage>;
    /// The package `add: {tool}` adds: the tool's package at the oldest release its tool file drives (05.83).
    fn tool_package(&self, unit: &str, tool: &ToolId) -> Option<DevPackage>;
    /// Adds development packages with the unit's package manager.
    fn add_packages(&self, unit: &str, packages: &[DevPackage]) -> Result<(), String>;
    /// Runs a tool operation in the unit.
    fn operation(&self, unit: &str, tool: &ToolId, op: &OpName) -> Result<(), String>;
    /// The files a command in the unit may change (manifests, locks), repository-relative: put back on failure.
    fn touches(&self, unit: &str) -> Vec<String>;
    /// Calls a `setup-action` extension (forge-sdk) with its value in the unit.
    fn extension(
        &self,
        code: &CodeRef<kind::SetupAction>,
        unit: &str,
        value: &Value,
    ) -> SetupResponse;
}

/// A command an accepted setup runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Development packages, with the unit's package manager.
    AddPackages {
        /// The unit's directory.
        unit: String,
        /// The packages.
        packages: Vec<DevPackage>,
    },
    /// A tool operation.
    Operation {
        /// The unit's directory.
        unit: String,
        /// The tool.
        tool: ToolId,
        /// The operation.
        op: OpName,
    },
}

/// One open setup, as it would change the repository now.
#[derive(Debug, Clone)]
pub struct SetupProposal {
    /// The setup.
    pub setup: SetupId,
    /// Its title.
    pub title: String,
    /// Each action with something to do: what it does.
    pub what: Vec<String>,
    /// Why, for the question.
    pub why: Option<String>,
    /// What to say when an action fails.
    pub failed: Option<String>,
    /// Its file edits, as changes owned by the project once written.
    pub changes: Vec<Change>,
    /// Its commands, in order, after the edits.
    pub commands: Vec<Command>,
}

impl SetupProposal {
    /// The question's text (05.70): `<what>, <what>… (<why>)`.
    pub fn question(&self) -> String {
        match &self.why {
            Some(why) => format!("{} ({why})", self.what.join(", ")),
            None => self.what.join(", "),
        }
    }

    /// The files it changes, for apply's `to commit` line (05.76).
    pub fn files(&self) -> Vec<&ArtifactPath> {
        self.changes.iter().map(|c| &c.path).collect()
    }
}

/// An accepted setup that failed: everything it changed is back as it was (05.75).
#[derive(Debug, thiserror::Error)]
#[error("forge: {title}: {failed} ({error})")]
pub struct SetupFailure {
    /// The setup's title.
    pub title: String,
    /// The failing action's `failed` text, or what it did.
    pub failed: String,
    /// The error.
    pub error: String,
}

/// The files a proposal is computed on: the actual state with the earlier actions' edits.
struct Overlay<'a> {
    actual: &'a Actual,
    files: BTreeMap<String, Option<String>>,
}

impl Overlay<'_> {
    fn get(&self, rel: &str) -> Option<String> {
        match self.files.get(rel) {
            Some(t) => t.clone(),
            None => self.actual.read_rel(rel),
        }
    }

    fn exists(&self, rel: &str) -> bool {
        match self.files.get(rel) {
            Some(t) => t.is_some(),
            None => ArtifactPath::base(rel).is_ok_and(|p| self.actual.exists(&p)),
        }
    }

    /// Sets a file; whether it changed.
    fn set(&mut self, rel: &str, text: Option<String>) -> bool {
        if self.get(rel) == text {
            return false;
        }
        self.files.insert(rel.to_owned(), text);
        true
    }
}

fn join(dir: &str, rel: &str) -> String {
    if dir.is_empty() {
        rel.to_owned()
    } else {
        format!("{dir}/{rel}")
    }
}

fn field<'v>(v: &'v Value, k: &str) -> Option<&'v Value> {
    v.get(k)
}

fn s<'v>(v: &'v Value, k: &str) -> Option<&'v str> {
    v.get(k).and_then(Value::as_str)
}

fn json_to_toml(v: &Value) -> Option<toml_edit::Value> {
    Some(match v {
        Value::Bool(b) => (*b).into(),
        Value::Number(n) => match n.as_i64() {
            Some(i) => i.into(),
            None => n.as_f64()?.into(),
        },
        Value::String(s) => s.as_str().into(),
        Value::Array(a) => {
            let mut arr = toml_edit::Array::new();
            for x in a {
                arr.push(json_to_toml(x)?);
            }
            toml_edit::Value::Array(arr)
        }
        Value::Object(m) => {
            let mut t = toml_edit::InlineTable::new();
            for (k, x) in m {
                t.insert(k, json_to_toml(x)?);
            }
            toml_edit::Value::InlineTable(t)
        }
        Value::Null => return None,
    })
}

/// Adds to a TOML table the keys it lacks, deeply (05.81).
fn toml_add(t: &mut Table, keys: &Map<String, Value>) {
    for (k, v) in keys {
        match (t.get_mut(k), v) {
            (Some(Item::Table(child)), Value::Object(m)) => toml_add(child, m),
            (Some(_), _) => {}
            (None, Value::Object(m)) => {
                let mut child = Table::new();
                toml_add(&mut child, m);
                t.insert(k, Item::Table(child));
            }
            (None, v) => {
                if let Some(x) = json_to_toml(v) {
                    t.insert(k, Item::Value(x));
                }
            }
        }
    }
}

fn toml_edit_text(
    text: Option<&str>,
    table: &[String],
    keys: &Map<String, Value>,
) -> Option<String> {
    let mut doc = text.unwrap_or_default().parse::<DocumentMut>().ok()?;
    let mut t = doc.as_table_mut();
    for seg in table {
        if !t.contains_key(seg) {
            let mut n = Table::new();
            n.set_implicit(true);
            t.insert(seg, Item::Table(n));
        }
        t = t.get_mut(seg)?.as_table_mut()?;
    }
    toml_add(t, keys);
    Some(doc.to_string())
}

/// Adds to a JSON document the keys it lacks under `at`, deeply (05.81).
fn json_add(doc: &mut JsonDoc, at: &KeyPath, keys: &Map<String, Value>) -> Option<()> {
    for (k, v) in keys {
        let key = at.child(k);
        match (doc.get(key.segments()), v) {
            (Some(Value::Object(_)), Value::Object(m)) => json_add(doc, &key, m)?,
            (Some(_), _) => {}
            (None, v) => doc.set_absent(key.segments(), v).ok()?,
        }
    }
    Some(())
}

fn pointer_path(pointer: &str) -> KeyPath {
    KeyPath::new(
        pointer
            .split('/')
            .skip(1)
            .map(|p| p.replace("~1", "/").replace("~0", "~")),
    )
}

fn yaml_scalar(v: &Value) -> String {
    v.to_string()
}

/// One action's edit of the overlay in a unit; the files it changed, or why it cannot be judged.
struct Doing<'a, 'o> {
    overlay: &'o mut Overlay<'a>,
    unit: &'o str,
    specs: &'o ToolSpecs,
    runner: &'o dyn SetupRunner,
    unit_files: &'o dyn Fn(&str) -> Vec<String>,
    changed: Vec<String>,
    commands: Vec<Command>,
}

impl Doing<'_, '_> {
    fn put(&mut self, rel: String, text: Option<String>) {
        if self.overlay.set(&rel, text) {
            self.changed.push(rel);
        }
    }

    fn step(&mut self, setup: &Setup, step: &SetupStep) -> Result<(), String> {
        let unit = self.unit.to_owned();
        let (specs, runner, unit_files) = (self.specs, self.runner, self.unit_files);
        match step {
            SetupStep::Toml(sec) => {
                let v = sec.value();
                let file = join(&unit, s(v, "file").ok_or("toml: no file")?);
                let table: Vec<String> = s(v, "table")
                    .map(|t| t.split('.').map(str::to_owned).collect())
                    .unwrap_or_default();
                let keys = field(v, "keys")
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default();
                let text = self.overlay.get(&file);
                let new = toml_edit_text(text.as_deref(), &table, &keys)
                    .ok_or(format!("{file} is not TOML"))?;
                self.put(file, Some(new));
            }
            SetupStep::Json(sec) => {
                let v = sec.value();
                let file = join(&unit, s(v, "file").ok_or("json: no file")?);
                let mut doc = JsonDoc::parse(self.overlay.get(&file).as_deref())
                    .map_err(|e| format!("{file}: {e}"))?;
                let value = field(v, "value").cloned().unwrap_or(Value::Null);
                doc.set_absent(
                    pointer_path(s(v, "pointer").unwrap_or_default()).segments(),
                    &value,
                )
                .map_err(|e| e.to_string())?;
                self.put(file, Some(doc.text().to_owned()));
            }
            SetupStep::Yaml(sec) => {
                let v = sec.value();
                let file = join(&unit, s(v, "file").ok_or("yaml: no file")?);
                let key = s(v, "key").ok_or("yaml: no key")?;
                let value = yaml_scalar(field(v, "value").unwrap_or(&Value::Null));
                let text = self.overlay.get(&file);
                let new = yaml_add(text.as_deref(), s(v, "list"), key, &value)
                    .ok_or(format!("{file} is not YAML"))?;
                self.put(file, Some(new));
            }
            SetupStep::Ini(sec) => {
                let v = sec.value();
                let file = join(&unit, s(v, "file").ok_or("ini: no file")?);
                let section = s(v, "section").unwrap_or_default();
                let keys = field(v, "keys")
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default();
                let text = self.overlay.get(&file);
                self.put(file, Some(ini_add(text.as_deref(), section, &keys)));
            }
            SetupStep::Ignore(sec) => {
                let v = sec.value();
                let files: Vec<String> = match (s(v, "file"), field(v, "per")) {
                    (Some(f), _) => vec![join(&unit, f)],
                    (None, Some(per)) => {
                        let role = s(per, "role").unwrap_or_default();
                        let templates: Vec<&str> = per
                            .get("file")
                            .and_then(Value::as_array)
                            .map(|a| a.iter().filter_map(Value::as_str).collect())
                            .unwrap_or_default();
                        let mut out = Vec::new();
                        for path in unit_files(role) {
                            let dir = path
                                .rsplit_once('/')
                                .map_or(String::new(), |(d, _)| format!("{d}/"));
                            let names: Vec<String> = templates
                                .iter()
                                .map(|t| t.replace("{path}", &path).replace("{dir}", &dir))
                                .collect();
                            if let Some(f) = names
                                .iter()
                                .find(|n| self.overlay.exists(n))
                                .or(names.last())
                            {
                                out.push(f.clone());
                            }
                        }
                        out
                    }
                    (None, None) => Vec::new(),
                };
                let header = s(v, "header").unwrap_or_default();
                let patterns: Vec<&str> = v
                    .get("patterns")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();
                let unless_pats: Vec<&str> = v
                    .get("unless")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_str).collect())
                    .unwrap_or_default();
                for file in files {
                    let text = self.overlay.get(&file).unwrap_or_default();
                    if unless_pats.iter().any(|u| fancy_match(u, &text)) {
                        continue;
                    }
                    let have: BTreeSet<&str> = text.lines().map(str::trim).collect();
                    let missing: Vec<&&str> =
                        patterns.iter().filter(|p| !have.contains(**p)).collect();
                    if missing.is_empty() {
                        continue;
                    }
                    let mut new = text.clone();
                    if !new.is_empty() && !new.ends_with('\n') {
                        new.push('\n');
                    }
                    if !header.is_empty() && !have.contains(header) {
                        if !new.is_empty() {
                            new.push('\n');
                        }
                        new.push_str(header);
                        new.push('\n');
                    }
                    for p in missing {
                        new.push_str(p);
                        new.push('\n');
                    }
                    self.put(file, Some(new));
                }
            }
            SetupStep::ToolConfig { tool, settings } => {
                let spec = specs.get(tool).ok_or(format!("{tool}: no tool file"))?;
                let cfg = spec
                    .config
                    .as_ref()
                    .ok_or(format!("{tool} has no config"))?;
                let root = self.overlay.actual.bases().base().to_path_buf();
                let (file, table) = match config::location(spec, &root, &unit) {
                    Some(found) => {
                        let table = match found.within {
                            Within::Table(t) => t,
                            Within::File | Within::Section(_) => Vec::new(),
                        };
                        (found.file, table)
                    }
                    None => (
                        join(
                            &unit,
                            cfg.create
                                .as_deref()
                                .ok_or(format!("{tool}: no config to add to"))?,
                        ),
                        Vec::new(),
                    ),
                };
                let text = self.overlay.get(&file);
                let new = match cfg.dialect_kind() {
                    Some(DialectKind::Toml) => toml_edit_text(text.as_deref(), &table, settings),
                    Some(DialectKind::Json) => {
                        let mut doc = JsonDoc::parse(text.as_deref()).map_err(|e| e.to_string())?;
                        json_add(&mut doc, &KeyPath::new(table), settings)
                            .map(|()| doc.text().to_owned())
                    }
                    _ => None,
                }
                .ok_or(format!(
                    "{file}: Forge cannot add {tool}'s settings to it; add them by hand"
                ))?;
                self.put(file, Some(new));
            }
            SetupStep::AddPackages(pkgs) => {
                let wanted: Vec<DevPackage> = pkgs
                    .iter()
                    .map(|p| DevPackage {
                        name: p.name.clone(),
                        version: p
                            .version
                            .as_ref()
                            .map(ToString::to_string)
                            .unwrap_or_default(),
                    })
                    .collect();
                let missing = runner.missing_packages(&unit, &wanted);
                if !missing.is_empty() {
                    self.commands.push(Command::AddPackages {
                        unit,
                        packages: missing,
                    });
                }
            }
            SetupStep::AddTool(tool) => {
                if let Some(p) = runner.tool_package(&unit, tool) {
                    let missing = runner.missing_packages(&unit, &[p]);
                    if !missing.is_empty() {
                        self.commands.push(Command::AddPackages {
                            unit,
                            packages: missing,
                        });
                    }
                }
            }
            SetupStep::Template { file, template } => {
                let file = join(&unit, file);
                if !self.overlay.exists(&file) {
                    let content = setup
                        .templates
                        .get(template)
                        .ok_or(format!("no template {template}"))?;
                    self.put(
                        file,
                        Some(String::from_utf8_lossy(content.as_bytes()).into_owned()),
                    );
                }
            }
            SetupStep::Operation { tool, op, creates } => {
                if !creates
                    .as_ref()
                    .is_some_and(|c| self.overlay.exists(&join(&unit, c)))
                {
                    self.commands.push(Command::Operation {
                        unit,
                        tool: tool.clone(),
                        op: op.clone(),
                    });
                }
            }
            SetupStep::Delete(path) => {
                let file = join(&unit, path);
                if self.overlay.exists(&file) {
                    self.put(file, None);
                }
            }
            SetupStep::Extension { code, value } => match runner.extension(code, &unit, value) {
                SetupResponse::NothingToDo => {}
                SetupResponse::Failed(why) => return Err(why),
                SetupResponse::Proposed {
                    edits, packages, ..
                } => {
                    for e in edits {
                        match e {
                            FileEdit::Write { path, content } => {
                                self.put(join(&unit, &path), Some(content))
                            }
                            FileEdit::Delete { path } => self.put(join(&unit, &path), None),
                        }
                    }
                    let missing = runner.missing_packages(&unit, &packages);
                    if !missing.is_empty() {
                        self.commands.push(Command::AddPackages {
                            unit,
                            packages: missing,
                        });
                    }
                }
            },
        }
        Ok(())
    }
}

/// A setup's `why` as the question says it (05.70, resolution 162): `{why}` joined from the actions' `why`; a `why`
/// whose `{why}` no action fills is not said, never shown with the placeholder.
fn rendered_why(template: Option<&str>, whys: &[String]) -> Option<String> {
    let joined = whys.join("; ");
    match template {
        Some(t) if t.contains("{why}") => (!whys.is_empty()).then(|| t.replace("{why}", &joined)),
        Some(t) => Some(t.to_owned()),
        None => (!whys.is_empty()).then_some(joined),
    }
}

/// Whether a pattern (as the `ignore` action's `unless` writes it) matches the text.
fn fancy_match(pattern: &str, text: &str) -> bool {
    fancy_regex::Regex::new(pattern).is_ok_and(|r| r.is_match(text).unwrap_or(false))
}

/// Adds `key: value` at the top level when absent, or to each item of the top-level `list` lacking it (05.92).
fn yaml_add(text: Option<&str>, list: Option<&str>, key: &str, value: &str) -> Option<String> {
    let text = text.unwrap_or_default();
    let doc = if text.trim().is_empty() {
        Value::Null
    } else {
        forge_core::yaml::parse_strict(text).ok()?.value
    };
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    match list {
        None => {
            if doc.get(key).is_some() {
                return Some(text.to_owned());
            }
            lines.push(format!("{key}: {value}"));
        }
        Some(list) => {
            let items = doc.get(list).and_then(Value::as_array)?;
            let start = lines
                .iter()
                .position(|l| l.trim_end() == format!("{list}:"))?;
            let mut item_lines: Vec<usize> = Vec::new();
            for (i, l) in lines.iter().enumerate().skip(start + 1) {
                let t = l.trim_start();
                if !t.is_empty()
                    && !l.starts_with(' ')
                    && !t.starts_with("- ")
                    && !t.starts_with('#')
                {
                    break;
                }
                if t.starts_with("- ") {
                    item_lines.push(i);
                }
            }
            for (n, at) in item_lines.iter().enumerate().rev() {
                if items.get(n).is_some_and(|it| it.get(key).is_none()) {
                    let indent = lines[*at].len() - lines[*at].trim_start().len() + 2;
                    lines.insert(at + 1, format!("{}{key}: {value}", " ".repeat(indent)));
                }
            }
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    Some(out)
}

/// Adds the keys a section lacks (`""`: the keys before the first header), at its end (05 `ini`).
fn ini_add(text: Option<&str>, section: &str, keys: &Map<String, Value>) -> String {
    let text = text.unwrap_or_default();
    let ini = forge_core::ini::Ini::parse(text, forge_core::ini::KeyCase::Lower).ok();
    let missing: Vec<String> = keys
        .iter()
        .filter(|(k, _)| {
            ini.as_ref()
                .and_then(|i| i.get(section, &k.to_lowercase()))
                .is_none()
        })
        .map(|(k, v)| {
            format!(
                "{k} = {}",
                v.as_str().map_or_else(|| v.to_string(), str::to_owned)
            )
        })
        .collect();
    if missing.is_empty() {
        return text.to_owned();
    }
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let header = |l: &str| l.trim_start().starts_with('[');
    let at = if section.is_empty() {
        lines.iter().position(|l| header(l)).unwrap_or(lines.len())
    } else {
        match lines
            .iter()
            .position(|l| l.trim() == format!("[{section}]"))
        {
            Some(h) => lines[h + 1..]
                .iter()
                .position(|l| header(l))
                .map_or(lines.len(), |n| h + 1 + n),
            None => {
                lines.push(format!("[{section}]"));
                lines.len()
            }
        }
    };
    let mut at = at;
    while at > 0 && lines[at - 1].trim().is_empty() && at < lines.len() {
        at -= 1;
    }
    for (i, m) in missing.into_iter().enumerate() {
        lines.insert(at + i, m);
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// The open setups of a project plan, in `order` then id (05.69), each computed on the repository as it is: after
/// accepting one, the caller proposes again from the new state.
/// Each written file is as `format` leaves it (10.13).
pub fn propose(
    plan: &Plan<'_, '_>,
    actual: &Actual,
    specs: &ToolSpecs,
    runner: &dyn SetupRunner,
    format: &dyn Format,
) -> (Vec<SetupProposal>, Vec<String>) {
    let mut out = Vec::new();
    let mut notes = Vec::new();
    let mut setups: Vec<_> = plan.setups().filter(|s| s.binding.proposes()).collect();
    setups.sort_by(|a, b| (a.setup.order, &a.setup.id).cmp(&(b.setup.order, &b.setup.id)));
    let facts = plan.facts();
    let judge = plan.judge();
    for planned in setups {
        let Some(at) = planned.placement.at() else {
            continue;
        };
        let setup = planned.setup;
        let mut overlay = Overlay {
            actual,
            files: BTreeMap::new(),
        };
        let mut what = Vec::new();
        let mut commands = Vec::new();
        let mut whys = Vec::new();
        let mut failed_note = None;
        for unit in at.units(facts.units()) {
            let dir = facts.units().get(unit).dir().to_owned();
            let unit_files = |role: &str| -> Vec<String> {
                let Ok(name) = forge_packs::ids::RoleName::parse(role) else {
                    return Vec::new();
                };
                let Some(r) = facts.roles().get(&name) else {
                    return Vec::new();
                };
                let u = facts.units().get(unit);
                u.files()
                    .iter()
                    .map(|f| u.path_of(f))
                    .filter(|p| r.matches(facts.files(), facts.units(), p))
                    .collect()
            };
            let mut made: BTreeSet<&ActionId> = BTreeSet::new();
            for action in &setup.actions {
                if !action.when.is_always() && !judge.eval(&action.when, unit).holds() {
                    continue;
                }
                if !action.after.iter().all(|a| made.contains(a)) {
                    continue;
                }
                let mut doing = Doing {
                    overlay: &mut overlay,
                    unit: &dir,
                    specs,
                    runner,
                    unit_files: &unit_files,
                    changed: Vec::new(),
                    commands: Vec::new(),
                };
                if let Err(e) = doing.step(setup, &action.step) {
                    notes.push(format!(
                        "{}: {} ({e})",
                        setup.title,
                        action.failed.as_deref().unwrap_or(&action.what)
                    ));
                    failed_note = Some(e);
                    break;
                }
                let (changed, cmds) = (doing.changed, doing.commands);
                if changed.is_empty() && cmds.is_empty() {
                    continue;
                }
                if let Some(id) = &action.id {
                    made.insert(id);
                }
                let line = action.what.replace("{files}", &changed.join(", "));
                if !what.contains(&line) {
                    what.push(line);
                }
                if let Some(w) = &action.why
                    && !whys.contains(w)
                {
                    whys.push(w.clone());
                }
                commands.extend(cmds);
            }
        }
        if failed_note.is_some() || (overlay.files.is_empty() && commands.is_empty()) {
            continue;
        }
        let changes: Vec<Change> = overlay
            .files
            .iter()
            .filter_map(|(rel, after)| {
                let path = ArtifactPath::base(rel).ok()?;
                let before = actual.text(&path).ok().flatten();
                let after = after.as_ref().map(|t| {
                    String::from_utf8(format.format(t.as_bytes(), rel))
                        .unwrap_or_else(|_| t.clone())
                });
                (before != after).then(|| Change {
                    path,
                    ownership: Ownership::SetupWritten,
                    audience: Audience::Shared,
                    consent: Consent::Proposal(Proposal::Setup(setup.id.clone())),
                    edits: vec![match after {
                        Some(_) => Edit::WriteFile,
                        None => Edit::DeleteFile,
                    }],
                    after: match &after {
                        Some(t) => After::Text {
                            text: t.clone(),
                            mode: FileMode::Plain,
                        },
                        None => After::Deleted,
                    },
                    before,
                    stuck: false,
                    record: Vec::new(),
                })
            })
            .collect();
        let why = rendered_why(setup.why.as_deref(), &whys);
        out.push(SetupProposal {
            setup: setup.id.clone(),
            title: setup.title.clone(),
            what,
            why,
            failed: setup.actions.iter().find_map(|a| a.failed.clone()),
            changes,
            commands,
        });
    }
    (out, notes)
}

/// Accepts a proposal: writes its edits through the one writer, then runs its commands; on any failure puts back
/// every file it changed (its edits and the files its commands may change) and says so (05.74, 05.75). Returns the
/// files it changed.
pub fn accept(
    p: &SetupProposal,
    bases: &Bases,
    runner: &dyn SetupRunner,
) -> Result<Vec<ArtifactPath>, SetupFailure> {
    let fail = |error: String| SetupFailure {
        title: p.title.clone(),
        failed: p.failed.clone().unwrap_or_else(|| p.what.join(", ")),
        error,
    };
    let mut watched: BTreeSet<ArtifactPath> = p.changes.iter().map(|c| c.path.clone()).collect();
    for c in &p.commands {
        let unit = match c {
            Command::AddPackages { unit, .. } | Command::Operation { unit, .. } => unit,
        };
        watched.extend(
            runner
                .touches(unit)
                .iter()
                .filter_map(|f| ArtifactPath::base(f).ok()),
        );
    }
    let snapshot: Vec<(ArtifactPath, Option<String>)> = watched
        .into_iter()
        .map(|path| {
            let text = std::fs::read_to_string(bases.abs(&path)).ok();
            (path, text)
        })
        .collect();
    let put_back = || {
        let now = |path: &ArtifactPath| std::fs::read_to_string(bases.abs(path)).ok();
        let undo: Vec<Change> = snapshot
            .iter()
            .filter(|(path, was)| now(path) != *was)
            .map(|(path, was)| Change {
                path: path.clone(),
                ownership: Ownership::SetupWritten,
                audience: Audience::Shared,
                consent: Consent::None,
                edits: vec![Edit::WriteFile],
                before: now(path),
                after: match was {
                    Some(t) => After::Text {
                        text: t.clone(),
                        mode: FileMode::Plain,
                    },
                    None => After::Deleted,
                },
                stuck: false,
                record: Vec::new(),
            })
            .collect();
        let _ = perform_all(undo.iter(), bases);
    };
    let (_, failure) = perform_all(p.changes.iter(), bases);
    if let Some(e) = failure {
        put_back();
        return Err(fail(error_text(&e)));
    }
    for c in &p.commands {
        let res = match c {
            Command::AddPackages { unit, packages } => runner.add_packages(unit, packages),
            Command::Operation { unit, tool, op } => runner.operation(unit, tool, op),
        };
        if let Err(e) = res {
            put_back();
            return Err(fail(e));
        }
    }
    Ok(snapshot
        .into_iter()
        .filter(|(path, was)| std::fs::read_to_string(bases.abs(path)).ok() != *was)
        .map(|(path, _)| path)
        .collect())
}

fn error_text(e: &WriteError) -> String {
    e.to_string()
}

/// The file a setup action's edit writes in a unit (`toml`, `json`, `yaml` and `ini` actions), repository-relative;
/// `None` for an action that edits no single file, or an unknown action.
pub fn action_file(setup: &Setup, action: &ActionId, unit: &str) -> Option<String> {
    let step = &setup
        .actions
        .iter()
        .find(|a| a.id.as_ref() == Some(action))?
        .step;
    match step {
        SetupStep::Toml(sec)
        | SetupStep::Json(sec)
        | SetupStep::Yaml(sec)
        | SetupStep::Ini(sec) => s(sec.value(), "file").map(|f| join(unit, f)),
        _ => None,
    }
}

/// One setup action's edit, written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionWritten {
    /// The file it changed, repository-relative.
    pub file: String,
    /// Each key it added with the action's value, in the action's order (04.54): a `toml` or `ini` key as `keys`
    /// names it, a `json` pointer without its leading `/` and with `/` read as `.`, a `yaml` key; a string value as
    /// it is, any other as JSON.
    pub added: Vec<(String, String)>,
}

impl ActionWritten {
    /// The advice the agent reads (04.54): `<file>: added <key> = <value>, ….`
    pub fn advice(&self) -> String {
        let keys: Vec<String> = self
            .added
            .iter()
            .map(|(k, v)| format!("{k} = {v}"))
            .collect();
        format!("{}: added {}.", self.file, keys.join(", "))
    }
}

fn shown(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// The keys of a file-editing step that `before` lacks, with the step's values.
fn lacking(step: &SetupStep, before: Option<&str>) -> Vec<(String, String)> {
    match step {
        SetupStep::Toml(sec) => {
            let v = sec.value();
            let doc = before.unwrap_or_default().parse::<DocumentMut>().ok();
            let mut table = doc.as_ref().map(DocumentMut::as_table);
            for seg in s(v, "table")
                .map(|t| t.split('.').collect::<Vec<_>>())
                .unwrap_or_default()
            {
                table = table.and_then(|t| t.get(seg)).and_then(Item::as_table);
            }
            field(v, "keys")
                .and_then(Value::as_object)
                .map(|keys| {
                    keys.iter()
                        .filter(|(k, _)| !table.is_some_and(|t| t.contains_key(k)))
                        .map(|(k, x)| (k.clone(), shown(x)))
                        .collect()
                })
                .unwrap_or_default()
        }
        SetupStep::Ini(sec) => {
            let v = sec.value();
            let section = s(v, "section").unwrap_or_default();
            let ini = forge_core::ini::Ini::parse(
                before.unwrap_or_default(),
                forge_core::ini::KeyCase::Lower,
            )
            .ok();
            field(v, "keys")
                .and_then(Value::as_object)
                .map(|keys| {
                    keys.iter()
                        .filter(|(k, _)| {
                            ini.as_ref()
                                .and_then(|i| i.get(section, &k.to_lowercase()))
                                .is_none()
                        })
                        .map(|(k, x)| (k.clone(), shown(x)))
                        .collect()
                })
                .unwrap_or_default()
        }
        SetupStep::Json(sec) => {
            let v = sec.value();
            let pointer = s(v, "pointer").unwrap_or_default();
            let has = JsonDoc::parse(before)
                .ok()
                .and_then(|d| d.get(pointer_path(pointer).segments()))
                .is_some();
            if has {
                return Vec::new();
            }
            let key = pointer.trim_start_matches('/').replace('/', ".");
            vec![(key, shown(field(v, "value").unwrap_or(&Value::Null)))]
        }
        SetupStep::Yaml(sec) => {
            let v = sec.value();
            let Some(key) = s(v, "key") else {
                return Vec::new();
            };
            let text = before.unwrap_or_default();
            let doc = if text.trim().is_empty() {
                Value::Null
            } else {
                forge_core::yaml::parse_strict(text)
                    .map(|d| d.value)
                    .unwrap_or(Value::Null)
            };
            let lacks = match s(v, "list") {
                None => doc.get(key).is_none(),
                Some(list) => doc
                    .get(list)
                    .and_then(Value::as_array)
                    .is_some_and(|items| items.iter().any(|i| i.get(key).is_none())),
            };
            if lacks {
                vec![(
                    key.to_owned(),
                    shown(field(v, "value").unwrap_or(&Value::Null)),
                )]
            } else {
                Vec::new()
            }
        }
        _ => Vec::new(),
    }
}

/// Performs one setup action's file edit now (04.54: a file the change created gets the edit of the action a
/// `keys` enforcement names before it is asserted): one [`Ownership::SetupWritten`] change written by the one
/// writer and, like an accepted setup's, never recorded (05.78). `Ok(None)`: the file already has what the action
/// adds, or the action edits no single file. `unit` is the unit's directory.
pub fn write_action(
    setup: &Setup,
    action: &ActionId,
    unit: &str,
    bases: &Bases,
) -> Result<Option<ActionWritten>, String> {
    let Some(found) = setup.actions.iter().find(|a| a.id.as_ref() == Some(action)) else {
        return Err(format!("{}: no action {action}", setup.id));
    };
    let Some(file) = action_file(setup, action, unit) else {
        return Ok(None);
    };
    let path = ArtifactPath::base(&file).map_err(|e| e.to_string())?;
    let actual = Actual::new(bases.clone());
    let before = actual.text(&path).map_err(|e| e.to_string())?;
    let added = lacking(&found.step, before.as_deref());
    if added.is_empty() {
        return Ok(None);
    }
    let mut overlay = Overlay {
        actual: &actual,
        files: BTreeMap::new(),
    };
    let mut doing = Doing {
        overlay: &mut overlay,
        unit,
        specs: &ToolSpecs::default(),
        runner: &NoRunner,
        unit_files: &|_| Vec::new(),
        changed: Vec::new(),
        commands: Vec::new(),
    };
    doing.step(setup, &found.step)?;
    let Some(Some(after)) = overlay.files.remove(&file) else {
        return Ok(None);
    };
    let change = Change {
        path,
        ownership: Ownership::SetupWritten,
        audience: Audience::Shared,
        consent: Consent::None,
        edits: vec![Edit::WriteFile],
        after: After::Text {
            text: after,
            mode: FileMode::Plain,
        },
        before,
        stuck: false,
        record: Vec::new(),
    };
    if let (_, Some(e)) = perform_all(std::iter::once(&change), bases) {
        return Err(error_text(&e));
    }
    Ok(Some(ActionWritten { file, added }))
}

/// The runner of a single file edit, which runs nothing.
struct NoRunner;

impl SetupRunner for NoRunner {
    fn missing_packages(&self, _: &str, _: &[DevPackage]) -> Vec<DevPackage> {
        Vec::new()
    }
    fn tool_package(&self, _: &str, _: &ToolId) -> Option<DevPackage> {
        None
    }
    fn add_packages(&self, _: &str, _: &[DevPackage]) -> Result<(), String> {
        Err("no packages are added here".into())
    }
    fn operation(&self, _: &str, _: &ToolId, _: &OpName) -> Result<(), String> {
        Err("no operation runs here".into())
    }
    fn touches(&self, _: &str) -> Vec<String> {
        Vec::new()
    }
    fn extension(&self, _: &CodeRef<kind::SetupAction>, _: &str, _: &Value) -> SetupResponse {
        SetupResponse::Failed("no extension runs here".into())
    }
}
