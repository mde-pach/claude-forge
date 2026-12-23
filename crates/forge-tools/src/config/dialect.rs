//! Config dialects (spec 06 "Dialect"): how Forge reads and edits one config format by its syntax tree, never by
//! searching the text. One implementation per format; detecting an include, following includes, writing one and
//! taking it out again are the same dialect's operations (06.63, 10.61).

use ast_grep_core::AstGrep;
use ast_grep_core::tree_sitter::{LanguageExt, StrDoc};
use ast_grep_language::SupportLang;
use forge_core::keypath::Segments;
use forge_packs::model::tool_config::DialectKind;
use serde_json::{Map, Value};
use toml_edit::{Array, DocumentMut, Item, Table, TableLike};

use super::{holds, same_path};
use forge_core::json_edit::JsonDoc;

/// A config format's implementation.
pub trait HasDialect {
    /// Its implementation.
    fn dialect(self) -> &'static dyn Dialect;
}

impl HasDialect for DialectKind {
    fn dialect(self) -> &'static dyn Dialect {
        match self {
            DialectKind::Toml => &TomlDialect,
            DialectKind::Json => &JsonDialect,
            DialectKind::Yaml => &YamlDialect,
            DialectKind::EslintFlat => &EslintFlatDialect,
        }
    }
}

/// Whether an include key holds one path or a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListForm {
    /// One path.
    Single,
    /// A list of paths (`list: true`).
    List,
}

impl ListForm {
    /// The form an include's `list` flag says.
    pub fn of(list: bool) -> ListForm {
        if list { ListForm::List } else { ListForm::Single }
    }
}

/// A dialect could not read or edit a text.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DialectError {
    /// The text does not parse.
    #[error("it does not parse: {0}")]
    Parse(String),
    /// Forge cannot edit it structurally (a computed value, an unexpected shape); the reason says what to do.
    #[error("{0}")]
    Manual(String),
    /// A value has no form in this format (a null in TOML).
    #[error("cannot write {0} in this format")]
    Unwritable(String),
}

/// Where an include goes: a table of a shared file (TOML), the key that includes, one path or a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IncludeAt<'a> {
    /// The key path of the table holding the tool's settings in a shared file (empty: the document).
    pub table: &'a Segments,
    /// The including key; `None` for a module import.
    pub key: Option<&'a str>,
    /// One path or a list.
    pub list: ListForm,
}

/// What a dialect did for one config location (06.62).
/// Its status word (06.62) is its kebab-case name.
#[derive(Debug, Clone, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "kebab-case")]
pub enum IncludeEdit {
    /// The config already includes it.
    AlreadyIncluded,
    /// The config's new text.
    Edited(String),
    /// A new file's text.
    Created(String),
    /// Forge cannot edit it structurally: the line to add, and why (a `config` note).
    Manual(String),
}

/// What taking an include (or an owned key) out of a document gives (10.61).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Removal {
    /// The new text: as it was before the dialect added the include, wherever its edit can be undone exactly.
    Text(String),
    /// The document holds nothing else and Forge created it: delete it.
    Delete,
    /// It is not there (or holds another value): nothing to take out.
    Absent,
    /// Forge cannot take it out structurally: what to do by hand.
    Manual(String),
}

/// One config format, read and edited structurally.
pub trait Dialect: Sync {
    /// The document as JSON.
    fn read(&self, text: &str) -> Result<Value, DialectError>;
    /// The value at a key path (`None` when absent, or the text does not read).
    fn get(&self, text: &str, key: &Segments) -> Option<Value> {
        let doc = self.read(text).ok()?;
        key.get(&doc).cloned()
    }
    /// A fresh document holding `value` (Forge's layer, a personal layer).
    fn write(&self, value: &Value) -> Result<String, DialectError>;
    /// The paths the document includes at `at`: the include key's path or paths.
    fn included(&self, text: &str, at: &IncludeAt<'_>) -> Result<Vec<String>, DialectError> {
        let doc = self.read(text)?;
        let Some(key) = at.key else {
            return Ok(Vec::new());
        };
        Ok(paths_of(at.table.get(&doc).and_then(|t| t.get(key))))
    }
    /// The document made to include `path` at `at`.
    fn include(&self, text: &str, at: &IncludeAt<'_>, path: &str) -> IncludeEdit;
    /// A new document holding only the include.
    fn create(&self, at: &IncludeAt<'_>, path: &str) -> String {
        let Some(key) = at.key else {
            return String::new();
        };
        let mut m = Map::new();
        m.insert(key.to_owned(), include_value(at, path));
        self.write(&Value::Object(m)).unwrap_or_default()
    }
    /// A layer's document made to stand over the config at `path` (the personal layer, 06.67).
    fn over(&self, layer: &str, at: &IncludeAt<'_>, path: &str) -> IncludeEdit {
        self.include(layer, at, path)
    }
    /// The document with `keys` set under `table` (owned keys, 06.64); the rest left untouched.
    fn set(&self, text: &str, table: &Segments, keys: &[(String, Value)]) -> Result<String, DialectError>;
    /// The document with what Forge added at `key` taken out (10.61): the include path `value` (from the key's
    /// list, or the key itself), or the owned key holding `value`. `created`: Forge created the document, which goes
    /// when left holding nothing. Where the dialect's own `include` reproduces the text from an earlier one, that
    /// earlier text is the answer, so the file is back byte for byte.
    fn remove_include(&self, text: &str, key: &Segments, value: &Value, created: bool) -> Removal;
}

fn manual_removal(key: &Segments, value: &Value) -> Removal {
    Removal::Manual(format!("take {key} = {value} out"))
}

/// What an include removal works on: the document, and the key and value taken out of it.
struct Taking<'a> {
    text: &'a str,
    key: &'a Segments,
    value: &'a Value,
}

/// For an include path: the removal's text, or the first of `candidates` (then that text) that the dialect's
/// include turns into the document exactly, so the text before the include was added comes back (an include that
/// made a string a list is undone). Owned keys have no reshaping.
fn finish(
    dialect: &dyn Dialect,
    t: &Taking<'_>,
    out: Removal,
    candidates: impl FnOnce(&str) -> Vec<String>,
) -> Removal {
    let (Removal::Text(removed), Value::String(path)) = (&out, t.value) else {
        return out;
    };
    let (last, table) = match t.key.split_last() {
        Some((last, table)) => (Some(last), table),
        None => (None, Segments::default()),
    };
    let reproduces = |candidate: &str| {
        [ListForm::Single, ListForm::List].into_iter().any(|list| {
            let at = IncludeAt { table: &table, key: last, list };
            dialect.include(candidate, &at, path) == IncludeEdit::Edited(t.text.to_owned())
        })
    };
    let before = candidates(removed).into_iter().find(|c| reproduces(c));
    Removal::Text(before.unwrap_or_else(|| removed.clone()))
}

fn include_value(at: &IncludeAt<'_>, path: &str) -> Value {
    match at.list {
        ListForm::List => Value::Array(vec![Value::String(path.to_owned())]),
        ListForm::Single => Value::String(path.to_owned()),
    }
}

fn paths_of(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::String(s)) => vec![s.clone()],
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect(),
        _ => Vec::new(),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// TOML

/// TOML, edited with `toml_edit` so comments and layout stay.
#[derive(Debug, Clone, Copy)]
pub struct TomlDialect;

/// A JSON value as a TOML value (`null` has none).
fn to_toml(v: &Value) -> Result<toml_edit::Value, DialectError> {
    forge_core::toml_doc::value_of(v).ok_or_else(|| DialectError::Unwritable(format!("{v} has no TOML form")))
}

fn fill_table(t: &mut Table, m: &Map<String, Value>) -> Result<(), DialectError> {
    for (k, v) in m {
        match v {
            Value::Object(inner) if !inner.is_empty() => {
                let mut sub = Table::new();
                fill_table(&mut sub, inner)?;
                t.insert(k, Item::Table(sub));
            }
            other => {
                t.insert(k, Item::Value(to_toml(other)?));
            }
        }
    }
    Ok(())
}

fn table_mut<'d>(doc: &'d mut DocumentMut, path: &Segments) -> Result<&'d mut dyn TableLike, DialectError> {
    forge_core::toml_doc::table_mut(doc.as_table_mut(), path)
        .ok_or_else(|| DialectError::Manual(format!("{path} is not a table; Forge does not rewrite it")))
}

impl Dialect for TomlDialect {
    fn read(&self, text: &str) -> Result<Value, DialectError> {
        forge_core::toml_doc::parse(text).map_err(|e| DialectError::Parse(e.to_string()))
    }

    fn write(&self, value: &Value) -> Result<String, DialectError> {
        let mut doc = DocumentMut::new();
        if let Value::Object(m) = value {
            fill_table(doc.as_table_mut(), m)?;
        }
        Ok(doc.to_string())
    }

    fn include(&self, text: &str, at: &IncludeAt<'_>, path: &str) -> IncludeEdit {
        let Some(key) = at.key else {
            return IncludeEdit::Manual(format!("include {path} (the tool file names no including key)"));
        };
        let mut doc = match text.parse::<DocumentMut>() {
            Ok(d) => d,
            Err(e) => {
                return IncludeEdit::Manual(format!("set {key} = \"{path}\" (the file does not parse: {e})"));
            }
        };
        let table = match table_mut(&mut doc, at.table) {
            Ok(t) => t,
            Err(e) => return IncludeEdit::Manual(e.to_string()),
        };
        match table.get_mut(key) {
            None => {
                let v = match at.list {
                    ListForm::List => {
                        let mut a = Array::new();
                        a.push(path);
                        toml_edit::Value::Array(a)
                    }
                    ListForm::Single => path.into(),
                };
                table.insert(key, Item::Value(v));
            }
            Some(item) => match item.as_value_mut() {
                Some(toml_edit::Value::String(s)) if same_path(s.value(), path) => {
                    return IncludeEdit::AlreadyIncluded;
                }
                Some(toml_edit::Value::Array(a)) => {
                    if a.iter().any(|x| x.as_str().is_some_and(|s| same_path(s, path))) {
                        return IncludeEdit::AlreadyIncluded;
                    }
                    a.push(path);
                }
                Some(toml_edit::Value::String(s)) if at.list == ListForm::List => {
                    let old = s.value().clone();
                    let mut a = Array::new();
                    a.push(old);
                    a.push(path);
                    *item = Item::Value(toml_edit::Value::Array(a));
                }
                Some(other) => {
                    return IncludeEdit::Manual(format!(
                        "{key} = {} (Forge's settings need {key} = \"{path}\"; the tool reads one)",
                        other.to_string().trim()
                    ));
                }
                None => {
                    return IncludeEdit::Manual(format!("{key} is a table; Forge's settings need {key} = \"{path}\""));
                }
            },
        }
        IncludeEdit::Edited(doc.to_string())
    }

    fn set(&self, text: &str, table: &Segments, keys: &[(String, Value)]) -> Result<String, DialectError> {
        let mut doc = text.parse::<DocumentMut>().map_err(|e| DialectError::Parse(e.to_string()))?;
        let t = table_mut(&mut doc, table)?;
        for (k, v) in keys {
            let new = to_toml(v)?;
            let same =
                t.get(k).and_then(Item::as_value).is_some_and(|old| old.to_string().trim() == new.to_string().trim());
            if !same {
                t.insert(k, Item::Value(new));
            }
        }
        Ok(doc.to_string())
    }

    fn remove_include(&self, text: &str, key: &Segments, value: &Value, created: bool) -> Removal {
        let Ok(mut doc) = text.parse::<DocumentMut>() else {
            return manual_removal(key, value);
        };
        if !holds(self.get(text, key).as_ref(), value) || !toml_remove(doc.as_table_mut(), key.segments(), value) {
            return Removal::Absent;
        }
        let out = doc.to_string();
        let out = if created && out.trim().is_empty() { Removal::Delete } else { Removal::Text(out) };
        finish(self, &Taking { text, key, value }, out, |removed| toml_collapse(removed, key).into_iter().collect())
    }
}

// ---------------------------------------------------------------------------------------------------------------
// JSON (with comments)

/// JSON with comments: edits are made at the byte spans of the positional parse, so comments and layout stay.
#[derive(Debug, Clone, Copy)]
pub struct JsonDialect;

fn json_text(v: &Value) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

impl Dialect for JsonDialect {
    fn read(&self, text: &str) -> Result<Value, DialectError> {
        forge_core::jsonc::parse(text).map_err(|e| DialectError::Parse(e.to_string()))
    }

    fn write(&self, value: &Value) -> Result<String, DialectError> {
        serde_json::to_string_pretty(value).map(|s| s + "\n").map_err(|e| DialectError::Unwritable(e.to_string()))
    }

    fn include(&self, text: &str, at: &IncludeAt<'_>, path: &str) -> IncludeEdit {
        let Some(key) = at.key else {
            return IncludeEdit::Manual(format!("include {path} (the tool file names no including key)"));
        };
        let mut doc = match JsonDoc::parse(Some(text)) {
            Ok(d) => d,
            Err(e) => return IncludeEdit::Manual(format!("add \"{path}\" to \"{key}\" ({e})")),
        };
        let segs = at.table.child(key);
        let edited = match doc.get(&segs) {
            None => doc.set_absent(&segs, &include_value(at, path)),
            Some(Value::Array(items)) => {
                if items.iter().any(|i| i.as_str().is_some_and(|s| same_path(s, path))) {
                    return IncludeEdit::AlreadyIncluded;
                }
                doc.append(&segs, &Value::String(path.to_owned()))
            }
            Some(Value::String(s)) if same_path(&s, path) => return IncludeEdit::AlreadyIncluded,
            Some(Value::String(s)) if at.list == ListForm::List => {
                doc.set(&segs, &Value::Array(vec![Value::String(s), Value::String(path.to_owned())]))
            }
            Some(other) => {
                return IncludeEdit::Manual(format!(
                    "\"{key}\": {} (Forge's settings need \"{path}\" there)",
                    json_text(&other)
                ));
            }
        };
        match edited {
            Ok(()) => IncludeEdit::Edited(doc.text().to_owned()),
            Err(e) => IncludeEdit::Manual(format!("add \"{path}\" to \"{key}\" ({e})")),
        }
    }

    fn set(&self, text: &str, table: &Segments, keys: &[(String, Value)]) -> Result<String, DialectError> {
        let mut doc = JsonDoc::parse(Some(text)).map_err(|e| DialectError::Parse(e.to_string()))?;
        for (k, v) in keys {
            doc.set(&table.child(k), v).map_err(|e| DialectError::Manual(e.to_string()))?;
        }
        Ok(doc.text().to_owned())
    }

    fn remove_include(&self, text: &str, key: &Segments, value: &Value, created: bool) -> Removal {
        let Ok(mut doc) = JsonDoc::parse(Some(text)) else {
            return manual_removal(key, value);
        };
        let found = doc.get(key);
        if !holds(found.as_ref(), value) {
            return Removal::Absent;
        }
        let removed = match (&found, value) {
            (Some(Value::Array(items)), Value::String(path)) => {
                match items.iter().find(|i| i.as_str().is_some_and(|s| same_path(s, path))).cloned() {
                    Some(item) => doc.remove_item(key, &item),
                    None => Ok(false),
                }
            }
            (Some(f), _) => doc.remove_value(key, &f.clone()),
            (None, _) => Ok(false),
        };
        let out = match removed {
            Ok(true) if created && doc.is_empty() => Removal::Delete,
            Ok(true) => Removal::Text(doc.text().to_owned()),
            Ok(false) => Removal::Absent,
            Err(_) => return manual_removal(key, value),
        };
        finish(self, &Taking { text, key, value }, out, |removed| {
            JsonDoc::parse(Some(removed))
                .ok()
                .and_then(|mut d| d.collapse(key).then(|| d.text().to_owned()))
                .into_iter()
                .collect()
        })
    }
}

// ---------------------------------------------------------------------------------------------------------------
// YAML

/// YAML: read strictly; written as JSON, which is YAML.
#[derive(Debug, Clone, Copy)]
pub struct YamlDialect;

impl Dialect for YamlDialect {
    fn read(&self, text: &str) -> Result<Value, DialectError> {
        forge_core::yaml::parse_strict(text).map_err(|e| DialectError::Parse(e.to_string()))
    }

    fn write(&self, value: &Value) -> Result<String, DialectError> {
        JsonDialect.write(value)
    }

    fn include(&self, text: &str, at: &IncludeAt<'_>, path: &str) -> IncludeEdit {
        let Some(key) = at.key else {
            return IncludeEdit::Manual(format!("include {path} (the tool file names no including key)"));
        };
        let doc = match self.read(text) {
            Ok(d) => d,
            Err(e) => return IncludeEdit::Manual(format!("{key}: {path} ({e})")),
        };
        if paths_of(at.table.get(&doc).and_then(|t| t.get(key))).iter().any(|p| same_path(p, path)) {
            return IncludeEdit::AlreadyIncluded;
        }
        // Only a top-level key of a block mapping that lacks it is added (appended); anything else is the person's.
        let block_root = doc.is_object() && !text.trim_start().starts_with('{');
        if !at.table.is_empty() || !block_root || doc.get(key).is_some() {
            return IncludeEdit::Manual(format!("{key}: {}", json_text(&include_value(at, path))));
        }
        let sep = if text.is_empty() || text.ends_with('\n') { "" } else { "\n" };
        IncludeEdit::Edited(format!("{text}{sep}{key}: {}\n", json_text(&include_value(at, path))))
    }

    fn create(&self, at: &IncludeAt<'_>, path: &str) -> String {
        at.key.map(|k| format!("{k}: {}\n", json_text(&include_value(at, path)))).unwrap_or_default()
    }

    fn set(&self, _: &str, table: &Segments, _: &[(String, Value)]) -> Result<String, DialectError> {
        Err(DialectError::Manual(format!("set the codes under {table} by hand")))
    }

    /// The dialect adds a top-level `key: <path>` line (or creates a file holding only it): that line goes.
    fn remove_include(&self, text: &str, key: &Segments, value: &Value, created: bool) -> Removal {
        let found = self.get(text, key);
        if !holds(found.as_ref(), value) {
            return Removal::Absent;
        }
        let ([name], Some(found), Value::String(path)) = (key.segments(), &found, value) else {
            return manual_removal(key, value);
        };
        for list in [ListForm::Single, ListForm::List] {
            let at = IncludeAt { table: &Segments::default(), key: Some(name), list };
            if created && text == self.create(&at, path) {
                return Removal::Delete;
            }
        }
        let line = format!("{name}: {}", json_text(found));
        let lines: Vec<&str> = text.lines().collect();
        let Some(i) = lines.iter().position(|l| *l == line) else {
            return manual_removal(key, value);
        };
        let mut kept = lines.clone();
        kept.remove(i);
        let mut out = kept.join("\n");
        if !out.is_empty() && text.ends_with('\n') {
            out.push('\n');
        }
        // a text that lacked its last line break keeps the one the include added: both read the same to the dialect
        Removal::Text(out)
    }
}

// ---------------------------------------------------------------------------------------------------------------
// ESLint flat config

/// ESLint's flat config, an ES module exporting a config array: Forge's file is imported, and its `forge` called
/// with the exported config.
#[derive(Debug, Clone, Copy)]
pub struct EslintFlatDialect;

/// What a layer's module holds after its settings. ESLint refuses a config that states a rule for a file whose
/// config lacks the rule's plugin, so a plugin's rules are stated beside each entry giving the plugin, for that
/// entry's files; ESLint's own rules are stated for every file.
const ESLINT_LAYER: &str = r#"
// The config with these settings last: a plugin's rules only where an entry of the config gives the plugin.
export const forge = (config) => {
  const entries = [config].flat(Infinity);
  const rules = (stated) => Object.fromEntries(Object.entries(settings.rules ?? {}).filter(([code]) => stated(code)));
  const has = ([name, plugin], code) => code.startsWith(`${name}/`) && code.slice(name.length + 1) in (plugin.rules ?? {});
  const given = entries
    .filter((entry) => entry?.plugins)
    .map(({ plugins, files, ignores, basePath }) => ({
      ...(basePath && { basePath }),
      ...(files && { files }),
      ...(ignores && { ignores }),
      rules: rules((code) => Object.entries(plugins).some((plugin) => has(plugin, code))),
    }));
  return [...entries, { ...settings, rules: rules((code) => !code.includes("/")) }, ...given];
};
"#;

/// What a layer's module exports when it stands over no config.
const ESLINT_ALONE: &str = "\nexport default forge([]);\n";

/// The module's syntax tree: TypeScript's grammar reads JavaScript too.
fn module(text: &str) -> AstGrep<StrDoc<SupportLang>> {
    SupportLang::TypeScript.ast_grep(text)
}

/// The place of the config the module exports: the value of `export default` or `module.exports =`.
fn exported(text: &str) -> Option<std::ops::Range<usize>> {
    let root = module(text);
    root.root().dfs().find_map(|n| match &*n.kind() {
        "export_statement" => Some(n.field("value")?.range()),
        "assignment_expression" if n.field("left").is_some_and(|l| l.text() == "module.exports") => {
            Some(n.field("right")?.range())
        }
        _ => None,
    })
}

/// The places of the module's imports and `require` calls, each with the path it names, in order.
fn imports(text: &str) -> Vec<(std::ops::Range<usize>, String)> {
    let root = module(text);
    root.root()
        .dfs()
        .filter_map(|n| {
            let path = match &*n.kind() {
                "import_statement" => n.field("source"),
                "call_expression" if n.field("function").is_some_and(|f| f.text() == "require") => {
                    n.field("arguments")?.children().find(|c| c.kind() == "string")
                }
                _ => None,
            }?;
            Some((n.range(), path.text().trim_matches(['"', '\'', '`']).to_owned()))
        })
        .collect()
}

/// The end of the line holding the offset `at`, its line break left out.
fn line_end(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |n| at + n)
}

impl Dialect for EslintFlatDialect {
    fn read(&self, _: &str) -> Result<Value, DialectError> {
        Err(DialectError::Manual("a JavaScript module's config is computed; Forge asks the tool for it".to_owned()))
    }

    fn write(&self, value: &Value) -> Result<String, DialectError> {
        let settings = serde_json::to_string_pretty(value).map_err(|e| DialectError::Unwritable(e.to_string()))?;
        Ok(format!("const settings = {settings};\n{ESLINT_LAYER}{ESLINT_ALONE}"))
    }

    fn included(&self, text: &str, _: &IncludeAt<'_>) -> Result<Vec<String>, DialectError> {
        Ok(imports(text).into_iter().map(|(_, path)| path).collect())
    }

    fn include(&self, text: &str, _: &IncludeAt<'_>, path: &str) -> IncludeEdit {
        let imports = imports(text);
        if imports.iter().any(|(_, p)| same_path(p, path)) {
            return IncludeEdit::AlreadyIncluded;
        }
        let Some(config) = exported(text) else {
            return IncludeEdit::Manual(format!(
                "import {{ forge }} from \"{path}\"; and export forge(<the config>) (Forge finds no exported config to edit)"
            ));
        };
        let head = &text[..config.start];
        let import = if head.trim_end().ends_with('=') {
            format!("const {{ forge }} = require(\"{path}\");")
        } else {
            format!("import {{ forge }} from \"{path}\";")
        };
        let head = match imports.iter().rfind(|(at, _)| at.end <= config.start) {
            Some((at, _)) => {
                let (before, after) = head.split_at(line_end(head, at.end));
                format!("{before}\n{import}{after}")
            }
            None => format!("{import}\n\n{head}"),
        };
        IncludeEdit::Edited(format!("{head}forge({}){}", &text[config.clone()], &text[config.end..]))
    }

    fn create(&self, _: &IncludeAt<'_>, path: &str) -> String {
        format!("import {{ forge }} from \"{path}\";\n\nexport default forge([]);\n")
    }

    fn over(&self, layer: &str, _: &IncludeAt<'_>, path: &str) -> IncludeEdit {
        let own = layer.strip_suffix(ESLINT_ALONE).unwrap_or(layer);
        IncludeEdit::Edited(format!("import config from \"{path}\";\n\n{own}\nexport default forge(config);\n"))
    }

    fn set(&self, _: &str, table: &Segments, _: &[(String, Value)]) -> Result<String, DialectError> {
        Err(DialectError::Manual(format!("set the codes under {table} in the exported config")))
    }

    fn get(&self, text: &str, _: &Segments) -> Option<Value> {
        let paths: Vec<Value> = imports(text).into_iter().map(|(_, p)| Value::String(p)).collect();
        (!paths.is_empty()).then_some(Value::Array(paths))
    }

    /// The line of the import goes, with the blank line after it when it is the module's first, and the config is
    /// exported without the call of `forge`; a module Forge created holding only them goes whole.
    fn remove_include(&self, text: &str, key: &Segments, value: &Value, created: bool) -> Removal {
        let Some(path) = value.as_str() else {
            return Removal::Absent;
        };
        let Some((import, _)) = imports(text).into_iter().find(|(_, p)| same_path(p, path)) else {
            return Removal::Absent;
        };
        let at = IncludeAt { table: &Segments::default(), key: None, list: ListForm::Single };
        if created && text == self.create(&at, path) {
            return Removal::Delete;
        }
        let Some(call) = exported(text) else {
            return manual_removal(key, value);
        };
        let config = text[call.clone()].strip_prefix("forge(").and_then(|c| c.strip_suffix(')'));
        let Some(config) = config.filter(|_| import.end <= call.start) else {
            return manual_removal(key, value);
        };
        let line = text[..import.start].rfind('\n');
        let after = &text[line_end(text, import.end)..call.start];
        let head = match line {
            Some(n) => format!("{}{after}", &text[..n]),
            None => {
                let after = after.strip_prefix('\n').unwrap_or(after);
                after.strip_prefix('\n').unwrap_or(after).to_owned()
            }
        };
        Removal::Text(format!("{head}{config}{}", &text[call.end..]))
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Taking out what an include added

/// The TOML text with the one-string list at `key` made that string.
fn toml_collapse(text: &str, key: &Segments) -> Option<String> {
    let mut doc = text.parse::<DocumentMut>().ok()?;
    let (last, table) = key.split_last()?;
    let item = forge_core::toml_doc::table_mut(doc.as_table_mut(), &table)?.get_mut(last)?;
    let arr = item.as_array()?;
    let only = match arr.iter().collect::<Vec<_>>().as_slice() {
        [one] => one.as_str()?.to_owned(),
        _ => return None,
    };
    let decor = arr.decor().clone();
    let mut v = toml_edit::Value::from(only);
    *v.decor_mut() = decor;
    *item = Item::Value(v);
    Some(doc.to_string())
}

/// Removes the key (or the include path from its list) and the tables it leaves empty; whether it was there.
fn toml_remove(t: &mut dyn TableLike, segs: &[String], value: &Value) -> bool {
    match segs {
        [] => false,
        [last] => {
            let Some(item) = t.get_mut(last) else {
                return false;
            };
            match (item.as_array_mut(), value) {
                (Some(arr), Value::String(path)) => {
                    arr.retain(|v| !v.as_str().is_some_and(|s| same_path(s, path)));
                    if arr.is_empty() {
                        t.remove(last);
                    }
                }
                _ => {
                    t.remove(last);
                }
            }
            true
        }
        [head, rest @ ..] => {
            let Some(child) = t.get_mut(head).and_then(Item::as_table_like_mut) else {
                return false;
            };
            let removed = toml_remove(child, rest, value);
            let empty = child.is_empty();
            if removed && empty {
                t.remove(head);
            } else if removed && let Some(Item::Table(table)) = t.get_mut(head) {
                // A table left holding only tables is written as its tables alone, as it was before Forge's key.
                if table.iter().all(|(_, i)| i.is_table()) {
                    table.set_implicit(true);
                }
            }
            removed
        }
    }
}
