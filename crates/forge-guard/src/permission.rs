//! How a permission rule (`Tool` or `Tool(specifier)`, [`PermissionRule`]) covers a call, as Claude Code decides it
//! (spec 04.96), so the hook can decide a `via: hook` permission itself, with a reason, and every permission's tests
//! can be judged. A command tool's `prefix:*` covers a command line one of whose simple commands, at one of its command
//! positions, starts with the words of `prefix` (04.94: the line as the command models parse it).

use std::borrow::Cow;
use std::path::Path;

use forge_core::glob::Glob;
use forge_packs::model::permission::{Anchor, FileTool, PermissionRule, RuleTool, Spec};

use crate::behaviour::ToolCall;
use crate::context::Context;
use crate::line::Line;
use crate::touch::Act;

/// Whether `rule` covers `call`. An undeclared server tool is covered by a rule on reading, editing or writing a file it
/// names (04.97); a rule without a path covers a file tool that names none (a search of the working directory).
pub(crate) fn covers(rule: &PermissionRule, call: &ToolCall<'_>, ctx: &Context<'_>) -> bool {
    let spec = rule.spec();
    let on = |path: &Cow<'_, str>| match spec {
        Spec::Any => true,
        Spec::Path(anchor, glob) => path_matches(*anchor, glob, &ctx.absolute(path), ctx),
        Spec::Prefix(_) | Spec::Exact(_) => false,
    };
    match (rule.tool(), &call.act) {
        (RuleTool::File(named), Act::Files(tool, paths)) => {
            named.covers(*tool) && (*spec == Spec::Any || paths.iter().any(on))
        }
        (RuleTool::File(named), Act::Undeclared(paths)) => {
            matches!(named, FileTool::Read | FileTool::Edit | FileTool::Write) && paths.iter().any(on)
        }
        (RuleTool::File(_), Act::Command(_) | Act::Other(_)) => false,
        (RuleTool::Named(named), Act::Command(line)) => {
            named == call.tool
                && match spec {
                    Spec::Any => true,
                    Spec::Prefix(words) => starts_with(line, words),
                    Spec::Exact(s) => line.text.trim() == s,
                    Spec::Path(..) => false,
                }
        }
        (RuleTool::Named(named), act) => {
            let arg = if let Act::Other(arg) = act { *arg } else { None };
            let tool_ok =
                named == call.tool || call.tool.strip_prefix(named.as_str()).is_some_and(|r| r.starts_with("__"));
            tool_ok
                && match spec {
                    Spec::Any => true,
                    Spec::Exact(s) => arg == Some(s.as_str()),
                    Spec::Prefix(words) => arg.is_some_and(|a| a.split_whitespace().take(words.len()).eq(words)),
                    Spec::Path(..) => false,
                }
        }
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

fn path_matches(anchor: Anchor, glob: &Glob, abs: &Path, ctx: &Context<'_>) -> bool {
    let text = |p: &Path| p.to_string_lossy().replace('\\', "/");
    let rel = abs.strip_prefix(ctx.root).ok().map(text);
    let abs_s = text(abs);
    let abs_s = abs_s.trim_start_matches('/');
    match anchor {
        Anchor::Anywhere => rel.is_some_and(|r| glob.is_match(&r)) || glob.is_match(abs_s),
        Anchor::Root => rel.is_some_and(|r| glob.is_match(&r)),
        Anchor::Home => ctx.home.and_then(|h| abs.strip_prefix(h).ok()).is_some_and(|r| glob.is_match(&text(r))),
        Anchor::Absolute => glob.is_match(abs_s),
    }
}
