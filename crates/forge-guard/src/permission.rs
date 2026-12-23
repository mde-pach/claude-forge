//! How a permission rule (`Tool` or `Tool(specifier)`, [`PermissionRule`]) covers a call, as Claude Code decides it
//! (spec 04.96), so the hook can decide a `via: hook` permission itself, with a reason, and every permission's tests
//! can be judged. A command tool's `prefix:*` covers a command line one of whose simple commands, at one of its command
//! positions, starts with the words of `prefix` (04.94: the line as the command models parse it).

use std::path::Path;

use forge_core::glob::Glob;
use forge_packs::model::permission::{Anchor, FileTool, PermissionRule, RuleTool, Spec};

use crate::line::Line;

/// A call, as a permission rule sees it.
#[derive(Debug, Clone, Copy)]
pub(crate) enum PermissionCall<'a> {
    /// A file tool (or a tool server's read or edit, 04.97) on a path, absolute or relative to the root.
    File(FileTool, &'a str),
    /// A command tool and its command line, parsed.
    Command(&'a str, &'a Line),
    /// Another tool, with its specifier argument when it has one.
    Other(&'a str, Option<&'a str>),
}

/// Whether `rule` covers `call`, for a project at `root` and a home directory `home`.
pub(crate) fn covers(rule: &PermissionRule, call: PermissionCall<'_>, root: &Path, home: Option<&Path>) -> bool {
    let spec = rule.spec();
    match (rule.tool(), call) {
        (RuleTool::File(named), PermissionCall::File(tool, path)) => {
            named.covers(tool)
                && match spec {
                    Spec::Any => true,
                    Spec::Path(anchor, glob) => path_matches(*anchor, glob, path, root, home),
                    Spec::Prefix(_) | Spec::Exact(_) => false,
                }
        }
        (RuleTool::Named(named), PermissionCall::Command(tool, line)) => {
            named == tool
                && match spec {
                    Spec::Any => true,
                    Spec::Prefix(words) => starts_with(line, words),
                    Spec::Exact(s) => line.text.trim() == s,
                    Spec::Path(..) => false,
                }
        }
        // a file tool called with no path (a search of the working directory): only a rule without one
        (RuleTool::File(named), PermissionCall::Other(tool, _)) => {
            tool.parse::<FileTool>().is_ok_and(|t| named.covers(t)) && *spec == Spec::Any
        }
        (RuleTool::Named(named), PermissionCall::Other(tool, arg)) => {
            let tool_ok = named == tool || tool.strip_prefix(named.as_str()).is_some_and(|r| r.starts_with("__"));
            tool_ok
                && match spec {
                    Spec::Any => true,
                    Spec::Exact(s) => arg == Some(s.as_str()),
                    Spec::Prefix(words) => arg.is_some_and(|a| a.split_whitespace().take(words.len()).eq(words)),
                    Spec::Path(..) => false,
                }
        }
        (RuleTool::File(_), PermissionCall::Command(..)) | (RuleTool::Named(_), PermissionCall::File(..)) => false,
    }
}

/// Whether a simple command of `line` starts with `words` at one of its command positions.
fn starts_with(line: &Line, words: &[String]) -> bool {
    line.commands.iter().any(|c| {
        c.positions.iter().any(|&i| {
            let at = c.words.get(i..i + words.len());
            at.is_some_and(|ws| ws.iter().zip(words).all(|(w, x)| w.text == *x))
        })
    })
}

fn path_matches(anchor: Anchor, glob: &Glob, path: &str, root: &Path, home: Option<&Path>) -> bool {
    let p = Path::new(path);
    let abs = forge_core::relpath::normalize_lexically(&if p.is_absolute() { p.to_path_buf() } else { root.join(p) });
    let text = |p: &Path| p.to_string_lossy().replace('\\', "/");
    let rel = abs.strip_prefix(root).ok().map(text);
    let abs_s = text(&abs);
    let abs_s = abs_s.trim_start_matches('/');
    match anchor {
        Anchor::Anywhere => rel.is_some_and(|r| glob.is_match(&r)) || glob.is_match(abs_s),
        Anchor::Root => rel.is_some_and(|r| glob.is_match(&r)),
        Anchor::Home => home.and_then(|h| abs.strip_prefix(h).ok()).is_some_and(|r| glob.is_match(&text(r))),
        Anchor::Absolute => glob.is_match(abs_s),
    }
}
