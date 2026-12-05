//! Claude Code permission rules (`Tool` or `Tool(specifier)`), read the way Claude Code reads them (spec 04.96), so
//! the hook can decide a `via: hook` permission itself, with a reason, and every permission's tests can be judged.
//!
//! - The tool: `Read` covers Read and NotebookRead; `Edit` covers every tool that edits a file; `Write` covers Write;
//!   `mcp__<server>` covers that server's tools; any other name covers itself.
//! - A file tool's specifier is a path pattern, gitignore-style: `*` and `?` stop at `/`, `**` crosses directories.
//!   `~/…` is under the home directory, `//…` an absolute path, `**/…` matches at any depth (inside the project or
//!   outside it), anything else is relative to the project root.
//! - A `Bash` specifier is the command line; `prefix:*` matches a command line one of whose simple commands, at one
//!   of its command positions, starts with the words of `prefix` (04.94: the line as the command models parse it).
//! - Any other specifier is matched as written.
//!
//! A pattern that does not compile is an error when the rule is read: it never silently matches nothing.

use std::path::Path;

use forge_core::glob::{Dialect, Glob, Hidden, Star};

use crate::error::Problem;
use crate::line::Line;

/// A file tool: one that reads or edits files, or searches them (spec 04.95).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileTool {
    /// `Read`.
    Read,
    /// `NotebookRead`.
    NotebookRead,
    /// `Edit`.
    Edit,
    /// `MultiEdit`.
    MultiEdit,
    /// `Write`.
    Write,
    /// `NotebookEdit`.
    NotebookEdit,
    /// `Grep`, on the path it searches.
    Grep,
    /// `Glob`, on the path it lists.
    Glob,
}

impl FileTool {
    /// The file tool of a Claude Code tool name.
    pub fn from_name(name: &str) -> Option<FileTool> {
        Some(match name {
            "Read" => FileTool::Read,
            "NotebookRead" => FileTool::NotebookRead,
            "Edit" => FileTool::Edit,
            "MultiEdit" => FileTool::MultiEdit,
            "Write" => FileTool::Write,
            "NotebookEdit" => FileTool::NotebookEdit,
            "Grep" => FileTool::Grep,
            "Glob" => FileTool::Glob,
            _ => return None,
        })
    }

    /// Its Claude Code name.
    pub fn name(self) -> &'static str {
        match self {
            FileTool::Read => "Read",
            FileTool::NotebookRead => "NotebookRead",
            FileTool::Edit => "Edit",
            FileTool::MultiEdit => "MultiEdit",
            FileTool::Write => "Write",
            FileTool::NotebookEdit => "NotebookEdit",
            FileTool::Grep => "Grep",
            FileTool::Glob => "Glob",
        }
    }

    /// The tools a rule naming this tool covers (04.96).
    fn covers(self, tool: FileTool) -> bool {
        match self {
            FileTool::Read => matches!(tool, FileTool::Read | FileTool::NotebookRead),
            FileTool::Edit => {
                matches!(
                    tool,
                    FileTool::Edit | FileTool::MultiEdit | FileTool::Write | FileTool::NotebookEdit
                )
            }
            other => other == tool,
        }
    }
}

/// The glob dialect of permission paths: `*` within one segment, wildcards reach hidden segments.
const PATHS: Dialect = Dialect {
    star: Star::Segment,
    hidden: Hidden::Matched,
};

/// Where a path pattern is anchored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Anchor {
    /// `**/…`: the path relative to the root, or the absolute path.
    Anywhere,
    /// Relative to the project root.
    Root,
    /// `~/…`: under the home directory.
    Home,
    /// `//…`: an absolute path.
    Absolute,
}

/// What a rule's specifier matches.
#[derive(Debug, Clone)]
enum Spec {
    /// No specifier: every call of the tool.
    Any,
    /// A file tool's path pattern.
    Path(Anchor, Glob),
    /// `Bash(prefix:*)`: the prefix's words.
    Prefix(Vec<String>),
    /// Anything else, as written.
    Exact(String),
}

/// The tool part of a rule.
#[derive(Debug, Clone, PartialEq, Eq)]
enum RuleTool {
    File(FileTool),
    Named(String),
}

/// One permission rule, read.
#[derive(Debug, Clone)]
pub struct PermissionRule {
    written: String,
    tool: RuleTool,
    spec: Spec,
}

/// A call, as a permission rule sees it.
#[derive(Debug, Clone, Copy)]
pub enum PermissionCall<'a> {
    /// A file tool (or a tool server's read or edit, 04.97) on a path, absolute or relative to the root.
    File(FileTool, &'a str),
    /// A Bash command line, parsed.
    Bash(&'a Line),
    /// Another tool, with its specifier argument when it has one.
    Other(&'a str, Option<&'a str>),
}

/// The name of Claude Code's shell tool, whose specifier is a command line.
const BASH: &str = "Bash";

impl PermissionRule {
    /// Reads `rule` (`Tool` or `Tool(specifier)`); `at` locates it in errors.
    pub fn parse(at: &str, rule: &str) -> Result<PermissionRule, Problem> {
        let bad = || Problem::Permission {
            at: at.to_owned(),
            rule: rule.to_owned(),
        };
        let (tool, spec) = match rule.split_once('(') {
            Some((t, rest)) => (t, Some(rest.strip_suffix(')').ok_or_else(bad)?)),
            None => (rule, None),
        };
        if tool.is_empty()
            || !tool
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '*'))
        {
            return Err(bad());
        }
        let tool = FileTool::from_name(tool)
            .map_or_else(|| RuleTool::Named(tool.to_owned()), RuleTool::File);
        let spec = match spec.filter(|s| !s.is_empty()) {
            None => Spec::Any,
            Some(s) => match &tool {
                RuleTool::File(_) => {
                    let (anchor, glob) = if let Some(g) = s.strip_prefix("~/") {
                        (Anchor::Home, g)
                    } else if let Some(g) = s.strip_prefix("//") {
                        (Anchor::Absolute, g)
                    } else if s.starts_with("**/") {
                        (Anchor::Anywhere, s)
                    } else {
                        (Anchor::Root, s.strip_prefix('/').unwrap_or(s))
                    };
                    let glob = Glob::new(glob, PATHS).map_err(|source| Problem::Glob {
                        at: at.to_owned(),
                        source,
                    })?;
                    Spec::Path(anchor, glob)
                }
                RuleTool::Named(t) if t == BASH => match s.strip_suffix(":*") {
                    Some(prefix) => Spec::Prefix(prefix.split_whitespace().map(str::to_owned).collect()),
                    None => Spec::Exact(s.to_owned()),
                },
                RuleTool::Named(_) => Spec::Exact(s.to_owned()),
            },
        };
        Ok(PermissionRule {
            written: rule.to_owned(),
            tool,
            spec,
        })
    }

    /// The rule as written.
    pub fn as_str(&self) -> &str {
        &self.written
    }

    /// Whether the rule covers `call`, for a project at `root` and a home directory `home`.
    pub fn matches(&self, call: PermissionCall<'_>, root: &Path, home: Option<&Path>) -> bool {
        match (&self.tool, call) {
            (RuleTool::File(rt), PermissionCall::File(t, path)) => {
                rt.covers(t) && self.path_matches(path, root, home)
            }
            (RuleTool::Named(rt), PermissionCall::Bash(line)) => {
                rt == BASH
                    && match &self.spec {
                        Spec::Any => true,
                        Spec::Prefix(p) => line.commands.iter().any(|c| {
                            c.positions.iter().any(|&i| {
                                c.words.get(i..i + p.len()).is_some_and(|ws| {
                                    ws.iter().zip(p).all(|(w, x)| &w.text == x)
                                })
                            })
                        }),
                        Spec::Exact(s) => line.text.trim() == s,
                        Spec::Path(..) => false,
                    }
            }
            // a file tool called with no path (a search of the working directory): only a rule without one
            (RuleTool::File(rt), PermissionCall::Other(tool, _)) => {
                FileTool::from_name(tool).is_some_and(|t| rt.covers(t)) && matches!(self.spec, Spec::Any)
            }
            (RuleTool::Named(rt), PermissionCall::Other(tool, arg)) => {
                let tool_ok = rt == tool
                    || tool
                        .strip_prefix(rt.as_str())
                        .is_some_and(|r| r.starts_with("__"));
                tool_ok
                    && match &self.spec {
                        Spec::Any => true,
                        Spec::Exact(s) => arg == Some(s.as_str()),
                        Spec::Prefix(_) | Spec::Path(..) => false,
                    }
            }
            _ => false,
        }
    }

    fn path_matches(&self, path: &str, root: &Path, home: Option<&Path>) -> bool {
        let (anchor, glob) = match &self.spec {
            Spec::Any => return true,
            Spec::Path(a, g) => (a, g),
            Spec::Prefix(_) | Spec::Exact(_) => return false,
        };
        let p = Path::new(path);
        let abs = forge_core::relpath::normalize_lexically(&if p.is_absolute() {
            p.to_path_buf()
        } else {
            root.join(p)
        });
        let text = |p: &Path| p.to_string_lossy().replace('\\', "/");
        let rel = abs.strip_prefix(root).ok().map(text);
        let abs_s = text(&abs);
        let abs_s = abs_s.trim_start_matches('/');
        match anchor {
            Anchor::Anywhere => rel.is_some_and(|r| glob.is_match(&r)) || glob.is_match(abs_s),
            Anchor::Root => rel.is_some_and(|r| glob.is_match(&r)),
            Anchor::Home => home
                .and_then(|h| abs.strip_prefix(h).ok())
                .is_some_and(|r| glob.is_match(&text(r))),
            Anchor::Absolute => glob.is_match(abs_s),
        }
    }
}
