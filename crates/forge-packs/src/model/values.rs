//! Small validated values shared by every item kind: regular expressions, glob lists, file patterns with roles,
//! places, templates.

use std::fmt;

use std::borrow::Cow;

use forge_core::glob::{Dialect, Glob};
use forge_core::keypath::Segments;
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Deserializer};

use crate::ids::RoleName;
pub use crate::wire::True;

/// A regular expression that compiled at load (02.55). Matching never fails: a match that exceeds the engine's
/// backtracking limit counts as no match.
#[derive(Debug, Clone)]
pub struct Pattern(fancy_regex::Regex);

impl Pattern {
    /// Compiles `source`.
    pub fn new(source: &str) -> Result<Pattern, String> {
        fancy_regex::Regex::new(source)
            .map(Pattern)
            .map_err(|e| format!("the regular expression {source:?} does not compile: {e}"))
    }

    /// The expression as written.
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    /// Whether the expression matches somewhere in `text`.
    pub fn is_match(&self, text: &str) -> bool {
        self.0.is_match(text).unwrap_or(false)
    }

    /// The first group of each match in `text` that has one.
    pub fn firsts<'t>(&'t self, text: &'t str) -> impl Iterator<Item = &'t str> {
        self.0.captures_iter(text).filter_map(Result::ok).filter_map(|c| c.get(1).map(|m| m.as_str()))
    }

    /// The compiled expression, for captures and replacements.
    pub fn regex(&self) -> &fancy_regex::Regex {
        &self.0
    }
}

/// A pattern is written as a string and compiled as it is read.
impl<'de> Deserialize<'de> for Pattern {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Pattern, D::Error> {
        Pattern::new(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

impl JsonSchema for Pattern {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        String::schema_name()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        String::json_schema(generator)
    }
}

impl PartialEq for Pattern {
    fn eq(&self, other: &Pattern) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Eq for Pattern {}

impl fmt::Display for Pattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

pub use forge_core::glob::{GlobEntry, Globs, Polarity};

/// A JSON pointer (RFC 6901), read as the key path it names.
pub(crate) fn pointer<'de, D: Deserializer<'de>>(d: D) -> Result<Segments, D::Error> {
    Segments::from_pointer(&String::deserialize(d)?).map_err(serde::de::Error::custom)
}

/// JSON pointers, each read as the key path it names.
pub(crate) fn pointers<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Segments>, D::Error> {
    let texts = Vec::<String>::deserialize(d)?;
    texts.iter().map(|p| Segments::from_pointer(p)).collect::<Result<_, _>>().map_err(serde::de::Error::custom)
}

/// A JSON pointer that may be left out.
pub(crate) fn some_pointer<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Segments>, D::Error> {
    pointer(d).map(Some)
}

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
#[derive(Debug, Clone)]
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
    },
}

impl FilePattern {
    /// Whether it adds or removes.
    pub fn polarity(&self) -> Polarity {
        match self {
            FilePattern::Glob { polarity, .. } | FilePattern::Role { polarity, .. } => *polarity,
        }
    }

    /// The entry as written (`!`, `/` and `@` kept).
    pub fn written(&self) -> String {
        let bang = if self.polarity() == Polarity::Exclude { "!" } else { "" };
        match self {
            FilePattern::Glob { anchor: Anchor::Repository, glob, .. } => format!("{bang}/{}", glob.as_str()),
            FilePattern::Glob { glob, .. } => format!("{bang}{}", glob.as_str()),
            FilePattern::Role { role, .. } => format!("{bang}@{role}"),
        }
    }
}

/// A file-pattern list: globs and `@role` entries, `!` excluding (rule scopes, `when_changed`, `config_files`, file
/// sets, call matchers' `files`). Compiled once, at load: a glob that does not compile or a role name that does not
/// parse is refused there, and the loader refuses a role that is not loaded ([`FilePatterns::roles`]).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(try_from = "Vec<String>")]
pub struct FilePatterns {
    entries: Vec<FilePattern>,
}

impl TryFrom<Vec<String>> for FilePatterns {
    type Error = String;

    fn try_from(list: Vec<String>) -> Result<FilePatterns, String> {
        FilePatterns::parse(&list)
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
    pub fn parse<S: AsRef<str>>(list: &[S]) -> Result<FilePatterns, String> {
        let mut entries = Vec::new();
        for p in list {
            let p = p.as_ref();
            let (polarity, text) = match p.strip_prefix('!') {
                Some(rest) => (Polarity::Exclude, rest),
                None => (Polarity::Include, p),
            };
            if let Some(name) = text.strip_prefix('@') {
                let role = RoleName::parse(name).map_err(|e| format!("{p}: {e}"))?;
                entries.push(FilePattern::Role { polarity, role });
                continue;
            }
            let (anchor, text) = match text.strip_prefix('/') {
                Some(rest) => (Anchor::Repository, rest),
                None => (Anchor::Unit, text),
            };
            let glob = Glob::new(text, Dialect::FILES).map_err(|e| e.to_string())?;
            entries.push(FilePattern::Glob { polarity, anchor, glob });
        }
        Ok(FilePatterns { entries })
    }

    /// The entries, in written order.
    pub fn entries(&self) -> &[FilePattern] {
        &self.entries
    }

    /// The roles the list names.
    pub fn roles(&self) -> impl Iterator<Item = &RoleName> {
        self.entries.iter().filter_map(|e| match e {
            FilePattern::Role { role, .. } => Some(role),
            FilePattern::Glob { .. } => None,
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

/// What kind of unit a `unit` atom holds in (spec 03 Definitions).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(transform = crate::wire::words)]
pub enum UnitIs {
    /// The root unit.
    Root,
    /// A workspace package that is its own project root.
    Project,
    /// A workspace package a project root's declaration names.
    Member,
}

impl std::fmt::Display for UnitIs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            UnitIs::Root => "root",
            UnitIs::Project => "project",
            UnitIs::Member => "member",
        })
    }
}

/// Where an atom or a pin is looked for (spec 03: `in: [unit | project]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(transform = crate::wire::words)]
pub enum Place {
    /// The unit itself.
    Unit,
    /// The repository root (resolution 108: `in: project` means it everywhere).
    Project,
}

/// The places looked in, in order; never empty (default: the unit).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Places(Vec<Place>);

impl Places {
    pub(crate) fn new(places: Option<&Vec<Place>>) -> Places {
        match places {
            Some(p) if !p.is_empty() => Places(p.clone()),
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

/// A one-line text with `{name}` placeholders, kept as written: its consumer fills the placeholders it defines.
/// Placeholders a site cannot fill are refused at load.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(transparent)]
pub struct Template(String);

impl JsonSchema for Template {
    fn inline_schema() -> bool {
        true
    }

    fn schema_name() -> Cow<'static, str> {
        String::schema_name()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        String::json_schema(generator)
    }
}

impl Template {
    /// The text as written.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Template {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The `{name}` placeholders of `text`: a `{` followed by characters other than braces and whitespace, then `}`.
pub(crate) fn placeholders(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        match after.find(['}', '{', ' ', '\n', '\t']) {
            Some(end) if after.as_bytes()[end] == b'}' && end > 0 => {
                out.push(&after[..end]);
                rest = &after[end + 1..];
            }
            _ => rest = after,
        }
    }
    out
}

/// A file format that Forge reads as data (spec 03 `key`, a dependency source's manifests, spec 04 `keys`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
#[schemars(transform = crate::wire::words)]
pub enum DataFormat {
    /// TOML.
    Toml,
    /// Strict JSON.
    Json,
    /// JSON with comments.
    Jsonc,
    /// YAML.
    Yaml,
    /// INI (configparser rules).
    Ini,
    /// `key=value` lines.
    KvLines,
    /// Plain text.
    Text,
}

impl DataFormat {
    /// Parses `text` as this format, into JSON; the error says why it is not that format.
    pub fn parse(self, text: &str) -> Result<serde_json::Value, String> {
        use serde_json::Value;
        match self {
            DataFormat::Toml => forge_core::toml_doc::parse(text).map_err(|e| e.to_string()),
            DataFormat::Json => serde_json::from_str(text).map_err(|e| e.to_string()),
            DataFormat::Jsonc => forge_core::jsonc::parse(text).map_err(|e| e.to_string()),
            DataFormat::Yaml => forge_core::yaml::parse_strict(text).map_err(|e| e.to_string()),
            DataFormat::Ini => forge_core::ini::Ini::parse(text).map(|i| i.to_json()).map_err(|e| e.to_string()),
            DataFormat::KvLines => Ok(kv_lines(text)),
            DataFormat::Text => Ok(Value::String(text.to_owned())),
        }
    }

    /// The format a file's extension implies, if any (`.toml`, `.json`, `.jsonc`, `.yaml`/`.yml`, `.ini`/`.cfg`).
    pub fn from_extension(file: &str) -> Option<DataFormat> {
        let ext = file.rsplit_once('.').map(|(_, e)| e)?;
        Some(match ext {
            "toml" => DataFormat::Toml,
            "json" => DataFormat::Json,
            "jsonc" => DataFormat::Jsonc,
            "yaml" | "yml" => DataFormat::Yaml,
            "ini" | "cfg" => DataFormat::Ini,
            _ => return None,
        })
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
