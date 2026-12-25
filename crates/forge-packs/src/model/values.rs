//! Small validated values shared by every item kind: regular expressions, glob lists, file patterns with roles,
//! places, templates, durations.

use std::fmt;

use std::borrow::Cow;

use forge_core::glob::{Dialect, Glob, has_wildcard};
use forge_core::keypath::Segments;
use forge_core::pattern::{self, Fixed};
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
    },
}

/// An entry of a file-pattern list as written, its marks read.
pub(crate) enum Written<'a> {
    /// `@<role>`.
    Role { polarity: Polarity, name: &'a str },
    /// A glob, without `!` or leading `/`.
    Glob { polarity: Polarity, anchor: Anchor, glob: &'a str },
}

impl Written<'_> {
    pub(crate) fn of(text: &str) -> Written<'_> {
        let (polarity, text) = match text.strip_prefix('!') {
            Some(rest) => (Polarity::Exclude, rest),
            None => (Polarity::Include, text),
        };
        if let Some(name) = text.strip_prefix('@') {
            return Written::Role { polarity, name };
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
        Ok(match Written::of(text) {
            Written::Role { polarity, name } => {
                FilePattern::Role { polarity, role: RoleName::parse(name).map_err(|e| format!("{text}: {e}"))? }
            }
            Written::Glob { polarity, anchor, glob } => FilePattern::Glob {
                polarity,
                anchor,
                glob: Glob::new(glob, Dialect::FILES).map_err(|e| e.to_string())?,
            },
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
            FilePattern::Role { role, .. } => format!("{bang}@{role}"),
        }
    }
}

/// A file-pattern list: globs and `@role` entries, `!` excluding (rule scopes, `when_changed`, `config_files`, file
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(transform = crate::fields::words)]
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
            DataFormat::Json => serde_json::from_str(text).map(forge_core::number::normal).map_err(|e| e.to_string()),
            DataFormat::Jsonc => forge_core::jsonc::parse(text).map_err(|e| e.to_string()),
            DataFormat::Yaml => forge_core::yaml::parse_strict(text).map_err(|e| e.to_string()),
            DataFormat::Ini => forge_core::ini::Ini::parse(text).map(|i| i.to_json()).map_err(|e| e.to_string()),
            DataFormat::KvLines => Ok(kv_lines(text)),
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
                forge_core::yaml::offset_of(text, path.segments()).map(|at| forge_core::lines::at_offset(text, at))
            }
            DataFormat::Ini => forge_core::ini::line_of(text, path),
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

    /// The settings `text` holds: the value at `table` (an INI file's section is its one name), the whole document
    /// without one; `Ok(None)` when it has no such table, `Err` when it does not parse.
    pub fn settings(self, text: &str, table: Option<&Segments>) -> Result<Option<serde_json::Value>, String> {
        let doc = self.parse(text)?;
        Ok(match table {
            Some(t) => t.get(&doc).cloned(),
            None => Some(doc),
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

/// The seconds of an hour.
pub const HOUR: u64 = 3600;
/// The seconds of a day.
pub const DAY: u64 = 86_400;

/// `3d`, `1.5h`, `500ms`; `7 days`, `36 hours`.
static AMOUNT: Fixed =
    pattern::fixed(r"^([0-9]+(?:\.[0-9]+)?)(ms|[smhdw])$|^([0-9]+)[ \t]*(week|day|hour|minute|second)s?$");
/// ISO 8601: `P1W`, `P3D`, `PT72H`.
static ISO: Fixed = pattern::fixed(r"^p(?:([0-9]+)w)?(?:([0-9]+)d)?(?:t(?:([0-9]+)h)?(?:([0-9]+)m)?(?:([0-9]+)s)?)?$");

/// The seconds a text gives as a duration: `3d`, `72h`, `90s`, `500ms`, `2w`, `5m`; `7 days`, `36 hours`, `2 weeks`;
/// ISO 8601's `P1W`, `P3D`, `PT72H`.
pub fn duration(text: &str) -> Option<f64> {
    let text = text.trim().to_lowercase();
    #[expect(clippy::cast_precision_loss, reason = "the seconds of a unit")]
    let of = |number: &str, unit: &str| {
        let seconds = match unit {
            "ms" => 0.001,
            "s" | "second" => 1.0,
            "m" | "minute" => 60.0,
            "h" | "hour" => HOUR as f64,
            "d" | "day" => DAY as f64,
            _ => (7 * DAY) as f64,
        };
        number.parse::<f64>().ok().map(|n| n * seconds)
    };
    if let Some(c) = AMOUNT.captures(&text) {
        let (number, unit) = c.get(1).zip(c.get(2)).or_else(|| c.get(3).zip(c.get(4)))?;
        return of(number.as_str(), unit.as_str());
    }
    let c = ISO.captures(&text).filter(|_| text.len() > 1 && !text.ends_with('t'))?;
    let part = |(i, unit): (usize, &str)| c.get(i).and_then(|m| of(m.as_str(), unit));
    Some([(1, "w"), (2, "d"), (3, "h"), (4, "m"), (5, "s")].into_iter().filter_map(part).sum())
}
