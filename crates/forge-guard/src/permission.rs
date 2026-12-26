//! How a permission rule (`Tool` or `Tool(specifier)`, [`PermissionRule`]) covers a call, as Claude Code decides it
//! (spec 04.96), so the hook can decide it itself, with a reason, and the tests of those Claude Code decides
//! (`via: settings`) can be judged. A command tool's `prefix:*` covers a command line one of whose simple commands, at one of its command
//! positions, starts with the words of `prefix` (04.94: the line as the command models parse it).

use std::path::Path;

use forge_core::glob::Glob;
use forge_packs::model::permission::{Decision, FileTool, PathStart, PermissionRule, RuleTool, Spec};

use crate::context::Context;
use crate::line::Line;
use crate::repeated::ToolCall;
use crate::touch::{Act, Deed, File, Named, Touch};

/// Whether `rule`, which decides `decision`, covers `call`.
pub(crate) fn covers(rule: &PermissionRule, decision: Decision, call: &ToolCall<'_>, ctx: &Context<'_>) -> bool {
    let spec = rule.spec();
    let named = match rule.tool() {
        RuleTool::File(tool) => return covers_file(*tool, spec, decision, call.act, ctx),
        RuleTool::Named(named) => named,
    };
    if let Deed::Command(line) = call.act.deed {
        return named == call.tool
            && match spec {
                Spec::Any => true,
                Spec::Prefix(words) => starts_with(line, words),
                Spec::Exact(s) => line.text.trim() == s,
                Spec::Path(..) | Spec::Role(_) => false,
            };
    }
    let arg = if let Deed::Other(arg) = call.act.deed { arg } else { None };
    let tool_ok = named == call.tool || call.tool.strip_prefix(named.as_str()).is_some_and(|r| r.starts_with("__"));
    tool_ok
        && match spec {
            Spec::Any => true,
            Spec::Exact(s) => arg == Some(s.as_str()),
            Spec::Prefix(words) => arg.is_some_and(|a| a.split_whitespace().take(words.len()).eq(words)),
            Spec::Path(..) | Spec::Role(_) => false,
        }
}

/// Whether a rule on `tool` covers what `act` does to a file `spec` names: `Read` a call that reads it (a deny, one that
/// changes it too), `Edit` one that changes it, `Write` one that writes it whole, another its own tool (04.96). A server's
/// tool that may do anything reads and edits it (04.97). A file a command only names as a word is an entry on that command's to
/// judge.
fn covers_file(tool: FileTool, spec: &Spec, decision: Decision, act: &Act<'_>, ctx: &Context<'_>) -> bool {
    let does = |touch: Touch| match tool {
        FileTool::Read => touch.may_read() || decision == Decision::Deny,
        FileTool::Edit => touch.may_change(),
        FileTool::Write => touch == Touch::Writes,
        FileTool::NotebookEdit | FileTool::Grep | FileTool::Glob => {
            matches!(act.deed, Deed::Tool(made) | Deed::Served(Some(made)) if made == tool)
        }
    };
    let there = |file: &File, start: PathStart, glob: &Glob| {
        file.named == Named::File && does(file.touch) && file.places.iter().any(|p| path_matches(start, glob, p, ctx))
    };
    match spec {
        Spec::Any => act.touches().into_iter().any(does),
        Spec::Path(start, glob) => act.files.iter().any(|file| there(file, *start, glob)),
        Spec::Role(role) => act.files.iter().any(|file| {
            // outside the project, by its absolute path: a pattern at any depth holds there
            let holds = |p: &Path| ctx.world.has_role(&text(p.strip_prefix(ctx.root).unwrap_or(p)), role);
            file.named == Named::File && does(file.touch) && file.places.iter().any(|p| holds(p))
        }),
        Spec::Prefix(_) | Spec::Exact(_) => false,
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

/// `path` as a pattern reads it.
fn text(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn path_matches(start: PathStart, glob: &Glob, abs: &Path, ctx: &Context<'_>) -> bool {
    let rel = abs.strip_prefix(ctx.root).ok().map(text);
    let abs_s = text(abs);
    let abs_s = abs_s.trim_start_matches('/');
    match start {
        PathStart::Anywhere => rel.is_some_and(|r| glob.is_match(&r)) || glob.is_match(abs_s),
        PathStart::Root => rel.is_some_and(|r| glob.is_match(&r)),
        PathStart::Home => ctx.home.and_then(|h| abs.strip_prefix(h).ok()).is_some_and(|r| glob.is_match(&text(r))),
        PathStart::Absolute => glob.is_match(abs_s),
    }
}
