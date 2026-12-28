//! Claude Code permission rules (`Tool` or `Tool(specifier)`), read the way Claude Code reads them (spec 04.96).
//!
//! - The tool: `Read`, `Edit` and `Write` cover what a call does to a file; any other file tool covers itself;
//!   `mcp__<server>` covers that server's tools; any other name covers itself.
//! - A file tool's specifier is a path pattern, gitignore-style: `*` and `?` stop at `/`, `**` crosses directories
//!   ([`PathStart`] says where it starts).
//! - Any other tool's `<words>:*` is a prefix: a command starting with these words.
//! - Any other specifier is matched as written.
//!
//! The files of a policy's call ([`FileRule`]) are written as such a path; Forge's hook also knows `@role`, `@role/<glob>`
//! and `!`.

use std::fmt;

use forge_core::glob::{Dialect, Glob, GlobError, Polarity};
use forge_core::ids::RoleName;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};

use super::guard::Wild;
use super::values::Written;

/// A file tool a permission rule names (04.95): one that reads or edits files, or searches them, by its Claude Code
/// name (`Read`, `NotebookEdit`). The only tools the hook decides by name.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, strum::Display, strum::EnumString, strum::EnumIter, strum::VariantNames,
)]
pub enum FileTool {
    /// `Read`.
    Read,
    /// `Grep`, on the path it searches.
    Grep,
    /// `Glob`, on the path it lists.
    Glob,
    /// `Edit`.
    Edit,
    /// `Write`.
    Write,
    /// `NotebookEdit`.
    NotebookEdit,
}

impl FileTool {
    /// Whether it edits files (else it reads or searches them).
    pub fn edits(self) -> bool {
        matches!(self, FileTool::Edit | FileTool::Write | FileTool::NotebookEdit)
    }
}

/// What a policy decides, the stronger first (04.90).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, JsonSchema, strum::IntoStaticStr)]
#[serde(rename_all = "lowercase")]
#[schemars(transform = crate::fields::words)]
#[strum(serialize_all = "lowercase")]
pub enum Decision {
    /// Refused.
    Deny,
    /// The person is asked.
    Ask,
}

/// The tool part of a rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleTool {
    /// A file tool.
    File(FileTool),
    /// Any other, by its name, with `*` wildcards.
    Named(Wild),
}

/// Where a path pattern starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathStart {
    /// `**/…`: any depth, inside the project or outside it.
    Anywhere,
    /// The project root.
    Root,
    /// `~/…`: the home directory.
    Home,
    /// `//…`: an absolute path.
    Absolute,
}

/// What a rule's specifier matches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Spec {
    /// No specifier: every call of the tool.
    Any,
    /// A file tool's path pattern; wildcards reach hidden segments.
    Path(PathStart, Glob),
    /// `<words>:*`: what starts with these words.
    Prefix(Vec<String>),
    /// Anything else, as written.
    Exact(String),
}

/// A text that is not a permission rule.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PermissionError {
    /// It is not `Tool` or `Tool(specifier)`.
    #[error("{0:?} is no permission rule: write Tool or Tool(specifier) (04.96)")]
    Form(String),
    /// It names the path of a search, which `Read` covers.
    #[error("{0:?}: a rule on the path a search reads is a Read rule: write Read({1}) (04.95)")]
    Search(String, String),
    /// Its path pattern does not compile.
    #[error("{rule:?}: {source}")]
    Path {
        /// The rule.
        rule: String,
        /// Why.
        source: GlobError,
    },
}

/// One permission rule, read. Its text, as Claude Code's settings take it, is its `Display`; two are equal when they
/// are written the same.
#[derive(Debug, Clone, JsonSchema)]
#[schemars(with = "String", inline, description = "")]
pub struct PermissionRule {
    written: String,
    tool: RuleTool,
    spec: Spec,
}

impl PermissionRule {
    /// Reads `rule`.
    pub fn parse(rule: &str) -> Result<PermissionRule, PermissionError> {
        let form = || PermissionError::Form(rule.to_owned());
        let (tool, specifier) = tool_and_specifier(rule).ok_or_else(form)?;
        let tool = tool.parse().map_or_else(|_| RuleTool::Named(Wild::new(tool)), RuleTool::File);
        let spec = match (&tool, specifier.filter(|s| !s.is_empty())) {
            (_, None) => Spec::Any,
            (RuleTool::File(FileTool::Grep | FileTool::Glob), Some(s)) => {
                return Err(PermissionError::Search(rule.to_owned(), s.to_owned()));
            }
            (RuleTool::File(_), Some(s)) => {
                let (start, glob) =
                    path(s).map_err(|source| PermissionError::Path { rule: rule.to_owned(), source })?;
                Spec::Path(start, glob)
            }
            (RuleTool::Named(_), Some(s)) => match s.strip_suffix(":*") {
                Some(words) => Spec::Prefix(words.split_whitespace().map(str::to_owned).collect()),
                None => Spec::Exact(s.to_owned()),
            },
        };
        Ok(PermissionRule { written: rule.to_owned(), tool, spec })
    }

    /// The tool it names.
    pub fn tool(&self) -> &RuleTool {
        &self.tool
    }

    /// What its specifier matches.
    pub fn spec(&self) -> &Spec {
        &self.spec
    }
}

/// The tool and the specifier of `Tool` or `Tool(specifier)`; `None` for a text of another form.
pub fn tool_and_specifier(text: &str) -> Option<(&str, Option<&str>)> {
    let (tool, specifier) = match text.split_once('(') {
        Some((tool, rest)) => (tool, Some(rest.strip_suffix(')')?)),
        None => (text, None),
    };
    let named = !tool.is_empty() && tool.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '*'));
    named.then_some((tool, specifier))
}

/// A path pattern: where it starts, and its glob there.
fn path(s: &str) -> Result<(PathStart, Glob), GlobError> {
    let (start, glob) = if let Some(g) = s.strip_prefix("~/") {
        (PathStart::Home, g)
    } else if let Some(g) = s.strip_prefix("//") {
        (PathStart::Absolute, g)
    } else if s.starts_with("**/") {
        (PathStart::Anywhere, s)
    } else {
        (PathStart::Root, s.strip_prefix('/').unwrap_or(s))
    };
    Ok((start, Glob::new(glob, Dialect::Names)?))
}

/// A file a policy's call names.
#[derive(Debug, Clone)]
pub struct FileRule {
    written: String,
    polarity: Polarity,
    place: FilePlace,
}

/// Where the files are.
#[derive(Debug, Clone)]
pub enum FilePlace {
    /// Those a path pattern matches, as in a permission rule.
    Path(PathStart, Glob),
    /// The files of a role; of those, the ones a glob takes.
    Role {
        /// The role, checked at load to be loaded.
        role: RoleName,
        /// The glob.
        within: Option<Glob>,
    },
}

impl FileRule {
    /// Reads `text`.
    pub(crate) fn parse(text: &str) -> Result<FileRule, String> {
        let read = |e: GlobError| format!("{text}: {e}");
        let (polarity, place) = match Written::of(text) {
            Written::Role { polarity, name, glob } => {
                let role = RoleName::parse(name).map_err(|e| format!("{text}: {e}"))?;
                let within = glob.map(|g| Glob::new(g, Dialect::Names)).transpose().map_err(read)?;
                (polarity, FilePlace::Role { role, within })
            }
            Written::Glob { .. } => {
                let (polarity, rest) = Polarity::read(text);
                let (start, glob) = path(rest).map_err(read)?;
                (polarity, FilePlace::Path(start, glob))
            }
        };
        Ok(FileRule { written: text.to_owned(), polarity, place })
    }

    /// Whether it adds files or takes them out.
    pub fn polarity(&self) -> Polarity {
        self.polarity
    }

    /// The files.
    pub fn place(&self) -> &FilePlace {
        &self.place
    }

    /// Claude Code's rule on `tool` and these files; `None` when it knows none.
    pub(crate) fn rule_of(&self, tool: FileTool) -> Option<PermissionRule> {
        let FilePlace::Path(start, glob) = &self.place else { return None };
        (self.polarity == Polarity::Include).then(|| PermissionRule {
            written: format!("{tool}({})", self.written),
            tool: RuleTool::File(tool),
            spec: Spec::Path(*start, glob.clone()),
        })
    }
}

impl PartialEq for PermissionRule {
    fn eq(&self, other: &PermissionRule) -> bool {
        self.written == other.written
    }
}

impl Eq for PermissionRule {}

impl fmt::Display for PermissionRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.written)
    }
}

/// A permission rule is written as a string and parsed as it is read.
impl<'de> Deserialize<'de> for PermissionRule {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<PermissionRule, D::Error> {
        PermissionRule::parse(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}
