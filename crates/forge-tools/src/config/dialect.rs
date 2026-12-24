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

use super::{LayerFiles, holds, same_path};
use forge_core::json_edit::JsonDoc;
use forge_core::lines::{splice, with_endings_of};
use forge_core::toml_doc::{self, rendered};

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
    /// Whether a layer's settings can hold for some files only.
    fn by_files(&self) -> bool {
        false
    }
    /// A layer's document: settings, each with the files they hold for; one part, for every file, unless
    /// [`Dialect::by_files`].
    fn layer(&self, parts: &[(LayerFiles, Value)]) -> Result<String, DialectError> {
        parts.first().map_or_else(|| Ok(String::new()), |(_, settings)| self.write(settings))
    }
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
    toml_doc::value_of(v).ok_or_else(|| DialectError::Unwritable(format!("{v} has no TOML form")))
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
    toml_doc::table_mut(doc.as_table_mut(), path)
        .ok_or_else(|| DialectError::Manual(format!("{path} is not a table; Forge does not rewrite it")))
}

impl Dialect for TomlDialect {
    fn read(&self, text: &str) -> Result<Value, DialectError> {
        toml_doc::parse(text).map_err(|e| DialectError::Parse(e.to_string()))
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
                    let mut both = Array::new();
                    both.push(s.value().clone());
                    both.push(path);
                    toml_doc::set(table, key, both.into());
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
        IncludeEdit::Edited(rendered(&doc, text))
    }

    fn set(&self, text: &str, table: &Segments, keys: &[(String, Value)]) -> Result<String, DialectError> {
        let mut doc = text.parse::<DocumentMut>().map_err(|e| DialectError::Parse(e.to_string()))?;
        let t = table_mut(&mut doc, table)?;
        for (k, v) in keys {
            toml_doc::set(t, k, to_toml(v)?);
        }
        Ok(rendered(&doc, text))
    }

    fn remove_include(&self, text: &str, key: &Segments, value: &Value, created: bool) -> Removal {
        let Ok(mut doc) = text.parse::<DocumentMut>() else {
            return manual_removal(key, value);
        };
        if !holds(self.get(text, key).as_ref(), value) || !toml_remove(doc.as_table_mut(), key.segments(), value) {
            return Removal::Absent;
        }
        let out = rendered(&doc, text);
        let out = if created && out.trim().is_empty() { Removal::Delete } else { Removal::Text(out) };
        finish(self, &Taking { text, key, value }, out, |removed| toml_collapse(removed, key).into_iter().collect())
    }
}

// ---------------------------------------------------------------------------------------------------------------
// JSON (with comments)

/// JSON with comments: edits are made at the byte spans of the positional parse, so comments and layout stay.
#[derive(Debug, Clone, Copy)]
pub struct JsonDialect;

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
                return IncludeEdit::Manual(format!("\"{key}\": {} (Forge's settings need \"{path}\" there)", other));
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
        let line = format!("{key}: {}", include_value(at, path));
        // Only a top-level key of a block mapping that lacks it is added; anything else is the person's.
        let adds = at.table.is_empty() && doc.is_object() && doc.get(key).is_none();
        match adds.then(|| forge_core::yaml_edit::append(text, &[], &[&line])).flatten() {
            Some(edited) => IncludeEdit::Edited(edited),
            None => IncludeEdit::Manual(line),
        }
    }

    fn create(&self, at: &IncludeAt<'_>, path: &str) -> String {
        at.key.map(|k| format!("{k}: {}\n", include_value(at, path))).unwrap_or_default()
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
        let line = format!("{name}: {}", found);
        // a text that lacked its last line break keeps the one the include added: both read the same to the dialect
        match text.lines().position(|l| l == line) {
            Some(i) => Removal::Text(splice::<&str>(text, i..i + 1, &[])),
            None => manual_removal(key, value),
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// ESLint flat config

/// ESLint's flat config, an ES module exporting a config array: Forge's file is imported, and its `forge` called
/// with the exported config.
#[derive(Debug, Clone, Copy)]
pub struct EslintFlatDialect;

/// What a layer's module holds after its settings, a list of config objects, each for its files. ESLint refuses a
/// config that states a rule for a file whose config lacks the rule's plugin, so a plugin's rules are stated beside
/// each entry giving the plugin, for that entry's files, under the name the entry gives it; one that reads types, which
/// ends ESLint on a file without them, only where an entry gives them too. ESLint's own rules are stated for every file. What it could not state as asked it says to Forge's own runs alone (`says`).
const ESLINT_LAYER: &str = r#"
// The config with these settings last: a plugin's rules only where an entry of the config gives the plugin.
export const forge = (config) => {
  if (typeof config?.then === "function") return Promise.resolve(config).then(forge);
  const entries = [config].flat(Infinity);
  const given = entries.flatMap((entry) => Object.entries(entry?.plugins ?? {}));
  const parts = (code) => [code.slice(0, code.lastIndexOf("/")), code.slice(code.lastIndexOf("/") + 1)];
  // eslint-plugin-<name>, @<scope>/eslint-plugin and @<scope>/eslint-plugin-<name>, as ESLint names plugins
  const packageOf = (name) => {
    const [scope, rest] = name.startsWith("@") ? name.split("/") : ["", name];
    return [scope, ["eslint-plugin", rest].filter(Boolean).join("-")].filter(Boolean).join("/");
  };
  // What `code` is called where `plugins` are given: its own name, or the one its plugin has there.
  const called = (code, plugins) => {
    const [name, rule] = parts(code);
    const holding = Object.entries(plugins ?? {}).filter(([, plugin]) => rule in (plugin?.rules ?? {}));
    const same = ([, plugin]) =>
      plugin.meta?.name === packageOf(name) || given.some(([other, its]) => other === name && its === plugin);
    const found = holding.find(([own]) => own === name) ?? holding.find(same);
    return found && `${found[0]}/${rule}`;
  };
  const typed = (name, plugins) => {
    const [plugin, rule] = parts(name);
    return plugins[plugin].rules[rule].meta?.docs?.requiresTypeChecking === true;
  };
  // Where the files have type information: the entries giving it, less the files of a later entry taking it away.
  const parsing = entries.map((entry) => entry?.languageOptions?.parserOptions ?? {});
  const gives = (options) => Boolean(options.projectService || options.project || options.program || options.programs);
  const takes = (options) => !gives(options) && ["projectService", "project", "program", "programs"].some((key) => key in options);
  const types = entries.flatMap((entry, i) => {
    if (!gives(parsing[i])) return [];
    const after = entries.filter((_, j) => j > i && takes(parsing[j]));
    if (after.some(({ files, ignores }) => !files && !ignores)) return [];
    const less = after.flatMap(({ files, ignores }) => (ignores ? [] : files)).filter((glob) => typeof glob === "string");
    return [{ entry, ignores: [...(entry.ignores ?? []), ...less] }];
  });
  const only = (outside, ignores = []) => {
    const all = outside.some((glob) => glob.startsWith("!")) ? [...outside, ...ignores] : [...ignores, ...outside];
    return all.length > 0 && { ignores: all };
  };
  const stated = settings.flatMap(({ ignores = [], rules = {}, ...rest }) => {
    const [own, others] = [false, true].map((other) => Object.entries(rules).filter(([code]) => code.includes("/") === other));
    const beside = entries.filter((entry) => entry?.plugins).flatMap((entry) => {
      const here = others.map(([code, level]) => [called(code, entry.plugins), level]).filter(([code]) => code);
      const of = (wanted) => Object.fromEntries(here.filter(([code]) => typed(code, entry.plugins) === wanted));
      const part = ({ basePath, files, ignores: its }, rules) => ({
        ...(basePath && { basePath }),
        ...(files && { files }),
        ...only(ignores, its),
        rules,
      });
      const both = types.flatMap((given) => {
        const placed = [entry, given.entry].filter(({ files, ignores }) => files || ignores);
        if (new Set(placed.map(({ basePath }) => basePath)).size > 1) return [];
        const all = [entry, given.entry].map(({ files }) => files).filter(Boolean);
        const files = new Set(all).size < 2 ? all[0] : all[0].flatMap((a) => all[1].map((b) => [a, b].flat()));
        return [part({ basePath: placed[0]?.basePath, files, ignores: [...(entry.ignores ?? []), ...given.ignores] }, of(true))];
      });
      return [part(entry, of(false)), ...both].filter(({ rules }) => Object.keys(rules).length > 0);
    });
    return [{ ...rest, ...only(ignores), rules: Object.fromEntries(own) }, ...beside];
  });
  const lacks = (code) => {
    const at = entries.filter((entry) => called(code, entry?.plugins));
    if (at.length === 0) return "unstated";
    return types.length === 0 && at.every(({ plugins }) => typed(called(code, plugins), plugins)) && "untyped";
  };
  return [...entries, ...stated, ...says(entries, called, lacks)];
};

// What could not be stated as asked, for the runs Forge starts: a finding only they get.
const says = (entries, called, lacks) => {
  if (!process.env.CLAUDE_FORGE_LAYER) return [];
  const codes = settings.flatMap(({ rules = {} }) => Object.keys(rules)).filter((code) => code.includes("/"));
  const texts = codes.flatMap((code) => {
    const lack = lacks(code);
    if (lack) return [`${lack} ${code}`];
    const names = entries.map((entry) => called(code, entry?.plugins)).filter(Boolean);
    return [...new Set(names)].filter((name) => name !== code).map((name) => `stated ${code} ${name}`);
  });
  const before = entries.findLast((entry) => entry?.plugins?.["claude-forge"]);
  const rule = {
    meta: { schema: false },
    create: (context) => ({
      Program: () => context.options.forEach((message) => context.report({ loc: { line: 1, column: 0 }, message })),
    }),
  };
  const all = [...(before?.rules["claude-forge/layer"].slice(1) ?? []), ...texts];
  if (all.length === 0) return [];
  const plugins = before?.plugins ?? { "claude-forge": { rules: { layer: rule } } };
  return [{ plugins, rules: { "claude-forge/layer": [2, ...new Set(all)] } }];
};
"#;

/// The patterns of the files `files` leaves out, as an ESLint entry's `ignores`. An entry that names `files` makes
/// ESLint lint them, whatever the project gave it: one that ignores the others does not.
fn eslint_ignores(files: &LayerFiles) -> Vec<String> {
    let outside = |list: &[String]| -> Vec<String> {
        let (out, takes): (Vec<&String>, Vec<&String>) = list.iter().partition(|p| p.starts_with('!'));
        let name = |p: &&String| p.strip_prefix("**/").filter(|n| !n.contains(['/', '{', '('])).map(str::to_owned);
        let names: Option<Vec<String>> = takes.iter().map(name).collect();
        match names {
            _ if takes.is_empty() => out.iter().map(|p| p[1..].to_owned()).collect(),
            Some(names) => std::iter::once(format!("**/!({})", names.join("|")))
                .chain(out.iter().map(|p| p[1..].to_owned()))
                .collect(),
            None => {
                let flipped = |p: &String| p.strip_prefix('!').map_or_else(|| format!("!{p}"), str::to_owned);
                std::iter::once("**/*".to_owned()).chain(list.iter().map(flipped)).collect()
            }
        }
    };
    let mut ignores = outside(&files.paths);
    ignores.extend(outside(&files.names).into_iter().filter(|p| !ignores.contains(p)).collect::<Vec<_>>());
    ignores
}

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
        self.layer(&[(LayerFiles::default(), value.clone())])
    }

    fn by_files(&self) -> bool {
        true
    }

    fn layer(&self, parts: &[(LayerFiles, Value)]) -> Result<String, DialectError> {
        let part = |(files, settings): &(LayerFiles, Value)| {
            let mut part = Map::new();
            let ignores: Vec<Value> = eslint_ignores(files).into_iter().map(Value::String).collect();
            if !ignores.is_empty() {
                part.insert("ignores".to_owned(), Value::Array(ignores));
            }
            let mut part = Value::Object(part);
            super::merge(&mut part, settings);
            part
        };
        let settings: Vec<Value> = parts.iter().map(part).collect();
        let settings = serde_json::to_string_pretty(&settings).map_err(|e| DialectError::Unwritable(e.to_string()))?;
        Ok(format!("const settings = {settings};\n{ESLINT_LAYER}{ESLINT_ALONE}"))
    }

    fn included(&self, text: &str, _: &IncludeAt<'_>) -> Result<Vec<String>, DialectError> {
        Ok(imports(text).into_iter().map(|(_, path)| path).collect())
    }

    fn include(&self, original: &str, _: &IncludeAt<'_>, path: &str) -> IncludeEdit {
        let text = &original.replace("\r\n", "\n");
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
        let edited = format!("{head}forge({}){}", &text[config.clone()], &text[config.end..]);
        IncludeEdit::Edited(with_endings_of(original, edited))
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
    fn remove_include(&self, original: &str, key: &Segments, value: &Value, created: bool) -> Removal {
        let text = &original.replace("\r\n", "\n");
        let Some(path) = value.as_str() else {
            return Removal::Absent;
        };
        let Some((import, _)) = imports(text).into_iter().find(|(_, p)| same_path(p, path)) else {
            return Removal::Absent;
        };
        let at = IncludeAt { table: &Segments::default(), key: None, list: ListForm::Single };
        if created && *text == self.create(&at, path) {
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
        Removal::Text(with_endings_of(original, format!("{head}{config}{}", &text[call.end..])))
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Taking out what an include added

/// The TOML text with the one-string list at `key` made that string.
fn toml_collapse(text: &str, key: &Segments) -> Option<String> {
    let mut doc = text.parse::<DocumentMut>().ok()?;
    let (last, table) = key.split_last()?;
    let table = toml_doc::table_mut(doc.as_table_mut(), &table)?;
    let only = match table.get(last)?.as_array()?.iter().collect::<Vec<_>>().as_slice() {
        [one] => one.as_str()?.to_owned(),
        _ => return None,
    };
    toml_doc::set(table, last, only.into());
    Some(rendered(&doc, text))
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
