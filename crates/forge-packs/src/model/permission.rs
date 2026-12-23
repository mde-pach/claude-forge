//! Claude Code permission rules (`Tool` or `Tool(specifier)`), read the way Claude Code reads them (spec 04.96).
//!
//! - The tool: `Read` covers Read and NotebookRead; `Edit` covers every tool that edits a file; `Write` covers Write;
//!   `mcp__<server>` covers that server's tools; any other name covers itself.
//! - A file tool's specifier is a path pattern, gitignore-style: `*` and `?` stop at `/`, `**` crosses directories
//!   ([`Anchor`] says where it starts).
//! - Any other tool's `<words>:*` is a prefix: a command starting with these words.
//! - Any other specifier is matched as written.

use std::fmt;

use forge_core::glob::{Dialect, Glob, GlobError};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer};

/// A file tool a permission rule names (04.95): one that reads or edits files, or searches them, by its Claude Code
/// name (`Read`, `MultiEdit`). A `via: hook` permission names only these.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, strum::Display, strum::EnumString, strum::EnumIter, strum::VariantNames,
)]
pub enum FileTool {
    /// `Read`.
    Read,
    /// `NotebookRead`.
    NotebookRead,
    /// `Grep`, on the path it searches.
    Grep,
    /// `Glob`, on the path it lists.
    Glob,
    /// `Edit`.
    Edit,
    /// `Write`.
    Write,
    /// `MultiEdit`.
    MultiEdit,
    /// `NotebookEdit`.
    NotebookEdit,
}

impl FileTool {
    /// Whether it edits files (else it reads or searches them).
    pub fn edits(self) -> bool {
        matches!(self, FileTool::Edit | FileTool::Write | FileTool::MultiEdit | FileTool::NotebookEdit)
    }

    /// The tools a permission rule naming this tool covers (04.96): `Read` covers the reads, `Edit` every edit.
    pub fn covers(self, tool: FileTool) -> bool {
        match self {
            FileTool::Read => matches!(tool, FileTool::Read | FileTool::NotebookRead),
            FileTool::Edit => tool.edits(),
            other => other == tool,
        }
    }
}

/// What a permission, guard or behaviour decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, JsonSchema, strum::IntoStaticStr)]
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
    /// Any other, by its name.
    Named(String),
}

/// Where a path pattern starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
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
    Path(Anchor, Glob),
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
        let tool = tool.parse().map_or_else(|_| RuleTool::Named(tool.to_owned()), RuleTool::File);
        let spec = match (&tool, specifier.filter(|s| !s.is_empty())) {
            (_, None) => Spec::Any,
            (RuleTool::File(_), Some(s)) => {
                path(s).map_err(|source| PermissionError::Path { rule: rule.to_owned(), source })?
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

/// A file tool's specifier.
fn path(s: &str) -> Result<Spec, GlobError> {
    let (anchor, glob) = if let Some(g) = s.strip_prefix("~/") {
        (Anchor::Home, g)
    } else if let Some(g) = s.strip_prefix("//") {
        (Anchor::Absolute, g)
    } else if s.starts_with("**/") {
        (Anchor::Anywhere, s)
    } else {
        (Anchor::Root, s.strip_prefix('/').unwrap_or(s))
    };
    Ok(Spec::Path(anchor, Glob::new(glob, Dialect::NAMES)?))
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
