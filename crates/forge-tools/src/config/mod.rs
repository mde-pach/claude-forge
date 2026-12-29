//! Where the project configures a tool and how Forge's settings reach it (06.56–06.69): config locations found by
//! one function, Forge's layer and the personal layer, rendered as values. Nothing here writes the project's
//! files: apply (forge-apply) is the only writer; this module says what each file should hold.

pub mod dialect;
pub mod says;

use forge_core::relpath::{join, upward, within};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use forge_core::ids::ToolId;
use forge_core::keypath::Segments;
pub use forge_packs::model::tool_config::{Config, DialectKind, Extends, Location, Within};
use serde_json::{Map, Value};

pub use dialect::{Dialect, DialectError, IncludeAt, IncludeEdit, ListForm, Removal, dialect};
use forge_packs::model::items::ToolCheck;
use forge_packs::model::support::Tool;
use forge_packs::model::tool_ops::CONFIG;
use forge_packs::model::values::DataFormat;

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
    let all: Vec<&Location> = cfg.files.iter().chain(spec.before()).collect();
    let names: Vec<&str> = all.iter().map(|l| l.file.as_str()).collect();
    // the tool's own file is not read
    let part = |l: &Location, file: &str| match &l.key {
        None => Some(Within::File),
        Some(_) => {
            let held = files.text(file).and_then(|text| l.held(&text).ok()?);
            held.map(|(within, _)| within).or_else(|| l.named().filter(|_| l.always))
        }
    };
    upward(dir, &names).filter(|(_, _, file)| files.is_file(file)).find_map(|(dir, i, file)| {
        let (within, before) = (part(all[i], &file)?, i >= cfg.files.len());
        Some(FoundConfig { file, dir: dir.to_owned(), format: all[i].format, within, before })
    })
}

/// The tool's config places as pack code reads them (an action or setup request's `config`), in its search order.
pub fn places(spec: &Tool) -> Vec<Location> {
    spec.config.iter().flat_map(|c| &c.files).cloned().collect()
}

/// Whether the tool counts as configured for `dir`: the tool has no `config` (06.58), a location is found, or
/// Forge's layer, which its runs are given there, has been written (06.61). The one answer to 06.20 and 04.47, the
/// plan's; only files decide it.
pub fn configured<F: ProjectFiles + ?Sized>(spec: &Tool, files: &F, dir: &str) -> bool {
    // 06.159: asked before the release is resolved, the config of any release counts
    spec.at_each_release().any(|spec| {
        spec.config.as_ref().is_none_or(|c| c.files.is_empty())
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
    spec.config.as_ref().is_some_and(|c| c.flag.is_some() && c.is_written())
}

/// Forge's layer of the tool, repository-relative: `.forge/tools/<tool>.settings.<extension>` (06.59).
pub fn own_layer(spec: &Tool) -> Option<String> {
    join(FORGE_LAYERS, &spec.config.as_ref()?.layer_file(spec.id.as_str())?)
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

/// What the project's configuration of the tool sets in `dir` itself, one above it left out: what that one says of files
/// is not said of this directory (06.176). `None`: there is none, or it does not parse.
pub fn own(spec: &Tool, root: &Path, dir: &str) -> Option<Value> {
    said(spec, root, dir).filter(|(found, _)| found.dir == dir).map(|(_, settings)| settings)
}

/// The project's configuration of the tool for `dir` (06.56), with what it sets; `None`: there is none, or it does not
/// parse.
fn said(spec: &Tool, root: &Path, dir: &str) -> Option<(FoundConfig, Value)> {
    let found = location(spec, root, dir)?;
    let doc = found.format?.parse(&root.text(&found.file)?).ok()?;
    let settings = found.within.settings()?.get(&doc).cloned()?;
    Some((found, settings))
}

/// Those of `files`, repository-relative, that a run in `dir` is given: not those the project's configuration of the
/// tool leaves out (06.177).
pub fn given(spec: &Tool, root: &Path, dir: &str, mut files: Vec<String>) -> Vec<String> {
    let excludes = spec.config.as_ref().and_then(|config| config.excludes.as_ref());
    if let Some((excludes, (found, settings))) = excludes.and_then(|e| Some((e, said(spec, root, dir)?))) {
        let left_out = |file: &str| within(&found.dir, file).is_some_and(|at| excludes.leave_out(&settings, at));
        files.retain(|file| !left_out(file));
    }
    files
}

/// The project's files the tool's templates give in place of Forge's (06.178), by the name the template says: its
/// configuration of the tool, or the nearest file of that name.
pub fn theirs(spec: &Tool, root: &Path, dir: &str) -> BTreeMap<String, PathBuf> {
    let found = |name: &str| match name {
        CONFIG => location(spec, root, dir).map(|found| found.file),
        name => upward(dir, &[name]).map(|(_, _, file)| file).find(|file| ProjectFiles::is_file(root, file)),
    };
    spec.asks_files().filter_map(|name| Some((name.clone(), root.join(found(name)?)))).collect()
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
    over_included(dialect, cfg.extends.as_ref(), root, (&file, &table), &mut Vec::new())
}

/// The settings of `file` at `table`, over those of the files it includes, a later one over an earlier.
fn over_included(
    dialect: &dyn Dialect,
    extends: Option<&Extends>,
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
    if let Some(extends) = extends {
        let at = include_at(extends, table);
        reading.push(file.to_owned());
        for path in dialect.included(&text, &at).ok()? {
            let included = join(forge_core::relpath::dir_of(file), &path)?;
            let own = Segments::default();
            override_with(&mut settings, over_included(dialect, Some(extends), root, (&included, &own), reading)?);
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

/// Where a config of the tool names the file it extends, its settings being at `table`.
fn include_at<'a>(extends: &'a Extends, table: &'a Segments) -> IncludeAt<'a> {
    IncludeAt { table, key: extends.key.as_deref(), list: ListForm::of(extends.list) }
}

/// The personal layer for `dir`, repository-relative (06.66): `.forge/personal/tools/<dir>/<file>` of `dir`'s
/// nearest config location directory, `.forge/personal/tools/<file>` at the root.
pub fn personal_layer_path(spec: &Tool, root: &Path, dir: &str) -> Option<String> {
    let file = spec.config.as_ref()?.layer_file(spec.id.as_str())?;
    let at = location(spec, root, dir).map(|f| f.dir).unwrap_or_default();
    join(&join(PERSONAL_LAYERS, &at)?, &file)
}

/// The personal layer that applies to an invocation in `dir`, when the file exists (06.45).
pub fn personal_layer(spec: &Tool, root: &Path, dir: &str) -> Option<PathBuf> {
    let rel = personal_layer_path(spec, root, dir)?;
    let path = root.join(rel);
    path.is_file().then_some(path)
}

/// `target` (repository-relative) as the config file `from` (repository-relative) names it: relative to its
/// directory, `./` before it at the root (06.63 matches a path written without it too).
fn relative(from: &str, target: &str) -> String {
    match from.matches('/').count() {
        0 => format!("./{target}"),
        depth => format!("{}{target}", "../".repeat(depth)),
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
    /// The tool's file says no place for a code (no entry of `config.codes` is about it, 06.145).
    #[error("{tool}: the tool file says no place to switch {code} on")]
    NoCodePlace {
        /// The tool.
        tool: ToolId,
        /// The code.
        code: String,
    },
    /// A code has options, and the tool file says no place for them (no `options_at` in the `config.codes` entry placing it, 06.146).
    #[error("{tool}: the tool file says no place for {code}'s options")]
    NoOptionsPlace {
        /// The tool.
        tool: ToolId,
        /// The code.
        code: String,
    },
    /// A place goes through a value that is neither a map nor a list (06.145).
    #[error("{tool}: {path} goes through a value that holds no keys")]
    Unplaceable {
        /// The tool.
        tool: ToolId,
        /// The place.
        path: Segments,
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

/// Puts what `place` holds in `doc`: a value at its key path, or the code added once to the list there. Maps are created
/// on the way, lists for index names; an index under a scalar makes it a list with the scalar first (a level becomes
/// `[<level>, …]`). `None` when the path goes through a value that holds no keys.
fn put(doc: &mut Value, path: &Segments, value: Value, adds: bool) -> Option<()> {
    let mut at = doc;
    for p in path.segments() {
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
    if !adds {
        *at = value;
        return Some(());
    }
    if !at.is_array() {
        *at = Value::Array(Vec::new());
    }
    let Value::Array(a) = at else { return None };
    if !a.contains(&value) {
        a.push(value);
    }
    Some(())
}

/// Where a code goes in a config (06.145), its key paths relative to the tool's settings.
struct CodePlace {
    /// Its key, or the list it is added to (`adds`).
    path: Segments,
    adds: bool,
    /// What is written there: the first level of `config.on_when`, or the code itself in a list.
    value: Value,
    /// Where its options go (06.146).
    options: Option<Segments>,
}

/// Where `code` goes (06.145): the first place of the first entry of `config.codes` that is about it.
fn code_place(spec: &Tool, code: &str) -> Result<CodePlace, RenderError> {
    let place = || {
        let cfg = spec.config.as_ref()?;
        let (at, parts) = cfg.codes.iter().find_map(|at| Some((at, at.parts(code)?)))?;
        let on = at.on_at.first()?;
        let value = if on.adds { Value::String(code.to_owned()) } else { cfg.on_when.first()?.clone() };
        let options = at.options_at.as_ref().map(|o| o.of(code, &parts));
        Some(CodePlace { path: on.of(code, &parts), adds: on.adds, value, options })
    };
    place().ok_or_else(|| RenderError::NoCodePlace { tool: spec.id.clone(), code: code.to_owned() })
}

/// The tool's `config` and its dialect; a tool without either renders nothing.
fn dialect_of(spec: &Tool) -> Result<(&Config, &'static dyn Dialect), RenderError> {
    let cfg = spec.config.as_ref().ok_or_else(|| RenderError::NoDialect(spec.id.clone()))?;
    let kind = cfg.dialect().ok_or_else(|| RenderError::NoDialect(spec.id.clone()))?;
    Ok((cfg, dialect(kind)))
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

/// The content of Forge's layer of the tool ([`own_layer`], 06.59): what its file `starts_with`, then each entry's codes
/// switched on at a blocking level, then its settings merged in; in a format whose settings can hold for some files,
/// each for the files of its rule's scope. Everything is relative to the tool's settings: the key of a shared file
/// (`tool.ruff`) is not repeated in Forge's own.
pub fn render_layer(spec: &Tool, entries: &[LayerEntry]) -> Result<String, RenderError> {
    let (cfg, dialect) = dialect_of(spec)?;
    let base = Value::Object(cfg.starts_with.clone());
    let mut parts: Vec<(LayerFiles, Value)> = Vec::new();
    let unplaceable = |path: &Segments| RenderError::Unplaceable { tool: spec.id.clone(), path: path.clone() };
    for e in entries {
        let files = if dialect.by_files() { e.files.clone() } else { LayerFiles::default() };
        let at = parts.iter().position(|(f, _)| *f == files).unwrap_or_else(|| {
            parts.push((files, if parts.is_empty() { base.clone() } else { Value::Object(Map::new()) }));
            parts.len() - 1
        });
        let doc = &mut parts[at].1;
        for code in &e.codes {
            let CodePlace { path, adds, value, options: options_at } = code_place(spec, code)?;
            put(doc, &path, value, adds).ok_or_else(|| unplaceable(&path))?;
            if let Some((_, options)) = e.options.iter().find(|(c, _)| c == code) {
                let path = options_at
                    .as_ref()
                    .ok_or_else(|| RenderError::NoOptionsPlace { tool: spec.id.clone(), code: code.clone() })?;
                put(doc, path, options.clone(), false).ok_or_else(|| unplaceable(path))?;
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
    extends: &Extends,
    root: &Path,
    dirs: &[String],
    read: &dyn Fn(&str) -> Option<String>,
) -> Result<Vec<ConfigWrite>, RenderError> {
    let (cfg, dialect) = dialect_of(spec)?;
    let Some(layer) = own_layer(spec) else { return Ok(Vec::new()) };
    let writes = targets(cfg, spec, root, dirs).into_iter().map(|(file, within)| {
        let path = relative(&file, &layer);
        let table = within.table();
        let at = include_at(extends, &table);
        let edit = match read(&file) {
            Some(t) => dialect.include(&t, &at, &path),
            None => IncludeEdit::Created(dialect.create(&at, &path)),
        };
        let key = table.join(&Segments::new(extends.key.clone()));
        ConfigWrite { file, keys: vec![(key, Value::String(path))], edit }
    });
    Ok(writes.collect())
}

/// Each of `codes` as a key of a config whose settings are at `table`, with its level (06.145).
fn code_keys(spec: &Tool, table: &Segments, codes: &BTreeSet<&str>) -> Result<Vec<(Segments, Value)>, RenderError> {
    let key = |code: &&str| code_place(spec, code).map(|place| (table.join(&place.path), place.value));
    codes.iter().map(key).collect()
}

/// `text` with each of `keys` set.
fn with_keys(dialect: &dyn Dialect, text: &str, keys: &[(Segments, Value)]) -> Result<String, DialectError> {
    let mut tables: BTreeMap<Segments, Vec<(String, Value)>> = BTreeMap::new();
    for (path, value) in keys {
        if let Some((name, table)) = path.split_last() {
            tables.entry(table).or_default().push((name.to_owned(), value.clone()));
        }
    }
    tables.iter().try_fold(text.to_owned(), |text, (table, keys)| dialect.set(&text, table, keys))
}

/// Owned keys (06.64), for a tool whose config extends no file: each code at its place in the project's config location
/// for each directory.
pub fn owned_key_edits(
    spec: &Tool,
    root: &Path,
    dirs: &[String],
    codes: &BTreeSet<&str>,
    read: &dyn Fn(&str) -> Option<String>,
) -> Result<Vec<ConfigWrite>, RenderError> {
    let (cfg, dialect) = dialect_of(spec)?;
    let mut out = Vec::new();
    for (file, within) in targets(cfg, spec, root, dirs) {
        let keys = code_keys(spec, &within.table(), codes)?;
        let edit = match read(&file) {
            Some(text) => match with_keys(dialect, &text, &keys) {
                Ok(t) if t == text => IncludeEdit::AlreadyIncluded,
                Ok(t) => IncludeEdit::Edited(t),
                Err(e) => IncludeEdit::Manual(e.to_string()),
            },
            None => IncludeEdit::Created(with_keys(dialect, "", &keys)?),
        };
        out.push(ConfigWrite { file, keys, edit });
    }
    Ok(out)
}

/// The personal layer's path and content (06.67): the person's entries over the project's config at that location, which
/// it extends (a path relative to the layer), or a copy of it with the person's codes switched on for a tool whose
/// config extends no file. Without a project location, Forge's layer stands for the project's config (06.61).
pub fn render_personal_layer(
    spec: &Tool,
    root: &Path,
    dir: &str,
    entries: &[LayerEntry],
    read: &dyn Fn(&str) -> Option<String>,
) -> Result<(String, String), RenderError> {
    let (cfg, dialect) = dialect_of(spec)?;
    let no_dialect = || RenderError::NoDialect(spec.id.clone());
    let layer = personal_layer_path(spec, root, dir).ok_or_else(no_dialect)?;
    let (under, table) = match location(spec, root, dir) {
        Some(found) => (found.file, found.within.table()),
        None => (own_layer(spec).ok_or_else(no_dialect)?, Segments::default()),
    };
    let Some(extends) = &cfg.extends else {
        let codes = entries.iter().flat_map(|e| &e.codes).map(String::as_str).collect();
        let copied = read(&under).unwrap_or_default();
        return Ok((layer, with_keys(dialect, &copied, &code_keys(spec, &table, &codes)?)?));
    };
    let body = render_layer(spec, entries)?;
    let path = relative(&layer, &under);
    match dialect.over(&body, &include_at(extends, &Segments::default()), &path) {
        IncludeEdit::Edited(text) | IncludeEdit::Created(text) => Ok((layer, text)),
        IncludeEdit::AlreadyIncluded => Ok((layer, body)),
        IncludeEdit::Manual(why) => Err(RenderError::Dialect(DialectError::Manual(why))),
    }
}

/// The keys of the project's config that replace what Forge's layer sets (06.65), each with the apply line
/// `<file>: <key> replaces the settings of <Forge's layer>, which it includes, …`.
pub fn replaced_keys(spec: &Tool, found: &FoundConfig, text: &str) -> Vec<String> {
    let (Ok((cfg, dialect)), Some(layer)) = (dialect_of(spec), own_layer(spec)) else {
        return Vec::new();
    };
    let Ok(doc) = dialect.read(text) else {
        return Vec::new();
    };
    let table = found.within.table();
    let Some(settings) = table.get(&doc) else {
        return Vec::new();
    };
    let hiding = cfg.codes.iter().filter_map(|at| Some((at, at.on_at.first()?.fixed())));
    let hiding = hiding.flat_map(|(at, instead)| at.hidden_by().map(move |key| (key, instead.clone())));
    hiding
        .filter(|(key, _)| key.get(settings).is_some())
        .map(|(key, instead)| {
            format!(
                "{}: {} replaces the settings of {layer}, which it includes, so the project's rules are not enforced: make it {}",
                found.file,
                table.join(&key),
                table.join(&instead)
            )
        })
        .collect()
}
