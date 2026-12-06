//! Where the project configures a tool and how Forge's settings reach it (06.56–06.69): config locations found by
//! one function, Forge's layer and the personal layer, rendered as values. Nothing here writes the project's
//! files: apply (forge-apply) is the only writer; this module says what each file should hold.

pub mod dialect;
pub mod json_edit;

use std::path::{Path, PathBuf};

use forge_core::ids::ToolId;
pub use forge_packs::model::tool_config::{
    Config, DialectKind, Include, Layering, Location, OwnedKeys, Personal, Within,
};
use serde_json::{Map, Value};

pub use dialect::{Dialect, DialectError, HasDialect, IncludeAt, IncludeEdit, ListForm, Removal};
use forge_packs::model::support::Tool;
pub use json_edit::{JsonDoc, JsonEditError};

/// Forge's layers directory (06.59 "Forge's layer").
pub const FORGE_LAYERS: &str = ".forge/tools";
/// The personal layers directory (06.66).
pub const PERSONAL_LAYERS: &str = ".forge/personal/tools";

/// A config location found for a directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundConfig {
    /// The file, repository-relative.
    pub file: String,
    /// The directory holding it, repository-relative (`""` for the root).
    pub dir: String,
    /// The part of it.
    pub within: Within,
}

/// `name` under `dir`; an empty part is no segment (the root directory, or no name).
fn join(dir: &str, name: &str) -> String {
    match (dir.is_empty(), name.is_empty()) {
        (true, _) => name.to_owned(),
        (false, true) => dir.to_owned(),
        (false, false) => format!("{dir}/{name}"),
    }
}

fn parent(dir: &str) -> Option<&str> {
    if dir.is_empty() {
        return None;
    }
    Some(dir.rsplit_once('/').map_or("", |(p, _)| p))
}

fn has_table(text: &str, table: &[String]) -> bool {
    let Ok(v) = forge_core::toml_doc::parse(text) else {
        return false;
    };
    table.iter().try_fold(&v, |at, k| at.get(k)).is_some_and(Value::is_object)
}

fn has_section(text: &str, section: &str) -> bool {
    forge_core::ini::Ini::parse(text).is_ok_and(|i| i.has_section(section))
}

/// Where the project configures `spec`'s tool for `dir` (06.56): the first location, in the tool's order, found
/// in `dir` or the nearest directory above it, up to the root. The one answer every consumer gets (06.57).
pub fn location(spec: &Tool, root: &Path, dir: &str) -> Option<FoundConfig> {
    let cfg = spec.config.as_ref()?;
    let mut d = Some(dir);
    while let Some(at) = d {
        for l in &cfg.locations {
            let rel = join(at, &l.file);
            let path = root.join(&rel);
            if !path.is_file() {
                continue;
            }
            let holds = match &l.within {
                Within::File => true,
                Within::Table(t) => l.always || std::fs::read_to_string(&path).is_ok_and(|s| has_table(&s, t)),
                Within::Section(s) => l.always || std::fs::read_to_string(&path).is_ok_and(|x| has_section(&x, s)),
            };
            if holds {
                return Some(FoundConfig { file: rel, dir: at.to_owned(), within: l.within.clone() });
            }
            if l.ends_search {
                return None;
            }
        }
        d = parent(at);
    }
    None
}

/// Whether the tool counts as configured for `dir`: a location is found, or the tool has no `config` (06.58).
pub fn configured(spec: &Tool, root: &Path, dir: &str) -> bool {
    spec.config.as_ref().is_none_or(|c| c.locations.is_empty()) || location(spec, root, dir).is_some()
}

/// The file name of the tool's layers: the include's file, else the file Forge creates, else the first location.
fn layer_file(cfg: &Config) -> Option<&str> {
    match &cfg.layering {
        Some(Layering::Include(i)) => Some(i.file.as_str()),
        _ => cfg.create.as_deref().or_else(|| cfg.locations.first().map(|l| l.file.as_str())),
    }
}

/// Forge's layer, repository-relative (`.forge/tools/<file>`), for a tool layered by `include`.
pub fn forge_layer(spec: &Tool) -> Option<String> {
    match &spec.config.as_ref()?.layering {
        Some(Layering::Include(i)) => Some(format!("{FORGE_LAYERS}/{}", i.file)),
        _ => None,
    }
}

/// The personal layer for `dir`, repository-relative (06.66): `.forge/personal/tools/<dir>/<file>` of `dir`'s
/// nearest config location directory, `.forge/personal/tools/<file>` at the root.
pub fn personal_layer_path(spec: &Tool, root: &Path, dir: &str) -> Option<String> {
    let cfg = spec.config.as_ref()?;
    let file = layer_file(cfg)?;
    let at = location(spec, root, dir).map(|f| f.dir).unwrap_or_default();
    Some(join(&join(PERSONAL_LAYERS, &at), file))
}

/// The personal layer that applies to an invocation in `dir`, when the file exists (06.45).
pub fn personal_layer(spec: &Tool, root: &Path, dir: &str) -> Option<PathBuf> {
    let rel = personal_layer_path(spec, root, dir)?;
    let path = root.join(rel);
    path.is_file().then_some(path)
}

/// `target` (repository-relative) as the config file `from` (repository-relative) names it: relative to its
/// directory, `./` before it at the root under `dot` (06.63 matches either).
pub fn relative(from: &str, target: &str, dot: bool) -> String {
    let depth = from.matches('/').count();
    if depth == 0 {
        if dot { format!("./{target}") } else { target.to_owned() }
    } else {
        format!("{}{target}", "../".repeat(depth))
    }
}

/// Whether two include paths name the same file: written with or without `./` (06.63).
pub fn same_path(a: &str, b: &str) -> bool {
    a.trim_start_matches("./") == b.trim_start_matches("./")
}

/// Whether `found` holds what Forge recorded at a key: the same value, or (an include path) a list or string naming it.
pub fn holds(found: Option<&Value>, recorded: &Value) -> bool {
    match (found, recorded) {
        (Some(Value::String(f)), Value::String(r)) => same_path(f, r),
        (Some(Value::Array(items)), Value::String(r)) => {
            items.iter().any(|i| i.as_str().is_some_and(|s| same_path(s, r)))
        }
        (Some(f), r) => f == r,
        (None, _) => false,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Rendering what apply writes

/// One `tool` enforcement in effect, as Forge's layer receives it (04.45).
#[derive(Debug, Clone, PartialEq)]
pub struct LayerEntry {
    /// Its codes, under the names the installed release uses (06.54), switched on at a blocking level.
    pub codes: Vec<String>,
    /// The options of codes that take some (04.127).
    pub options: Vec<(String, Value)>,
    /// Its `settings`, relative to the tool's table.
    pub settings: Value,
}

/// A file content apply should write, or an edit it should make, with what it says about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigWrite {
    /// The file, repository-relative.
    pub file: String,
    /// What the dialect did: `already-included`, `edited`, `created`, or `manual` (06.62).
    pub edit: IncludeEdit,
}

/// Something forge-tools cannot render.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RenderError {
    /// The tool has no `config` (or no dialect).
    #[error("{0} has no config dialect")]
    NoDialect(ToolId),
    /// The tool's file says no place for a code (no `audit.effective.at` pattern matches it, 06.145).
    #[error("{tool}: the tool file says no place to switch {code} on")]
    NoCodePlace {
        /// The tool.
        tool: ToolId,
        /// The code.
        code: String,
    },
    /// A code has options, and the tool file says no place for them (no `config.options_at`, 06.146).
    #[error("{tool}: the tool file says no place for {code}'s options")]
    NoOptionsPlace {
        /// The tool.
        tool: ToolId,
        /// The code.
        code: String,
    },
    /// A place goes through a value that is neither a map nor a list (06.145).
    #[error("{tool}: {pointer} goes through a value that holds no keys")]
    Unplaceable {
        /// The tool.
        tool: ToolId,
        /// The pointer.
        pointer: String,
    },
    /// The dialect failed.
    #[error(transparent)]
    Dialect(#[from] DialectError),
}

/// Merges `b` into `a`: objects deeply, arrays joined with each item once (06.59).
pub fn merge(a: &mut Value, b: &Value) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in y {
                match x.get_mut(k) {
                    Some(old) => merge(old, v),
                    None => {
                        x.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            for v in y {
                if !x.contains(v) {
                    x.push(v.clone());
                }
            }
        }
        (slot, v) => *slot = v.clone(),
    }
}

/// What a pointer does at its end (06.145).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Put {
    /// The value replaces what is there.
    Set,
    /// The value is appended to the list there, once (a pointer ending in `/-`).
    Append,
}

/// Puts `value` at a JSON pointer, creating maps on the way (lists for index segments). An index under a scalar
/// makes it a list with the scalar first (a level becomes `[<level>, …]`). `None` when the pointer goes through
/// a value that holds no keys.
fn put(doc: &mut Value, pointer: &str, value: Value) -> Option<()> {
    let mut parts: Vec<String> = pointer.split('/').skip(1).map(|p| p.replace("~1", "/").replace("~0", "~")).collect();
    let how = if parts.last().is_some_and(|p| p == "-") {
        parts.pop();
        Put::Append
    } else {
        Put::Set
    };
    let mut at = doc;
    for p in &parts {
        match p.parse::<usize>() {
            Ok(i) => {
                if !at.is_array() {
                    let first = std::mem::take(at);
                    *at = Value::Array(if first.is_null() { Vec::new() } else { vec![first] });
                }
                let Value::Array(a) = at else { return None };
                if a.len() <= i {
                    a.resize(i + 1, Value::Null);
                }
                at = &mut a[i];
            }
            Err(_) => {
                if at.is_null() {
                    *at = Value::Object(Map::new());
                }
                let Value::Object(m) = at else { return None };
                at = m.entry(p.clone()).or_insert(Value::Null);
            }
        }
    }
    match how {
        Put::Set => *at = value,
        Put::Append => {
            if !at.is_array() {
                *at = Value::Array(Vec::new());
            }
            let Value::Array(a) = at else { return None };
            if !a.contains(&value) {
                a.push(value);
            }
        }
    }
    Some(())
}

/// A pointer template filled with a code and the groups of the pattern that matched it (`~` and `/` escaped).
fn fill_pointer(template: &str, code: &str, groups: &[(String, String)]) -> String {
    let esc = |v: &str| v.replace('~', "~0").replace('/', "~1");
    let mut out = template.replace("{code}", &esc(code));
    for (name, v) in groups {
        out = out.replace(&format!("{{{name}}}"), &esc(v));
    }
    out
}

/// Where a code goes in a config (06.145).
struct CodePlace {
    /// The pointer, filled.
    pointer: String,
    /// What is written there: the first level of `effective.on`, or the code itself for a list.
    value: Value,
    /// The named groups of the `at` pattern that placed it, for `config.options_at` (06.146).
    groups: Vec<(String, String)>,
}

/// Where `code` goes (06.145): the first pointer of the first `audit.effective.at` pattern matching it.
fn code_place(spec: &Tool, code: &str) -> Option<CodePlace> {
    let eff = spec.audit.as_ref()?.effective.as_ref()?;
    for at in &eff.at {
        let Ok(Some(c)) = at.code.regex().captures(code) else {
            continue;
        };
        let groups: Vec<(String, String)> = at
            .code
            .regex()
            .capture_names()
            .flatten()
            .filter_map(|n| c.name(n).map(|m| (n.to_owned(), m.as_str().to_owned())))
            .collect();
        let pointer = fill_pointer(at.pointers.first()?, code, &groups);
        let value = if pointer.ends_with("/-") { Value::String(code.to_owned()) } else { eff.on.first()?.clone() };
        return Some(CodePlace { pointer, value, groups });
    }
    None
}

/// The content of Forge's layer `.forge/tools/<file>` (06.59): the tool's `base`, then each entry's codes
/// switched on at a blocking level, then its settings merged in. Settings are relative to the
/// tool's table; a shared-file table (`tool.ruff`) is not repeated in Forge's own file.
pub fn render_forge_layer(spec: &Tool, entries: &[LayerEntry]) -> Result<String, RenderError> {
    let cfg = spec.config.as_ref().ok_or_else(|| RenderError::NoDialect(spec.id.clone()))?;
    let kind = cfg.dialect_kind().ok_or_else(|| RenderError::NoDialect(spec.id.clone()))?;
    let dialect = kind.dialect();
    let mut doc = match &cfg.base {
        Some(b) => dialect.read(b)?,
        None => Value::Object(Map::new()),
    };
    let unplaceable = |pointer: &str| RenderError::Unplaceable { tool: spec.id.clone(), pointer: pointer.to_owned() };
    for e in entries {
        for code in &e.codes {
            let CodePlace { pointer, value, groups } = code_place(spec, code)
                .ok_or_else(|| RenderError::NoCodePlace { tool: spec.id.clone(), code: code.clone() })?;
            put(&mut doc, &pointer, value).ok_or_else(|| unplaceable(&pointer))?;
            if let Some((_, options)) = e.options.iter().find(|(c, _)| c == code) {
                let at = cfg
                    .options_at
                    .as_deref()
                    .ok_or_else(|| RenderError::NoOptionsPlace { tool: spec.id.clone(), code: code.clone() })?;
                let pointer = fill_pointer(at, code, &groups);
                put(&mut doc, &pointer, options.clone()).ok_or_else(|| unplaceable(&pointer))?;
            }
        }
        merge(&mut doc, &e.settings);
    }
    Ok(dialect.write(&doc)?)
}

/// The include line for each config location (06.61, 06.62): for every unit directory that calls the tool, the
/// edit the dialect makes to the project's config there, or the file created where there is none. `read` reads
/// a repository-relative file (the caller's view of the project, so nothing is read twice).
pub fn include_edits(
    spec: &Tool,
    root: &Path,
    dirs: &[String],
    read: &dyn Fn(&str) -> Option<String>,
) -> Result<Vec<ConfigWrite>, RenderError> {
    let cfg = spec.config.as_ref().ok_or_else(|| RenderError::NoDialect(spec.id.clone()))?;
    let Some(Layering::Include(inc)) = &cfg.layering else {
        return Ok(Vec::new());
    };
    let kind = cfg.dialect_kind().ok_or_else(|| RenderError::NoDialect(spec.id.clone()))?;
    let dialect = kind.dialect();
    let layer = format!("{FORGE_LAYERS}/{}", inc.file);
    let mut out: Vec<ConfigWrite> = Vec::new();
    for dir in dirs {
        let (file, within, text) = match location(spec, root, dir) {
            Some(found) => {
                let text = read(&found.file);
                (found.file, found.within, text)
            }
            None => match &cfg.create {
                Some(c) => (join(dir, c), Within::File, None),
                None => continue,
            },
        };
        if out.iter().any(|w| w.file == file) {
            continue;
        }
        let path = relative(&file, &layer, inc.dot);
        let table: &[String] = match &within {
            Within::Table(t) => t,
            _ => &[],
        };
        let at = IncludeAt { table, key: inc.key.as_deref(), list: ListForm::of(inc.list) };
        let edit = match text {
            Some(t) => dialect.include(&t, &at, &path),
            None => IncludeEdit::Created(dialect.create(&at, &path)),
        };
        out.push(ConfigWrite { file, edit });
    }
    Ok(out)
}

/// Owned keys (06.64): each code at `level` under `table` in the project's config location for each directory.
pub fn owned_key_edits(
    spec: &Tool,
    root: &Path,
    dirs: &[String],
    codes: &[String],
    read: &dyn Fn(&str) -> Option<String>,
) -> Result<Vec<ConfigWrite>, RenderError> {
    let cfg = spec.config.as_ref().ok_or_else(|| RenderError::NoDialect(spec.id.clone()))?;
    let Some(Layering::OwnedKeys(owned)) = &cfg.layering else {
        return Ok(Vec::new());
    };
    let kind = cfg.dialect_kind().ok_or_else(|| RenderError::NoDialect(spec.id.clone()))?;
    let dialect = kind.dialect();
    let level = owned.level.clone();
    let mut out: Vec<ConfigWrite> = Vec::new();
    for dir in dirs {
        let (file, prefix) = match location(spec, root, dir) {
            Some(f) => {
                let prefix = match f.within {
                    Within::Table(t) => Some(t),
                    _ => None,
                };
                (f.file, prefix)
            }
            None => match &cfg.create {
                Some(c) => (join(dir, c), None),
                None => continue,
            },
        };
        if out.iter().any(|w| w.file == file) {
            continue;
        }
        let mut table: Vec<String> = prefix.unwrap_or_default();
        table.extend(owned.table.iter().cloned());
        let keys: Vec<(String, Value)> = codes.iter().map(|c| (c.clone(), level.clone())).collect();
        let edit = match read(&file) {
            Some(text) => match dialect.set(&text, &table, &keys) {
                Ok(t) if t == text => IncludeEdit::AlreadyIncluded,
                Ok(t) => IncludeEdit::Edited(t),
                Err(e) => IncludeEdit::Manual(e.to_string()),
            },
            None => IncludeEdit::Created(dialect.set("", &table, &keys)?),
        };
        out.push(ConfigWrite { file, edit });
    }
    Ok(out)
}

/// The personal layer's content (06.67): with `include`, the project's config at that location included (a path
/// relative to the layer) and the person's entries; with `owned-keys`, a copy of the project's config with the
/// person's levels added.
pub fn render_personal_layer(
    spec: &Tool,
    root: &Path,
    dir: &str,
    entries: &[LayerEntry],
    read: &dyn Fn(&str) -> Option<String>,
) -> Result<(String, String), RenderError> {
    let cfg = spec.config.as_ref().ok_or_else(|| RenderError::NoDialect(spec.id.clone()))?;
    let kind = cfg.dialect_kind().ok_or_else(|| RenderError::NoDialect(spec.id.clone()))?;
    let dialect = kind.dialect();
    let layer = personal_layer_path(spec, root, dir).ok_or_else(|| RenderError::NoDialect(spec.id.clone()))?;
    let found = location(spec, root, dir);
    match &cfg.layering {
        Some(Layering::OwnedKeys(owned)) => {
            let text = found.as_ref().and_then(|f| read(&f.file)).unwrap_or_default();
            let mut table: Vec<String> = Vec::new();
            if let Some(FoundConfig { within: Within::Table(t), .. }) = &found {
                table.extend(t.iter().cloned());
            }
            table.extend(owned.table.iter().cloned());
            let level = owned.level.clone();
            let keys: Vec<(String, Value)> =
                entries.iter().flat_map(|e| e.codes.iter().map(|c| (c.clone(), level.clone()))).collect();
            Ok((layer, dialect.set(&text, &table, &keys)?))
        }
        _ => {
            let body = render_forge_layer(spec, entries)?;
            let inc = match &cfg.layering {
                Some(Layering::Include(i)) => i,
                _ => return Ok((layer, body)),
            };
            let Some(f) = found else {
                return Ok((layer, body));
            };
            let path = relative(&layer, &f.file, inc.dot);
            let at = IncludeAt { table: &[], key: inc.key.as_deref(), list: ListForm::of(inc.list) };
            let text = match dialect.include(&body, &at, &path) {
                IncludeEdit::Edited(t) | IncludeEdit::Created(t) => t,
                IncludeEdit::AlreadyIncluded => body,
                IncludeEdit::Manual(why) => {
                    return Err(RenderError::Dialect(DialectError::Manual(why)));
                }
            };
            Ok((layer, text))
        }
    }
}

/// The keys of the project's config that replace what Forge's layer sets (06.65), each with the apply line
/// `<file>: <key> replaces the settings of .forge/tools/<file>, which it includes, …`.
pub fn replaced_keys(spec: &Tool, found: &FoundConfig, text: &str) -> Vec<String> {
    let Some(cfg) = spec.config.as_ref() else {
        return Vec::new();
    };
    let Some(layer) = forge_layer(spec) else {
        return Vec::new();
    };
    let Some(kind) = cfg.dialect_kind() else {
        return Vec::new();
    };
    let Ok(doc) = kind.dialect().read(text) else {
        return Vec::new();
    };
    let base = match &found.within {
        Within::Table(t) => t.iter().try_fold(&doc, |at, k| at.get(k)),
        _ => Some(&doc),
    };
    let Some(settings) = base else {
        return Vec::new();
    };
    let full = |k: &str| match &found.within {
        Within::Table(t) => format!("{}.{k}", t.join(".")),
        _ => k.to_owned(),
    };
    cfg.replaces
        .iter()
        .filter(|(key, _)| key.split('.').try_fold(settings, |at, k| at.get(k)).is_some())
        .map(|(key, instead)| {
            format!(
                "{}: {} replaces the settings of {layer}, which it includes, so the project's rules are not enforced: make it {}",
                found.file,
                full(key),
                full(instead)
            )
        })
        .collect()
}

/// The include paths the project's config at `found` names, followed through the dialect (06.63), for the
/// audit's reading of the config the tool runs with.
pub fn includes_of(spec: &Tool, found: &FoundConfig, text: &str) -> Vec<String> {
    let Some(cfg) = spec.config.as_ref() else {
        return Vec::new();
    };
    let Some(Layering::Include(inc)) = &cfg.layering else {
        return Vec::new();
    };
    let Some(kind) = cfg.dialect_kind() else {
        return Vec::new();
    };
    let table: &[String] = match &found.within {
        Within::Table(t) => t,
        _ => &[],
    };
    kind.dialect()
        .included(text, &IncludeAt { table, key: inc.key.as_deref(), list: ListForm::of(inc.list) })
        .unwrap_or_default()
}
