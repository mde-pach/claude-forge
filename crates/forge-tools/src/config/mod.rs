//! Where the project configures a tool and how Forge's settings reach it (06.56–06.69): config locations found by
//! one function, Forge's layer and the personal layer, rendered as values. Nothing here writes the project's
//! files: apply (forge-apply) is the only writer; this module says what each file should hold.

pub mod dialect;
pub mod says;

use forge_core::relpath::join;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use forge_core::ids::ToolId;
use forge_core::keypath::Segments;
pub use forge_packs::model::tool_config::{
    Config, DialectKind, Include, Layering, Location, OwnedKeys, Personal, Within,
};
use serde_json::{Map, Value};

pub use dialect::{Dialect, DialectError, HasDialect, IncludeAt, IncludeEdit, ListForm, Removal};
use forge_packs::model::items::ToolCheck;
use forge_packs::model::support::Tool;
use forge_packs::model::values::DataFormat;
use forge_sdk::action::ConfigPlace;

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
    /// Its format; `None` for a module.
    pub format: Option<DataFormat>,
    /// The part of it.
    pub within: Within,
    /// Whether it is the config of releases before those the tool's file covers, which Forge does not attach to (06.159).
    pub before: bool,
}

fn parent(dir: &str) -> Option<&str> {
    if dir.is_empty() {
        return None;
    }
    Some(forge_core::relpath::dir_of(dir))
}

/// The project's files as the config locations ask them, by repository path.
pub trait ProjectFiles {
    /// Whether there is a file at `path`.
    fn is_file(&self, path: &str) -> bool;
    /// Its text; `None` when it cannot be read.
    fn text(&self, path: &str) -> Option<String>;
}

/// The files of the checkout at a root directory, on disk.
impl ProjectFiles for Path {
    fn is_file(&self, path: &str) -> bool {
        self.join(path).is_file()
    }

    fn text(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(self.join(path)).ok()
    }
}

/// Where the project configures `spec`'s tool for `dir` (06.56): the first location, in the tool's order, found
/// in `dir` or the nearest directory above it, up to the root. The one answer every consumer gets (06.57).
pub fn location<F: ProjectFiles + ?Sized>(spec: &Tool, files: &F, dir: &str) -> Option<FoundConfig> {
    let cfg = spec.config.as_ref()?;
    // 06.159: the config files of the releases before the covered ones are the project's config too, after the tool's own
    let current = cfg.locations.iter().map(|l| (l, false));
    let all: Vec<(&Location, bool)> = current.chain(spec.before().map(|l| (l, true))).collect();
    let mut d = Some(dir);
    while let Some(at) = d {
        for &(l, before) in &all {
            let Some(rel) = join(at, &l.file) else { continue };
            if !files.is_file(&rel) {
                continue;
            }
            let holds = l.within == Within::File
                || l.always
                || files.text(&rel).is_some_and(|s| matches!(ConfigPlace::of(l).read(&s), Ok(Some(_))));
            if holds {
                let (dir, within) = (at.to_owned(), l.within.clone());
                return Some(FoundConfig { file: rel, dir, format: l.format, within, before });
            }
            if l.ends_search {
                return None;
            }
        }
        d = parent(at);
    }
    None
}

/// The tool's config places as pack code reads them (an action or setup request's `config`), in its search order.
pub fn places(spec: &Tool) -> Vec<ConfigPlace> {
    spec.config.iter().flat_map(|c| &c.locations).map(ConfigPlace::of).collect()
}

/// Whether the tool counts as configured for `dir`: the tool has no `config` (06.58), a location is found, or
/// Forge's layer, which its runs are given there, has been written (06.61). The one answer to 06.20 and 04.47, the
/// plan's; only files decide it.
pub fn configured<F: ProjectFiles + ?Sized>(spec: &Tool, files: &F, dir: &str) -> bool {
    // 06.159: asked before the release is resolved, the config of any release counts
    spec.at_each_release().any(|spec| {
        spec.config.as_ref().is_none_or(|c| c.locations.is_empty())
            || location(&spec, files, dir).is_some()
            || (forge_runs_layer(&spec) && own_layer(&spec).is_some_and(|l| files.is_file(&l)))
    })
}

/// Whether the project configures the tool for `dir` (06.56) in the config of any release it describes (06.159),
/// as the plan asks before the release is resolved.
pub fn project_configures<F: ProjectFiles + ?Sized>(spec: &Tool, files: &F, dir: &str) -> bool {
    spec.at_each_release().any(|spec| location(&spec, files, dir).is_some())
}

/// Whether Forge can give its own runs its layer where the project has no config for the tool (06.61): the tool
/// takes a config file option and Forge writes a layer of it.
pub fn forge_runs_layer(spec: &Tool) -> bool {
    spec.config.as_ref().is_some_and(|c| c.personal.arg.is_some() && c.layering.is_some() && layer_file(c).is_some())
}

/// Forge's own layer file of the tool, repository-relative (`.forge/tools/<file>`), whatever its layering.
pub fn own_layer(spec: &Tool) -> Option<String> {
    join(FORGE_LAYERS, layer_file(spec.config.as_ref()?)?)
}

/// The config file an invocation in `dir` is given (06.45, 06.61): the personal layer when one applies, else
/// Forge's layer where the project has no config for the tool (when the file exists).
pub fn run_layer(spec: &Tool, root: &Path, dir: &str) -> Option<PathBuf> {
    personal_layer(spec, root, dir).or_else(|| {
        if !forge_runs_layer(spec) || location(spec, root, dir).is_some() {
            return None;
        }
        let path = root.join(own_layer(spec)?);
        path.is_file().then_some(path)
    })
}

/// The settings an invocation in `dir` runs with, as its config files state them (06.108): the layer it is given
/// ([`run_layer`]), else the project's config, over the files it includes. `None`: there is no config, or one of these
/// files is not read (a module, a package's).
pub fn stated(spec: &Tool, root: &Path, dir: &str) -> Option<Value> {
    let (cfg, dialect) = dialect_of(spec).ok()?;
    let (file, table) = match run_layer(spec, root, dir) {
        Some(layer) => (layer.strip_prefix(root).ok()?.to_str()?.to_owned(), Segments::default()),
        None => location(spec, root, dir).map(|found| (found.file, found.within.table()))?,
    };
    let include = match &cfg.layering {
        Some(Layering::Include(i)) => Some(i),
        _ => None,
    };
    over_included(dialect, include, root, (&file, &table), &mut Vec::new())
}

/// The settings of `file` at `table`, over those of the files it includes, a later one over an earlier.
fn over_included(
    dialect: &dyn Dialect,
    include: Option<&Include>,
    root: &Path,
    (file, table): (&str, &Segments),
    reading: &mut Vec<String>,
) -> Option<Value> {
    if reading.iter().any(|f| f == file) {
        return None;
    }
    let text = std::fs::read_to_string(root.join(file)).ok()?;
    let doc = dialect.read(&text).ok()?;
    let mut settings = Value::Object(Map::new());
    if let Some(inc) = include {
        let at = IncludeAt { table, key: inc.key.as_deref(), list: ListForm::of(inc.list) };
        reading.push(file.to_owned());
        for path in dialect.included(&text, &at).ok()? {
            let included = join(forge_core::relpath::dir_of(file), &path)?;
            let own = Segments::default();
            override_with(&mut settings, over_included(dialect, include, root, (&included, &own), reading)?);
        }
        reading.pop();
    }
    override_with(&mut settings, table.get(&doc).cloned().unwrap_or_default());
    Some(settings)
}

/// Lays `over` on `settings`: maps deeply, any other value in place of what is there.
fn override_with(settings: &mut Value, over: Value) {
    match (settings, over) {
        (Value::Object(under), Value::Object(over)) => {
            for (key, value) in over {
                override_with(under.entry(key).or_insert(Value::Null), value);
            }
        }
        (Value::Object(_), Value::Null) => {}
        (slot, value) => *slot = value,
    }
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
        Some(Layering::Include(i)) => join(FORGE_LAYERS, &i.file),
        _ => None,
    }
}

/// The personal layer for `dir`, repository-relative (06.66): `.forge/personal/tools/<dir>/<file>` of `dir`'s
/// nearest config location directory, `.forge/personal/tools/<file>` at the root.
pub fn personal_layer_path(spec: &Tool, root: &Path, dir: &str) -> Option<String> {
    let cfg = spec.config.as_ref()?;
    let file = layer_file(cfg)?;
    let at = location(spec, root, dir).map(|f| f.dir).unwrap_or_default();
    join(&join(PERSONAL_LAYERS, &at)?, file)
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

/// How many places of a JavaScript or TypeScript module do not parse: an edit of one adds none.
pub fn syntax_errors(module: &str) -> usize {
    use ast_grep_core::tree_sitter::LanguageExt;
    let tree = ast_grep_language::SupportLang::TypeScript.ast_grep(module);
    tree.root().dfs().filter(|n| n.is_error() || n.is_missing()).count()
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

/// The files of a rule's scope, as a layer several units share can say them: globs that hold at any depth (`**/…`),
/// `!` before an exclusion; an empty list says nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayerFiles {
    /// Its language's file names.
    pub names: Vec<String>,
    /// Its entries.
    pub paths: Vec<String>,
}

/// One `tool` enforcement in effect, as Forge's layer receives it (04.45).
#[derive(Debug, Clone, PartialEq)]
pub struct LayerEntry {
    /// The files of its rule's scope, for a format whose settings can hold for some files.
    pub files: LayerFiles,
    /// Its codes, under the names the installed release uses (06.54), switched on at a blocking level.
    pub codes: Vec<String>,
    /// The options of codes that take some (04.127).
    pub options: Vec<(String, Value)>,
    /// Its `settings`, relative to the tool's table.
    pub settings: Value,
}

impl LayerEntry {
    /// The entry of `check` for `files` with `codes` of its codes, each under the name `rename` gives it on the installed release
    /// (06.54). A code that release does not have is left out, its options with it (06.52): `None` when every one was
    /// (a check of settings only stays).
    pub fn of<'c>(
        check: &'c ToolCheck,
        files: LayerFiles,
        codes: impl IntoIterator<Item = &'c str>,
        rename: &dyn Fn(&str) -> Option<String>,
    ) -> Option<LayerEntry> {
        let mut codes = codes.into_iter().peekable();
        let asked = codes.peek().is_some();
        let codes: Vec<String> = codes.filter_map(rename).collect();
        if asked && codes.is_empty() {
            return None;
        }
        // what is said of a code goes by the name the code has there
        let options = check.options.iter().filter_map(|(k, v)| {
            let name = if check.codes.contains(k) { rename(k)? } else { k.clone() };
            Some((name, v.clone()))
        });
        let options = options.collect();
        Some(LayerEntry { files, codes, options, settings: Value::Object(check.settings.clone()) })
    }
}

/// A file content apply should write, or an edit it should make, with what it says about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigWrite {
    /// The file, repository-relative.
    pub file: String,
    /// Each key Forge owns there and its value: the include key (none for a module's import) and the layer's path from
    /// the file, or each code and its level.
    pub keys: Vec<(Segments, Value)>,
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
    /// A code has options, and the tool file says no place for them (no `options` on the `audit.effective.at` entry placing it, 06.146).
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

/// Puts `value` at a JSON pointer's key path, creating maps on the way (lists for index segments). An index under
/// a scalar makes it a list with the scalar first (a level becomes `[<level>, …]`). `None` when the pointer goes
/// through a value that holds no keys.
fn put(doc: &mut Value, pointer: &Segments, value: Value) -> Option<()> {
    let (parts, how) = match pointer.split_last() {
        Some(("-", list)) => (list, Put::Append),
        _ => (pointer.clone(), Put::Set),
    };
    let mut at = doc;
    for p in parts.segments() {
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

/// Where a code goes in a config (06.145).
struct CodePlace {
    /// The pointer, filled.
    pointer: Segments,
    /// What is written there: the first level of `effective.on`, or the code itself for a list.
    value: Value,
    /// Where its options go, filled (06.146).
    options: Option<Segments>,
}

/// Where `code` goes (06.145): the first pointer of the first `audit.effective.at` pattern matching it.
fn code_place(spec: &Tool, code: &str) -> Option<CodePlace> {
    let eff = spec.audit.as_ref()?.effective.as_ref()?;
    for at in &eff.at {
        let Some(parts) = at.code.fields(code) else { continue };
        let pointer = at.pointers.first()?.of(code, &parts);
        let appends = pointer.segments().last().is_some_and(|s| s == "-");
        let value = if appends { Value::String(code.to_owned()) } else { eff.on.first()?.clone() };
        let options = at.options.as_ref().map(|o| o.of(code, &parts));
        return Some(CodePlace { pointer, value, options });
    }
    None
}

/// The tool's `config` and its dialect; a tool without either renders nothing.
fn dialect_of(spec: &Tool) -> Result<(&Config, &'static dyn Dialect), RenderError> {
    let cfg = spec.config.as_ref().ok_or_else(|| RenderError::NoDialect(spec.id.clone()))?;
    let kind = cfg.dialect_kind().ok_or_else(|| RenderError::NoDialect(spec.id.clone()))?;
    Ok((cfg, kind.dialect()))
}

/// The project config each directory edits, once per file: its config location, else the file Forge creates there
/// (the whole file); directories with neither are left out.
fn targets(cfg: &Config, spec: &Tool, root: &Path, dirs: &[String]) -> Vec<(String, Within)> {
    let mut out: Vec<(String, Within)> = Vec::new();
    for dir in dirs {
        let target = match location(spec, root, dir) {
            Some(found) => (found.file, found.within),
            None => match &cfg.create {
                Some(c) => match join(dir, c) {
                    Some(file) => (file, Within::File),
                    None => continue,
                },
                None => continue,
            },
        };
        if !out.iter().any(|(f, _)| *f == target.0) {
            out.push(target);
        }
    }
    out
}

/// The content of Forge's own layer of the tool ([`own_layer`]), which its runs can be given alone: Forge's layer
/// (06.59), or for an owned-keys tool the entries' codes at their level under its table (06.61).
pub fn render_own_layer(spec: &Tool, entries: &[LayerEntry]) -> Result<String, RenderError> {
    let (cfg, dialect) = dialect_of(spec)?;
    let Some(Layering::OwnedKeys(owned)) = &cfg.layering else {
        return render_forge_layer(spec, entries);
    };
    let codes: BTreeSet<&String> = entries.iter().flat_map(|e| &e.codes).collect();
    let keys: Vec<(String, Value)> = codes.into_iter().map(|c| (c.clone(), owned.level.clone())).collect();
    Ok(dialect.set("", &owned.table, &keys)?)
}

/// The content of Forge's layer `.forge/tools/<file>` (06.59): the tool's `base`, then each entry's codes
/// switched on at a blocking level, then its settings merged in; in a format whose settings can hold for some files,
/// each for the files of its rule's scope. Settings are relative to the tool's table; a shared-file table
/// (`tool.ruff`) is not repeated in Forge's own file.
fn render_forge_layer(spec: &Tool, entries: &[LayerEntry]) -> Result<String, RenderError> {
    let (cfg, dialect) = dialect_of(spec)?;
    let base = match &cfg.base {
        Some(b) => dialect.read(b)?,
        None => Value::Object(Map::new()),
    };
    let mut parts: Vec<(LayerFiles, Value)> = Vec::new();
    let unplaceable =
        |pointer: &Segments| RenderError::Unplaceable { tool: spec.id.clone(), pointer: pointer.pointer() };
    for e in entries {
        let files = if dialect.by_files() { e.files.clone() } else { LayerFiles::default() };
        let at = parts.iter().position(|(f, _)| *f == files).unwrap_or_else(|| {
            parts.push((files, if parts.is_empty() { base.clone() } else { Value::Object(Map::new()) }));
            parts.len() - 1
        });
        let doc = &mut parts[at].1;
        for code in &e.codes {
            let CodePlace { pointer, value, options: options_at } = code_place(spec, code)
                .ok_or_else(|| RenderError::NoCodePlace { tool: spec.id.clone(), code: code.clone() })?;
            put(doc, &pointer, value).ok_or_else(|| unplaceable(&pointer))?;
            if let Some((_, options)) = e.options.iter().find(|(c, _)| c == code) {
                let pointer = options_at
                    .as_ref()
                    .ok_or_else(|| RenderError::NoOptionsPlace { tool: spec.id.clone(), code: code.clone() })?;
                put(doc, pointer, options.clone()).ok_or_else(|| unplaceable(pointer))?;
            }
        }
        merge(doc, &e.settings);
    }
    if parts.is_empty() {
        parts.push((LayerFiles::default(), base));
    }
    Ok(dialect.layer(&parts)?)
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
    let (cfg, dialect) = dialect_of(spec)?;
    let Some(Layering::Include(inc)) = &cfg.layering else {
        return Ok(Vec::new());
    };
    let Some(layer) = forge_layer(spec) else { return Ok(Vec::new()) };
    let writes = targets(cfg, spec, root, dirs).into_iter().map(|(file, within)| {
        let path = relative(&file, &layer, inc.dot);
        let table = within.table();
        let at = IncludeAt { table: &table, key: inc.key.as_deref(), list: ListForm::of(inc.list) };
        let edit = match read(&file) {
            Some(t) => dialect.include(&t, &at, &path),
            None => IncludeEdit::Created(dialect.create(&at, &path)),
        };
        let key = table.join(&Segments::new(inc.key.clone()));
        ConfigWrite { file, keys: vec![(key, Value::String(path))], edit }
    });
    Ok(writes.collect())
}

/// Owned keys (06.64): each code at `level` under `table` in the project's config location for each directory.
pub fn owned_key_edits(
    spec: &Tool,
    root: &Path,
    dirs: &[String],
    codes: &[String],
    read: &dyn Fn(&str) -> Option<String>,
) -> Result<Vec<ConfigWrite>, RenderError> {
    let (cfg, dialect) = dialect_of(spec)?;
    let Some(Layering::OwnedKeys(owned)) = &cfg.layering else {
        return Ok(Vec::new());
    };
    let keys: Vec<(String, Value)> = codes.iter().map(|c| (c.clone(), owned.level.clone())).collect();
    let mut out = Vec::new();
    for (file, within) in targets(cfg, spec, root, dirs) {
        let table = within.table().join(&owned.table);
        let edit = match read(&file) {
            Some(text) => match dialect.set(&text, &table, &keys) {
                Ok(t) if t == text => IncludeEdit::AlreadyIncluded,
                Ok(t) => IncludeEdit::Edited(t),
                Err(e) => IncludeEdit::Manual(e.to_string()),
            },
            None => IncludeEdit::Created(dialect.set("", &table, &keys)?),
        };
        let keys = keys.iter().map(|(code, level)| (table.child(code), level.clone())).collect();
        out.push(ConfigWrite { file, keys, edit });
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
    let (cfg, dialect) = dialect_of(spec)?;
    let layer = personal_layer_path(spec, root, dir).ok_or_else(|| RenderError::NoDialect(spec.id.clone()))?;
    let found = location(spec, root, dir);
    match &cfg.layering {
        Some(Layering::OwnedKeys(owned)) => {
            // Without a project location, the person's levels go on Forge's layer (06.61, 06.67).
            let own = || own_layer(spec).and_then(|l| read(&l));
            let text = found.as_ref().map_or_else(own, |f| read(&f.file)).unwrap_or_default();
            let table = found.as_ref().map(|f| f.within.table()).unwrap_or_default().join(&owned.table);
            let keys: Vec<(String, Value)> =
                entries.iter().flat_map(|e| e.codes.iter().map(|c| (c.clone(), owned.level.clone()))).collect();
            Ok((layer, dialect.set(&text, &table, &keys)?))
        }
        _ => {
            let body = render_forge_layer(spec, entries)?;
            let inc = match &cfg.layering {
                Some(Layering::Include(i)) => i,
                _ => return Ok((layer, body)),
            };
            // Without a project location, the personal layer includes Forge's layer (06.61, 06.67).
            let included = match found {
                Some(f) => f.file,
                None => match own_layer(spec) {
                    Some(l) => l,
                    None => return Ok((layer, body)),
                },
            };
            let path = relative(&layer, &included, inc.dot);
            let at = IncludeAt { table: &Segments::default(), key: inc.key.as_deref(), list: ListForm::of(inc.list) };
            let text = match dialect.over(&body, &at, &path) {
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
    let (Ok((cfg, dialect)), Some(layer)) = (dialect_of(spec), forge_layer(spec)) else {
        return Vec::new();
    };
    let Ok(doc) = dialect.read(text) else {
        return Vec::new();
    };
    let table = found.within.table();
    let Some(settings) = table.get(&doc) else {
        return Vec::new();
    };
    cfg.replaces
        .iter()
        .filter(|(key, _)| key.get(settings).is_some())
        .map(|(key, instead)| {
            format!(
                "{}: {} replaces the settings of {layer}, which it includes, so the project's rules are not enforced: make it {}",
                found.file,
                table.join(key),
                table.join(instead)
            )
        })
        .collect()
}
