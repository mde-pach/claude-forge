//! Small validated values shared by every item kind: regular expressions, glob lists, file patterns with roles,
//! places, templates.

use std::fmt;

use std::borrow::Cow;

use forge_core::glob::Glob;
use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Deserializer};

use crate::ids::RoleName;
pub use crate::wire::True;

/// A regular expression that compiled at load (02.55). Matching never fails: a match that exceeds the engine's
/// backtracking limit counts as no match.
#[derive(Debug, Clone)]
pub struct Pattern(fancy_regex::Regex);

impl Pattern {
    pub(crate) fn new(source: &str) -> Result<Pattern, String> {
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

/// Whether a list entry adds to or removes from what the list matches (a leading `!` removes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Polarity {
    /// The entry adds what it matches.
    Include,
    /// The entry (`!glob`) removes what it matches.
    Exclude,
}

/// One glob of a list, compiled in its site's dialect (spec 03 Formats).
#[derive(Debug, Clone)]
pub struct GlobEntry {
    /// Whether it adds or removes.
    pub polarity: Polarity,
    /// The glob, without its `!`.
    pub glob: Glob,
}

/// A list of globs, compiled at load: a path matches when it matches an including entry and no excluding one.
/// The patterns stay readable, for an evaluator that gives a trailing `/` its directory meaning (spec 03).
#[derive(Debug, Clone, Default)]
pub struct Globs {
    entries: Vec<GlobEntry>,
}

impl Globs {
    pub(crate) fn from_entries(entries: Vec<GlobEntry>) -> Globs {
        Globs { entries }
    }

    /// The entries, in written order.
    pub fn entries(&self) -> &[GlobEntry] {
        &self.entries
    }

    /// Whether `path` matches an including entry and no excluding one.
    pub fn is_match(&self, path: &str) -> bool {
        let hit = |p: Polarity| self.entries.iter().any(|e| e.polarity == p && e.glob.is_match(path));
        hit(Polarity::Include) && !hit(Polarity::Exclude)
    }

    /// The patterns as written (with their `!`).
    pub fn patterns(&self) -> impl Iterator<Item = String> + '_ {
        self.entries.iter().map(|e| match e.polarity {
            Polarity::Include => e.glob.as_str().to_owned(),
            Polarity::Exclude => format!("!{}", e.glob.as_str()),
        })
    }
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
        /// The role, known to the catalog.
        role: RoleName,
    },
}

/// A list of globs and `@role` entries (rule scopes, `when_changed`, `config_files`, file sets, call matchers'
/// `files`), roles checked to exist at load.
#[derive(Debug, Clone, Default)]
pub struct FilePatterns {
    entries: Vec<FilePattern>,
}

impl FilePatterns {
    pub(crate) fn from_entries(entries: Vec<FilePattern>) -> FilePatterns {
        FilePatterns { entries }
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

/// A key path in a configuration file (spec 03 `key.at`, spec 04 Key path), kept as written; `""` is the file
/// as a whole.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KeyPath(String);

impl KeyPath {
    pub(crate) fn new(text: impl Into<String>) -> KeyPath {
        KeyPath(text.into())
    }

    /// The path as written.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for KeyPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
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

    /// The value a configuration file of this format holds, as a `keys` enforcement reads it (04.49): a `text`
    /// file's first line that is not empty or a `#` comment (`null` when none); any other format parsed.
    pub fn setting(self, text: &str) -> Result<serde_json::Value, String> {
        match self {
            DataFormat::Text => Ok(text
                .lines()
                .map(|l| l.split('#').next().unwrap_or("").trim())
                .find(|l| !l.is_empty())
                .map_or(serde_json::Value::Null, |l| serde_json::Value::String(l.to_owned()))),
            _ => self.parse(text),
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

/// `key=value` lines: key → text, quotes around a value dropped; a key set more than once (or as `key[]`) → its
/// texts. Blank lines and `#` or `;` comments are skipped.
fn kv_lines(text: &str) -> serde_json::Value {
    use serde_json::Value;
    let mut m: Vec<(String, Vec<String>, bool)> = Vec::new();
    for raw in text.lines() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with('#') || l.starts_with(';') {
            continue;
        }
        let Some((k, v)) = l.split_once('=') else {
            continue;
        };
        let k = k.trim();
        let (k, many) = match k.strip_suffix("[]") {
            Some(k) => (k, true),
            None => (k, false),
        };
        let v = v.trim();
        let quoted =
            v.len() >= 2 && ((v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\'')));
        let v = if quoted { &v[1..v.len() - 1] } else { v };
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
