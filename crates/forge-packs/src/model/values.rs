//! Small validated values shared by every item kind: regular expressions, glob lists, file patterns with roles,
//! places, templates.

use std::fmt;

use std::borrow::Cow;

use forge_core::glob::{Dialect, Glob, has_wildcard};
use forge_core::keypath::Segments;
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Serialize};

use crate::fields::OneOrMany;
pub use crate::fields::True;
use crate::ids::{DataName, RoleName};
use crate::issues::RefusedEntry;

pub use forge_core::glob::{GlobEntry, Globs, Polarity};
pub use forge_core::pattern::Pattern;

/// Where a scope glob is anchored (spec 04.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Anchor {
    /// Relative to each unit the rule is active in; it also matches a file outside the repository by its
    /// absolute path.
    Unit,
    /// Written with a leading `/`: anchored at the repository root, never matching outside it.
    Repository,
}

/// One entry of a file-pattern list: a glob, or `@<role>` standing for that role's files (spec 03, 04.7).
#[derive(Debug, Clone, Deserialize)]
#[serde(try_from = "String")]
pub enum FilePattern {
    /// A glob.
    Glob {
        /// Whether it adds or removes.
        polarity: Polarity,
        /// Where it is anchored.
        anchor: Anchor,
        /// The glob, without `!` or leading `/`.
        glob: Glob,
    },
    /// A role's effective patterns where the list is judged.
    Role {
        /// Whether it adds or removes.
        polarity: Polarity,
        /// The role, checked at load to be loaded.
        role: RoleName,
        /// Of its files, those this glob takes by their path in the unit (`@role/<glob>`).
        within: Option<Glob>,
    },
}

/// An entry of a file-pattern list as written, its marks read.
pub(crate) enum Written<'a> {
    /// `@<role>`, or `@<role>/<glob>`.
    Role { polarity: Polarity, name: &'a str, glob: Option<&'a str> },
    /// A glob, without `!` or leading `/`.
    Glob { polarity: Polarity, anchor: Anchor, glob: &'a str },
}

impl Written<'_> {
    pub(crate) fn of(text: &str) -> Written<'_> {
        let (polarity, text) = Polarity::read(text);
        if let Some(role) = text.strip_prefix('@') {
            let (name, glob) = role.split_once('/').map_or((role, None), |(name, glob)| (name, Some(glob)));
            return Written::Role { polarity, name, glob };
        }
        match text.strip_prefix('/') {
            Some(glob) => Written::Glob { polarity, anchor: Anchor::Repository, glob },
            None => Written::Glob { polarity, anchor: Anchor::Unit, glob: text },
        }
    }
}

impl TryFrom<String> for FilePattern {
    type Error = String;

    fn try_from(text: String) -> Result<FilePattern, String> {
        FilePattern::parse(&text)
    }
}

impl FilePattern {
    /// Compiles one entry.
    pub(crate) fn parse(text: &str) -> Result<FilePattern, String> {
        let compiled = |glob: &str| Glob::new(glob, Dialect::Files).map_err(|e| e.to_string());
        Ok(match Written::of(text) {
            Written::Role { polarity, name, glob } => FilePattern::Role {
                polarity,
                role: RoleName::parse(name).map_err(|e| format!("{text}: {e}"))?,
                within: glob.map(compiled).transpose()?,
            },
            Written::Glob { polarity, anchor, glob } => FilePattern::Glob { polarity, anchor, glob: compiled(glob)? },
        })
    }

    /// Whether it adds or removes.
    pub(crate) fn polarity(&self) -> Polarity {
        match self {
            FilePattern::Glob { polarity, .. } | FilePattern::Role { polarity, .. } => *polarity,
        }
    }

    /// The entry as written (`!`, `/` and `@` kept).
    pub(crate) fn written(&self) -> String {
        let bang = if self.polarity() == Polarity::Exclude { "!" } else { "" };
        match self {
            FilePattern::Glob { anchor: Anchor::Repository, glob, .. } => format!("{bang}/{}", glob.as_str()),
            FilePattern::Glob { glob, .. } => format!("{bang}{}", glob.as_str()),
            FilePattern::Role { role, within: None, .. } => format!("{bang}@{role}"),
            FilePattern::Role { role, within: Some(glob), .. } => format!("{bang}@{role}/{}", glob.as_str()),
        }
    }
}

/// A file-pattern list: globs and `@role` entries, `!` excluding (rule scopes, `when_changed`, file
/// sets, call matchers' `files`). Compiled once, at load: a glob that does not compile or a role name that does not
/// parse is refused there, and the loader refuses a role that is not loaded ([`FilePatterns::roles`]).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(from = "Vec<FilePattern>")]
pub struct FilePatterns {
    entries: Vec<FilePattern>,
}

impl From<Vec<FilePattern>> for FilePatterns {
    fn from(entries: Vec<FilePattern>) -> FilePatterns {
        FilePatterns { entries }
    }
}

impl JsonSchema for FilePatterns {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        <Vec<String>>::schema_name()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        <Vec<String>>::json_schema(generator)
    }
}

impl FilePatterns {
    /// Compiles the written entries: `!` excludes, `@<role>` names a role, a glob starting with `/` is anchored at the
    /// repository root (04.8), any other at the unit; every glob in the repository-file dialect (03.15).
    pub(crate) fn parse<S: AsRef<str>>(list: &[S]) -> Result<FilePatterns, RefusedEntry> {
        RefusedEntry::each(list, |p| FilePattern::parse(p.as_ref())).map(FilePatterns::from)
    }

    /// The entries, in written order.
    pub fn entries(&self) -> &[FilePattern] {
        &self.entries
    }

    /// Each entry as written.
    pub fn patterns(&self) -> impl Iterator<Item = String> {
        self.entries.iter().map(FilePattern::written)
    }

    /// The roles the list names.
    pub fn roles(&self) -> impl Iterator<Item = &RoleName> {
        self.entries.iter().filter_map(|e| match e {
            FilePattern::Role { role, .. } => Some(role),
            FilePattern::Glob { .. } => None,
        })
    }

    /// The roles whose files it takes.
    pub fn included_roles(&self) -> impl Iterator<Item = &RoleName> {
        self.entries.iter().filter_map(|e| match e {
            FilePattern::Role { polarity: Polarity::Include, role, .. } => Some(role),
            _ => None,
        })
    }

    /// The files it names one by one, `/` before one from the repository's root.
    pub fn literals(&self) -> impl Iterator<Item = String> {
        self.entries.iter().filter_map(|e| match e {
            FilePattern::Glob { polarity: Polarity::Include, anchor, glob } if glob.is_literal() => match anchor {
                Anchor::Unit => Some(glob.as_str().to_owned()),
                Anchor::Repository => Some(format!("/{glob}")),
            },
            _ => None,
        })
    }

    /// Whether the list has no entry.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The one match rule (spec 03 Formats, 04.7): an entry for which `hit` holds includes, and no `!` entry for
    /// which it holds excludes; the order of the entries does not matter. Each site says how one entry meets the
    /// path (where unit globs are anchored, the roles' files there).
    pub fn is_match(&self, hit: impl FnMut(&FilePattern) -> bool) -> bool {
        forge_core::glob::list_matches(&self.entries, FilePattern::polarity, hit)
    }
}

/// The path of a file, or its name, below a directory its place gives, read as written: what a pattern would hold (a
/// wildcard, `!`, `@`, a leading `/`) is refused, as nothing would match it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(try_from = "String")]
#[schemars(with = "String", inline, description = "")]
pub struct LiteralPath(String);

impl LiteralPath {
    /// The path.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for LiteralPath {
    type Error = String;

    fn try_from(path: String) -> Result<LiteralPath, String> {
        if path.is_empty() || path.starts_with(['!', '@', '/']) || has_wildcard(&path) {
            return Err(format!("{path:?} is no path of one file: this place takes no pattern"));
        }
        Ok(LiteralPath(path))
    }
}

/// `text`, what makes the directory that holds it a project: a file, whose name can be a glob, or a folder, which
/// ends in `/`.
pub(crate) fn file_or_folder(text: String) -> Result<String, String> {
    let name = text.strip_suffix('/').unwrap_or(&text);
    if name.is_empty() || !is_plain(name) {
        return Err(format!("{text:?} is no file or folder of a directory, such as `go.mod`, `*.cabal` or `app/`"));
    }
    Glob::new(name, Dialect::Names).map_err(|e| e.to_string())?;
    Ok(text)
}

/// Whether `path` is a path below a directory as Forge writes it: no `/` before or after it, no `.` or `..` in it.
pub(crate) fn is_plain(path: &str) -> bool {
    forge_core::relpath::join("", path).as_deref() == Some(path)
}

/// One entry of a data name (`<data>.<key>`), which the loader found: [`Catalog::entry`] gives its value. Its text as
/// written is its `Display`.
///
/// [`Catalog::entry`]: crate::Catalog::entry
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DataEntry {
    data: DataName,
    key: String,
}

impl DataEntry {
    /// The entry `key` of `data`, which the caller found there.
    pub(crate) fn new(data: DataName, key: String) -> DataEntry {
        DataEntry { data, key }
    }

    /// The data name.
    pub fn data(&self) -> &DataName {
        &self.data
    }

    /// The entry's key.
    pub fn key(&self) -> &str {
        &self.key
    }
}

impl fmt::Display for DataEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.data, self.key)
    }
}

/// What kind of unit a `unit` atom holds in (spec 03 Definitions).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, JsonSchema, strum::Display)]
#[serde(rename_all = "lowercase")]
#[strum(serialize_all = "lowercase")]
#[schemars(transform = crate::fields::words)]
pub enum UnitIs {
    /// The root unit.
    Root,
    /// A workspace package that is its own project root.
    Project,
    /// A workspace package a project root's declaration names.
    Member,
}

/// Where an atom is looked for (spec 03: `in`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(transform = crate::fields::words)]
pub enum Place {
    /// The unit itself.
    Unit,
    /// The unit's project root.
    Project,
    /// The repository's root unit.
    Repository,
    /// Every package of the unit's workspace, its root included.
    Workspace,
}

/// The places looked in, in order; never empty (default: the unit).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Places(Vec<Place>);

impl Places {
    pub(crate) fn new(places: Option<&OneOrMany<Place>>) -> Places {
        match places.map(OneOrMany::as_slice) {
            Some(p) if !p.is_empty() => Places(p.to_vec()),
            _ => Places::default(),
        }
    }

    /// The places, in order.
    pub fn iter(&self) -> impl Iterator<Item = Place> + '_ {
        self.0.iter().copied()
    }
}

impl Default for Places {
    fn default() -> Places {
        Places(vec![Place::Unit])
    }
}

/// A file format that Forge reads as data (spec 03 `key`, a dependency source's manifests, spec 04 `settings`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(transform = crate::fields::words)]
pub enum DataFormat {
    /// TOML.
    Toml,
    /// Strict JSON.
    Json,
    /// JSON with comments.
    Jsonc,
    /// YAML.
    Yaml,
    /// YAML whose names join levels with dots.
    DottedYaml,
    /// INI (configparser rules).
    Ini,
    /// `key=value` lines.
    KvLines,
    /// Java's `.properties`, whose names join levels with dots.
    Properties,
    /// XML, as a tree: an attribute is `@name`, an element's text `#text`, the elements of one name a list.
    Xml,
    /// Plain text.
    Text,
}

impl DataFormat {
    /// Parses `text` as this format, into JSON; the error says why it is not that format.
    pub fn parse(self, text: &str) -> Result<serde_json::Value, String> {
        use serde_json::Value;
        match self {
            DataFormat::Toml => forge_core::toml_doc::parse(text).map_err(|e| e.to_string()),
            DataFormat::Json => serde_json::from_str(text).map(forge_core::number::normal).map_err(|e| e.to_string()),
            DataFormat::Jsonc => forge_core::jsonc::parse(text).map_err(|e| e.to_string()),
            DataFormat::Yaml => forge_core::yaml::parse_strict(text).map_err(|e| e.to_string()),
            DataFormat::DottedYaml => DataFormat::Yaml.parse(text).map(forge_core::dotted::nested),
            DataFormat::Ini => forge_core::ini::Ini::parse(text).map(|i| i.to_json()).map_err(|e| e.to_string()),
            DataFormat::KvLines => Ok(kv_lines(text)),
            DataFormat::Properties => Ok(forge_core::properties::parse(text)),
            DataFormat::Xml => forge_core::xml::parse(text),
            DataFormat::Text => Ok(Value::String(text.to_owned())),
        }
    }

    /// The line of the value at `path` in `text`: its key's, or its own for an item of a list, which its index names
    /// (in a text of several lines, a line).
    pub fn line_of(self, text: &str, path: &Segments) -> Option<u32> {
        match self {
            DataFormat::Toml => forge_core::toml_doc::line_of(text, path),
            DataFormat::Json | DataFormat::Jsonc => forge_core::jsonc::line_of(text, path),
            DataFormat::Yaml => {
                forge_core::yaml_tree::offset_of(text, path.segments()).map(|at| forge_core::lines::at_offset(text, at))
            }
            DataFormat::DottedYaml => {
                let doc = DataFormat::Yaml.parse(text).ok()?;
                let written = forge_core::dotted::written(&doc, path.segments())?;
                DataFormat::Yaml.line_of(text, &Segments::new(written))
            }
            DataFormat::Properties => forge_core::properties::line_of(text, path),
            DataFormat::Ini => forge_core::ini::line_of(text, path),
            DataFormat::Xml => forge_core::xml::line_of(text, path),
            DataFormat::KvLines => {
                let (key, index) = match path.segments() {
                    [key] => (key, 0),
                    [key, index] => (key, index.parse().ok()?),
                    _ => return None,
                };
                let holds = |(_, l): &(usize, &str)| kv_line(l).is_some_and(|(k, _, _)| k == key);
                text.lines().enumerate().filter(holds).nth(index).map(|(n, _)| forge_core::lines::number(n))
            }
            DataFormat::Text => match path.segments() {
                [line] => line.parse().ok().map(forge_core::lines::number),
                _ => None,
            },
        }
    }
}

/// One `key=value` line: the key (without `[]`), whether it was written `key[]`, the value without its quotes;
/// `None` for a blank line, a comment or a line without `=`.
fn kv_line(raw: &str) -> Option<(&str, bool, &str)> {
    let l = raw.trim();
    if l.starts_with(['#', ';']) {
        return None;
    }
    let (k, v) = l.split_once('=')?;
    let (k, v) = (k.trim(), v.trim());
    let unquoted = ['"', '\''].iter().find_map(|q| v.strip_prefix(*q)?.strip_suffix(*q)).filter(|_| v.len() >= 2);
    Some((k.strip_suffix("[]").unwrap_or(k), k.ends_with("[]"), unquoted.unwrap_or(v)))
}

/// `key=value` lines: key → text, quotes around a value dropped; a key set more than once (or as `key[]`) → its
/// texts. Blank lines and `#` or `;` comments are skipped.
fn kv_lines(text: &str) -> serde_json::Value {
    use serde_json::Value;
    let mut m: Vec<(String, Vec<String>, bool)> = Vec::new();
    for (k, many, v) in text.lines().filter_map(kv_line) {
        match m.iter_mut().find(|(x, _, _)| x == k) {
            Some(e) => {
                e.1.push(v.to_owned());
                e.2 |= many;
            }
            None => m.push((k.to_owned(), vec![v.to_owned()], many)),
        }
    }
    Value::Object(
        m.into_iter()
            .map(|(k, mut v, many)| {
                let v = if v.len() == 1 && !many {
                    Value::String(v.remove(0))
                } else {
                    Value::Array(v.into_iter().map(Value::String).collect())
                };
                (k, v)
            })
            .collect(),
    )
}
