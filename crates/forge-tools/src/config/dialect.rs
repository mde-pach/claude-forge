//! Config dialects (spec 06 "Dialect"): how Forge reads and edits one config format by its syntax tree, never by
//! searching the text. One implementation per format; detecting an include, following includes, writing one and
//! taking it out again are the same dialect's operations (06.63, 10.61).

use serde::Deserialize;
use serde_json::{Map, Value};
use toml_edit::{Array, DocumentMut, Item, Table, TableLike};

use super::json_edit::JsonDoc;
use super::{ListForm, holds, same_path};

/// A config format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DialectKind {
    /// TOML.
    Toml,
    /// JSON with comments.
    Json,
    /// YAML.
    Yaml,
    /// ESLint's flat config: an ES module whose default export is the config array.
    EslintFlat,
}

impl DialectKind {
    /// The dialect a file name implies, if any.
    pub fn of_file(name: &str) -> Option<DialectKind> {
        let ext = name.rsplit_once('.').map(|(_, e)| e)?;
        match ext {
            "toml" => Some(DialectKind::Toml),
            "json" | "jsonc" => Some(DialectKind::Json),
            "yaml" | "yml" => Some(DialectKind::Yaml),
            _ => None,
        }
    }

    /// The dialect of a project's config file from its name alone, as the record names it: a JavaScript module is
    /// ESLint's flat config, the one module dialect.
    pub fn of_config(name: &str) -> Option<DialectKind> {
        DialectKind::of_file(name).or_else(|| {
            let ext = name.rsplit_once('.').map(|(_, e)| e)?;
            matches!(ext, "js" | "mjs" | "cjs" | "ts" | "mts" | "cts")
                .then_some(DialectKind::EslintFlat)
        })
    }

    /// Its implementation.
    pub fn dialect(self) -> &'static dyn Dialect {
        match self {
            DialectKind::Toml => &TomlDialect,
            DialectKind::Json => &JsonDialect,
            DialectKind::Yaml => &YamlDialect,
            DialectKind::EslintFlat => &EslintFlatDialect,
        }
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
    pub table: &'a [String],
    /// The including key; `None` for a module import.
    pub key: Option<&'a str>,
    /// One path or a list.
    pub list: ListForm,
}

/// What a dialect did for one config location (06.62).
#[derive(Debug, Clone, PartialEq, Eq)]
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

impl IncludeEdit {
    /// The status word (06.62).
    pub fn status(&self) -> &'static str {
        match self {
            IncludeEdit::AlreadyIncluded => "already-included",
            IncludeEdit::Edited(_) => "edited",
            IncludeEdit::Created(_) => "created",
            IncludeEdit::Manual(_) => "manual",
        }
    }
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
    fn get(&self, text: &str, key: &[String]) -> Option<Value> {
        let doc = self.read(text).ok()?;
        key.iter().try_fold(&doc, |at, k| at.get(k)).cloned()
    }
    /// A fresh document holding `value` (Forge's layer, a personal layer).
    fn write(&self, value: &Value) -> Result<String, DialectError>;
    /// The paths the document includes at `at`.
    fn included(&self, text: &str, at: &IncludeAt<'_>) -> Result<Vec<String>, DialectError>;
    /// The document made to include `path` at `at`.
    fn include(&self, text: &str, at: &IncludeAt<'_>, path: &str) -> IncludeEdit;
    /// A new document holding only the include.
    fn create(&self, at: &IncludeAt<'_>, path: &str) -> String;
    /// The document with `keys` set under `table` (owned keys, 06.64); the rest left untouched.
    fn set(
        &self,
        text: &str,
        table: &[String],
        keys: &[(String, Value)],
    ) -> Result<String, DialectError>;
    /// The document with what Forge added at `key` taken out (10.61): the include path `value` (from the key's
    /// list, or the key itself), or the owned key holding `value`. `created`: Forge created the document, which goes
    /// when left holding nothing. Where the dialect's own `include` reproduces the text from an earlier one, that
    /// earlier text is the answer, so the file is back byte for byte.
    fn remove_include(&self, text: &str, key: &[String], value: &Value, created: bool) -> Removal;
}

fn manual_removal(key: &[String], value: &Value) -> Removal {
    Removal::Manual(format!("take {} = {value} out", key.join(".")))
}

/// What an include removal works on: the document, and the key and value taken out of it.
struct Taking<'a> {
    text: &'a str,
    key: &'a [String],
    value: &'a Value,
}

/// For an include path: the removal's text, or the first of `candidates` (then that text) that the dialect's
/// include turns into the document exactly, so the text before the include was added comes back (an include that
/// made a string a list, or reflowed a module's export, is undone). Owned keys have no reshaping.
fn finish(
    dialect: &dyn Dialect,
    t: &Taking<'_>,
    out: Removal,
    candidates: impl FnOnce(&str) -> Vec<String>,
) -> Removal {
    let (Removal::Text(removed), Value::String(path)) = (&out, t.value) else {
        return out;
    };
    let (table, last) = match t.key.split_last() {
        Some((last, table)) => (table, Some(last.as_str())),
        None => (&[][..], None),
    };
    let reproduces = |candidate: &str| {
        [ListForm::Single, ListForm::List].into_iter().any(|list| {
            let at = IncludeAt {
                table,
                key: last,
                list,
            };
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
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|x| x.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

fn at_table<'v>(doc: &'v Value, table: &[String]) -> Option<&'v Value> {
    table.iter().try_fold(doc, |at, k| at.get(k))
}

// ---------------------------------------------------------------------------------------------------------------
// TOML

/// TOML, edited with `toml_edit` so comments and layout stay.
#[derive(Debug, Clone, Copy)]
pub struct TomlDialect;

fn to_toml(v: &Value) -> Result<toml_edit::Value, DialectError> {
    Ok(match v {
        Value::Null => return Err(DialectError::Unwritable("null".to_owned())),
        Value::Bool(b) => (*b).into(),
        Value::Number(n) => match (n.as_i64(), n.as_f64()) {
            (Some(i), _) => i.into(),
            (None, Some(f)) => f.into(),
            _ => return Err(DialectError::Unwritable(n.to_string())),
        },
        Value::String(s) => s.as_str().into(),
        Value::Array(a) => {
            let mut arr = Array::new();
            for x in a {
                arr.push(to_toml(x)?);
            }
            toml_edit::Value::Array(arr)
        }
        Value::Object(m) => {
            let mut t = toml_edit::InlineTable::new();
            for (k, x) in m {
                t.insert(k, to_toml(x)?);
            }
            toml_edit::Value::InlineTable(t)
        }
    })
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

fn table_mut<'d>(doc: &'d mut DocumentMut, path: &[String]) -> Result<&'d mut Table, DialectError> {
    let mut at: &mut Table = doc.as_table_mut();
    for k in path {
        let item = at.entry(k).or_insert_with(|| {
            let mut t = Table::new();
            t.set_implicit(true);
            Item::Table(t)
        });
        at = item.as_table_mut().ok_or_else(|| {
            DialectError::Manual(format!("{k} is not a table; Forge does not rewrite it"))
        })?;
    }
    Ok(at)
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

    fn included(&self, text: &str, at: &IncludeAt<'_>) -> Result<Vec<String>, DialectError> {
        let doc = self.read(text)?;
        let Some(key) = at.key else {
            return Ok(Vec::new());
        };
        Ok(paths_of(at_table(&doc, at.table).and_then(|t| t.get(key))))
    }

    fn include(&self, text: &str, at: &IncludeAt<'_>, path: &str) -> IncludeEdit {
        let Some(key) = at.key else {
            return IncludeEdit::Manual(format!(
                "include {path} (the tool file names no including key)"
            ));
        };
        let mut doc = match text.parse::<DocumentMut>() {
            Ok(d) => d,
            Err(e) => {
                return IncludeEdit::Manual(format!(
                    "set {key} = \"{path}\" (the file does not parse: {e})"
                ));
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
                    if a.iter()
                        .any(|x| x.as_str().is_some_and(|s| same_path(s, path)))
                    {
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
                    return IncludeEdit::Manual(format!(
                        "{key} is a table; Forge's settings need {key} = \"{path}\""
                    ));
                }
            },
        }
        IncludeEdit::Edited(doc.to_string())
    }

    fn create(&self, at: &IncludeAt<'_>, path: &str) -> String {
        let Some(key) = at.key else {
            return String::new();
        };
        let mut m = Map::new();
        m.insert(key.to_owned(), include_value(at, path));
        self.write(&Value::Object(m)).unwrap_or_default()
    }

    fn set(
        &self,
        text: &str,
        table: &[String],
        keys: &[(String, Value)],
    ) -> Result<String, DialectError> {
        let mut doc = text
            .parse::<DocumentMut>()
            .map_err(|e| DialectError::Parse(e.to_string()))?;
        let t = table_mut(&mut doc, table)?;
        for (k, v) in keys {
            let new = to_toml(v)?;
            let same = t
                .get(k)
                .and_then(Item::as_value)
                .is_some_and(|old| old.to_string().trim() == new.to_string().trim());
            if !same {
                t.insert(k, Item::Value(new));
            }
        }
        Ok(doc.to_string())
    }

    fn remove_include(&self, text: &str, key: &[String], value: &Value, created: bool) -> Removal {
        let Ok(mut doc) = text.parse::<DocumentMut>() else {
            return manual_removal(key, value);
        };
        if !holds(self.get(text, key).as_ref(), value)
            || !toml_remove(doc.as_table_mut(), key, value)
        {
            return Removal::Absent;
        }
        let out = doc.to_string();
        let out = if created && out.trim().is_empty() {
            Removal::Delete
        } else {
            Removal::Text(out)
        };
        finish(self, &Taking { text, key, value }, out, |removed| {
            toml_collapse(removed, key).into_iter().collect()
        })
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

fn splice(text: &str, at: usize, insert: &str) -> String {
    format!("{}{insert}{}", &text[..at], &text[at..])
}

impl Dialect for JsonDialect {
    fn read(&self, text: &str) -> Result<Value, DialectError> {
        forge_core::jsonc::parse(text).map_err(|e| DialectError::Parse(e.to_string()))
    }

    fn write(&self, value: &Value) -> Result<String, DialectError> {
        serde_json::to_string_pretty(value)
            .map(|s| s + "\n")
            .map_err(|e| DialectError::Unwritable(e.to_string()))
    }

    fn included(&self, text: &str, at: &IncludeAt<'_>) -> Result<Vec<String>, DialectError> {
        let doc = self.read(text)?;
        let Some(key) = at.key else {
            return Ok(Vec::new());
        };
        Ok(paths_of(at_table(&doc, at.table).and_then(|t| t.get(key))))
    }

    fn include(&self, text: &str, at: &IncludeAt<'_>, path: &str) -> IncludeEdit {
        use forge_core::jsonc::Node;
        let Some(key) = at.key else {
            return IncludeEdit::Manual(format!(
                "include {path} (the tool file names no including key)"
            ));
        };
        let tree = match forge_core::jsonc::parse_tree(text) {
            Ok(t) => t,
            Err(e) => {
                return IncludeEdit::Manual(format!(
                    "add \"{path}\" to \"{key}\" (the file does not parse: {e})"
                ));
            }
        };
        let mut node = &tree;
        for k in at.table {
            match node.get(k) {
                Some(n) => node = n,
                None => {
                    return IncludeEdit::Manual(format!("add \"{key}\": \"{path}\" under \"{k}\""));
                }
            }
        }
        let Node::Object {
            start,
            end,
            members,
        } = node
        else {
            return IncludeEdit::Manual(format!(
                "add \"{key}\": \"{path}\" (the config is not an object)"
            ));
        };
        let quoted = json_text(&Value::String(path.to_owned()));
        let edited = match node.get(key) {
            None => {
                let member = format!(
                    "{}: {}",
                    json_text(&Value::String(key.to_owned())),
                    json_text(&include_value(at, path))
                );
                if members.is_empty() {
                    format!("{}{{\n  {member}\n}}{}", &text[..*start], &text[*end..])
                } else {
                    splice(text, start + 1, &format!("\n  {member},"))
                }
            }
            Some(Node::Array { start, end, items }) => {
                if items.iter().any(|i| matches!(i, Node::Scalar { value: Value::String(s), .. } if same_path(s, path))) {
                    return IncludeEdit::AlreadyIncluded;
                }
                match items.last() {
                    Some(last) => splice(text, last.end(), &format!(", {quoted}")),
                    None => format!("{}[{quoted}]{}", &text[..*start], &text[*end..]),
                }
            }
            Some(Node::Scalar {
                value: Value::String(s),
                ..
            }) if same_path(s, path) => return IncludeEdit::AlreadyIncluded,
            Some(Node::Scalar {
                start,
                end,
                value: Value::String(s),
            }) if at.list == ListForm::List => {
                format!(
                    "{}[{}, {quoted}]{}",
                    &text[..*start],
                    json_text(&Value::String(s.clone())),
                    &text[*end..]
                )
            }
            Some(other) => {
                return IncludeEdit::Manual(format!(
                    "\"{key}\": {} (Forge's settings need \"{path}\" there)",
                    json_text(&other.to_value())
                ));
            }
        };
        match forge_core::jsonc::parse(&edited) {
            Ok(_) => IncludeEdit::Edited(edited),
            Err(e) => IncludeEdit::Manual(format!("add \"{path}\" to \"{key}\" ({e})")),
        }
    }

    fn create(&self, at: &IncludeAt<'_>, path: &str) -> String {
        let Some(key) = at.key else {
            return String::new();
        };
        let mut m = Map::new();
        m.insert(key.to_owned(), include_value(at, path));
        self.write(&Value::Object(m)).unwrap_or_default()
    }

    fn set(
        &self,
        text: &str,
        table: &[String],
        keys: &[(String, Value)],
    ) -> Result<String, DialectError> {
        if forge_core::jsonc::parse(text).is_ok_and(|_| text.contains("//") || text.contains("/*"))
        {
            return Err(DialectError::Manual(
                "Forge does not rewrite a JSON file with comments".to_owned(),
            ));
        }
        let mut doc = if text.trim().is_empty() {
            Value::Object(Map::new())
        } else {
            self.read(text)?
        };
        let mut at = &mut doc;
        for k in table {
            if !at.is_object() {
                return Err(DialectError::Manual(format!("{k} is not an object")));
            }
            let Value::Object(m) = at else { break };
            at = m
                .entry(k.clone())
                .or_insert_with(|| Value::Object(Map::new()));
        }
        let Value::Object(m) = at else {
            return Err(DialectError::Manual("not an object".to_owned()));
        };
        for (k, v) in keys {
            m.insert(k.clone(), v.clone());
        }
        self.write(&doc)
    }

    fn remove_include(&self, text: &str, key: &[String], value: &Value, created: bool) -> Removal {
        let Ok(mut doc) = JsonDoc::parse(Some(text)) else {
            return manual_removal(key, value);
        };
        let found = doc.get(key);
        if !holds(found.as_ref(), value) {
            return Removal::Absent;
        }
        let removed = match (&found, value) {
            (Some(Value::Array(items)), Value::String(path)) => {
                match items
                    .iter()
                    .find(|i| i.as_str().is_some_and(|s| same_path(s, path)))
                    .cloned()
                {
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
        forge_core::yaml::parse_strict(text)
            .map(|p| p.value)
            .map_err(|e| DialectError::Parse(e.to_string()))
    }

    fn write(&self, value: &Value) -> Result<String, DialectError> {
        JsonDialect.write(value)
    }

    fn included(&self, text: &str, at: &IncludeAt<'_>) -> Result<Vec<String>, DialectError> {
        let doc = self.read(text)?;
        let Some(key) = at.key else {
            return Ok(Vec::new());
        };
        Ok(paths_of(at_table(&doc, at.table).and_then(|t| t.get(key))))
    }

    fn include(&self, text: &str, at: &IncludeAt<'_>, path: &str) -> IncludeEdit {
        let Some(key) = at.key else {
            return IncludeEdit::Manual(format!(
                "include {path} (the tool file names no including key)"
            ));
        };
        let doc = match self.read(text) {
            Ok(d) => d,
            Err(e) => return IncludeEdit::Manual(format!("{key}: {path} ({e})")),
        };
        if paths_of(at_table(&doc, at.table).and_then(|t| t.get(key)))
            .iter()
            .any(|p| same_path(p, path))
        {
            return IncludeEdit::AlreadyIncluded;
        }
        // Only a top-level key of a block mapping that lacks it is added (appended); anything else is the person's.
        let block_root = doc.is_object() && !text.trim_start().starts_with('{');
        if !at.table.is_empty() || !block_root || doc.get(key).is_some() {
            return IncludeEdit::Manual(format!("{key}: {}", json_text(&include_value(at, path))));
        }
        let sep = if text.is_empty() || text.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        IncludeEdit::Edited(format!(
            "{text}{sep}{key}: {}\n",
            json_text(&include_value(at, path))
        ))
    }

    fn create(&self, at: &IncludeAt<'_>, path: &str) -> String {
        at.key
            .map(|k| format!("{k}: {}\n", json_text(&include_value(at, path))))
            .unwrap_or_default()
    }

    fn set(
        &self,
        _: &str,
        table: &[String],
        _: &[(String, Value)],
    ) -> Result<String, DialectError> {
        Err(DialectError::Manual(format!(
            "set the codes under {} by hand",
            table.join(".")
        )))
    }

    /// The dialect adds a top-level `key: <path>` line (or creates a file holding only it): that line goes.
    fn remove_include(&self, text: &str, key: &[String], value: &Value, created: bool) -> Removal {
        let found = self.get(text, key);
        if !holds(found.as_ref(), value) {
            return Removal::Absent;
        }
        let ([name], Some(found), Value::String(path)) = (key, &found, value) else {
            return manual_removal(key, value);
        };
        for list in [ListForm::Single, ListForm::List] {
            let at = IncludeAt {
                table: &[],
                key: Some(name),
                list,
            };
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

/// ESLint's flat config, an ES module exporting a config array: Forge's file is imported and spread last in the
/// exported array.
#[derive(Debug, Clone, Copy)]
pub struct EslintFlatDialect;

/// The byte offset of the bracket closing the one at `open` (`[` or `(`), skipping strings and comments.
fn closing(text: &str, open: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    let mut i = open;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let c = bytes[i];
        match quote {
            Some(_) if c == b'\\' => i += 1,
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None => match c {
                b'"' | b'\'' | b'`' => quote = Some(c),
                b'/' if bytes.get(i + 1) == Some(&b'/') => {
                    i = text[i..].find('\n').map_or(bytes.len(), |n| i + n);
                }
                b'/' if bytes.get(i + 1) == Some(&b'*') => {
                    i = text[i + 2..]
                        .find("*/")
                        .map_or(bytes.len(), |n| i + 2 + n + 1);
                }
                b'[' | b'(' | b'{' => depth += 1,
                b']' | b')' | b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                _ => {}
            },
        }
        i += 1;
    }
    None
}

/// The span to insert the spread into: the exported array (`export default [`, `module.exports = [`, an exported
/// call's array argument), or an exported call's argument list.
fn export_span(text: &str) -> Option<(usize, usize)> {
    let starts = ["export default", "module.exports ="];
    let after = starts
        .iter()
        .find_map(|s| text.find(s).map(|i| i + s.len()))?;
    let rest = &text[after..];
    let skip = rest.len() - rest.trim_start().len();
    let mut i = after + skip;
    let bytes = text.as_bytes();
    if bytes.get(i) == Some(&b'[') {
        return closing(text, i).map(|c| (i, c));
    }
    while i < bytes.len()
        && (bytes[i].is_ascii_alphanumeric() || matches!(bytes[i], b'_' | b'.' | b'$'))
    {
        i += 1;
    }
    if bytes.get(i) != Some(&b'(') {
        return None;
    }
    let call = i;
    let inner = text[call + 1..].trim_start();
    let j = call + 1 + (text[call + 1..].len() - inner.len());
    if bytes.get(j) == Some(&b'[') {
        return closing(text, j).map(|c| (j, c));
    }
    closing(text, call).map(|c| (call, c))
}

fn import_paths(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        let from = if l.starts_with("import ") {
            l.rfind(" from ").map(|i| &l[i + 6..])
        } else {
            l.find("require(").map(|i| &l[i + 8..])
        };
        if let Some(rest) = from {
            let rest = rest.trim_start();
            if let Some(q) = rest.chars().next().filter(|c| matches!(c, '"' | '\''))
                && let Some(end) = rest[1..].find(q)
            {
                out.push(rest[1..1 + end].to_owned());
            }
        }
    }
    out
}

impl Dialect for EslintFlatDialect {
    fn read(&self, _: &str) -> Result<Value, DialectError> {
        Err(DialectError::Manual(
            "a JavaScript module's config is computed; Forge asks the tool for it".to_owned(),
        ))
    }

    fn write(&self, value: &Value) -> Result<String, DialectError> {
        let body = serde_json::to_string_pretty(value)
            .map_err(|e| DialectError::Unwritable(e.to_string()))?;
        Ok(format!(
            "export default [\n  {}\n];\n",
            body.replace('\n', "\n  ")
        ))
    }

    fn included(&self, text: &str, _: &IncludeAt<'_>) -> Result<Vec<String>, DialectError> {
        Ok(import_paths(text))
    }

    fn include(&self, text: &str, _: &IncludeAt<'_>, path: &str) -> IncludeEdit {
        if import_paths(text).iter().any(|p| same_path(p, path)) {
            return IncludeEdit::AlreadyIncluded;
        }
        let manual = || {
            IncludeEdit::Manual(format!(
                "import forge from \"{path}\"; and spread ...forge last in the exported config (it is computed, so Forge does not edit it)"
            ))
        };
        let Some((_, close)) = export_span(text) else {
            return manual();
        };
        let cjs = text.contains("module.exports");
        let head = text[..close].trim_end();
        let sep = if head.ends_with(['[', '(', ',']) {
            ""
        } else {
            ","
        };
        let body = format!("{head}{sep}\n  ...forge,\n{}", &text[close..]);
        let import = if cjs {
            format!("const forge = require(\"{path}\").default;")
        } else {
            format!("import forge from \"{path}\";")
        };
        let lines: Vec<&str> = body.lines().collect();
        let last_import = lines
            .iter()
            .rposition(|l| l.starts_with("import ") || (cjs && l.contains("require(")));
        let mut out = String::with_capacity(body.len() + import.len() + 2);
        match last_import {
            Some(n) => {
                for (j, l) in lines.iter().enumerate() {
                    out.push_str(l);
                    out.push('\n');
                    if j == n {
                        out.push_str(&import);
                        out.push('\n');
                    }
                }
            }
            None => {
                out.push_str(&import);
                out.push_str("\n\n");
                out.push_str(&body);
                if !body.ends_with('\n') {
                    out.push('\n');
                }
            }
        }
        IncludeEdit::Edited(out)
    }

    fn create(&self, _: &IncludeAt<'_>, path: &str) -> String {
        format!("import forge from \"{path}\";\n\nexport default [...forge];\n")
    }

    fn set(
        &self,
        _: &str,
        table: &[String],
        _: &[(String, Value)],
    ) -> Result<String, DialectError> {
        Err(DialectError::Manual(format!(
            "set the codes under {} in the exported config",
            table.join(".")
        )))
    }

    fn get(&self, text: &str, _: &[String]) -> Option<Value> {
        let paths = import_paths(text);
        (!paths.is_empty()).then(|| Value::Array(paths.into_iter().map(Value::String).collect()))
    }

    /// A module's include is its import (or require) line naming the path and the `...forge` spread the dialect
    /// added; a module Forge created holding only them goes whole.
    fn remove_include(&self, text: &str, key: &[String], value: &Value, created: bool) -> Removal {
        let Some(path) = value.as_str() else {
            return Removal::Absent;
        };
        let names_path = |l: &str| {
            let t = l.trim();
            (t.starts_with("import ") || t.contains("require("))
                && t.contains(path.trim_start_matches("./"))
        };
        if !text.lines().any(names_path) {
            return Removal::Absent;
        }
        let at = IncludeAt {
            table: &[],
            key: None,
            list: ListForm::Single,
        };
        if created && text == self.create(&at, path) {
            return Removal::Delete;
        }
        let kept: Vec<&str> = text
            .lines()
            .filter(|l| !names_path(l) && l.trim() != "...forge,")
            .collect();
        let mut out = kept.join("\n");
        if text.ends_with('\n') {
            out.push('\n');
        }
        finish(
            self,
            &Taking { text, key, value },
            Removal::Text(out),
            |_| module_candidates(text, path),
        )
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Taking out what an include added

/// The TOML text with the one-string list at `segs` made that string.
fn toml_collapse(text: &str, segs: &[String]) -> Option<String> {
    let mut doc = text.parse::<DocumentMut>().ok()?;
    let (last, tables) = segs.split_last()?;
    let mut t: &mut dyn TableLike = doc.as_table_mut();
    for seg in tables {
        t = t.get_mut(seg)?.as_table_like_mut()?;
    }
    let item = t.get_mut(last)?;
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

/// The texts a module may have been before the dialect added its import and spread: each way of taking the import
/// line out, each separator and each whitespace the spread's insertion may have trimmed.
fn module_candidates(text: &str, path: &str) -> Vec<String> {
    let names_path = |l: &str| {
        let t = l.trim();
        (t.starts_with("import ") || t.contains("require("))
            && t.contains(path.trim_start_matches("./"))
    };
    let lines: Vec<&str> = text.lines().collect();
    let Some(i) = lines.iter().position(|l| names_path(l)) else {
        return Vec::new();
    };
    let mut imports = Vec::new();
    for skip_blank in [false, true] {
        let mut kept: Vec<&str> = lines.clone();
        kept.remove(i);
        if skip_blank {
            if kept.get(i).is_some_and(|l| l.trim().is_empty()) {
                kept.remove(i);
            } else {
                continue;
            }
        }
        let mut t = kept.join("\n");
        if text.ends_with('\n') {
            t.push('\n');
        }
        imports.push(t);
    }
    const SPREAD: &str = "\n  ...forge,\n";
    let mut out = Vec::new();
    for t in imports {
        let Some(at) = t.find(SPREAD) else { continue };
        let (before, after) = (&t[..at], &t[at + SPREAD.len()..]);
        let heads: Vec<&str> = match before.strip_suffix(',') {
            Some(h) => vec![h, before],
            None => vec![before],
        };
        for head in heads {
            for ws in ["", "\n", " ", "\n  ", "\n    ", "\n\t"] {
                out.push(format!("{head}{ws}{after}"));
            }
        }
    }
    out
}
