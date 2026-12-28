//! How a permission rule (`Tool` or `Tool(specifier)`, [`PermissionRule`]) covers a call, as Claude Code decides it
//! (spec 04.96), so the hook can decide it itself, with a reason, and the tests of those Claude Code decides
//! (`via: settings`) can be judged. A command tool's `prefix:*` covers a command line one of whose simple commands, at one of its command
//! positions, starts with the words of `prefix` (04.94: the line as the command models parse it).

use std::path::{Path, PathBuf};

use forge_core::glob::{Glob, list_matches};
use forge_packs::model::guard::{CallFiles, Touches};
use forge_packs::model::permission::{
    Decision, FilePlace, FileRule, FileTool, PathStart, PermissionRule, RuleTool, Spec,
};

use crate::context::Context;
use crate::line::Line;
use crate::repeated::ToolCall;
use crate::touch::{Act, Deed, File, Named, Touch};

/// What a call told by a policy is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AskedFor {
    /// To be decided so.
    Decision(Decision),
    /// To be counted, or to restart the counts (04.123).
    Count,
}

/// Whether `rule` covers `call`: when it is counted, by the tool's name alone.
pub(crate) fn covers(rule: &PermissionRule, asked: AskedFor, call: &ToolCall<'_>, ctx: &Context<'_>) -> bool {
    let spec = rule.spec();
    let named = match rule.tool() {
        RuleTool::File(tool) if asked == AskedFor::Count => return call.tool == tool.to_string(),
        RuleTool::File(tool) => return covers_file(*tool, spec, asked, call.act, ctx),
        RuleTool::Named(named) => named,
    };
    if let Deed::Command(line) = call.act.deed {
        return named.matches(call.tool)
            && match spec {
                Spec::Any => true,
                Spec::Prefix(words) => starts_with(line, words),
                Spec::Exact(s) => line.text.trim() == s,
                Spec::Path(..) => false,
            };
    }
    let arg = if let Deed::Other(arg) = call.act.deed { arg } else { None };
    let server = call.tool.match_indices("__").any(|(end, _)| named.matches(&call.tool[..end]));
    (named.matches(call.tool) || server)
        && match spec {
            Spec::Any => true,
            Spec::Exact(s) => arg == Some(s.as_str()),
            Spec::Prefix(words) => arg.is_some_and(|a| a.split_whitespace().take(words.len()).eq(words)),
            Spec::Path(..) => false,
        }
}

/// Whether `touch` is what `touches` says of a file: in a `deny`, a change of a file whose reading is refused too (04.96).
fn is_touched(touch: Touch, touches: Touches, asked: AskedFor) -> bool {
    match touches {
        Touches::Read => touch.may_read() || asked == AskedFor::Decision(Decision::Deny),
        Touches::Edit => touch.may_change(),
        Touches::Write => touch == Touch::Writes,
    }
}

/// Whether a rule on `tool` covers what `act` does to a file `spec` names: `Read` a call that reads it, `Edit` one that
/// changes it, `Write` one that writes it whole, another its own tool (04.96). A server's tool that may do anything reads
/// and edits it (04.97).
fn covers_file(tool: FileTool, spec: &Spec, asked: AskedFor, act: &Act<'_>, ctx: &Context<'_>) -> bool {
    let does = |touch: Touch| match tool {
        FileTool::Read => is_touched(touch, Touches::Read, asked),
        FileTool::Edit => is_touched(touch, Touches::Edit, asked),
        FileTool::Write => is_touched(touch, Touches::Write, asked),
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
        Spec::Prefix(_) | Spec::Exact(_) => false,
    }
}

/// Whether a file of `act` that `named` takes is one of `files`, any of them (04.96, 04.123). Counted, files made only of
/// roles that hold no file here are none.
pub(crate) fn touches_one(
    files: &[CallFiles],
    act: &Act<'_>,
    asked: AskedFor,
    ctx: &Context<'_>,
    named: impl Fn(&File) -> bool,
) -> bool {
    let empty = |file: &FileRule| matches!(file.place(), FilePlace::Role { role, .. } if ctx.world.role_is_empty(role));
    let known = files.iter().filter(|of| asked != AskedFor::Count || !of.files.iter().all(empty)).collect::<Vec<_>>();
    act.files.iter().filter(|file| named(file)).any(|file| {
        let one_of = |of: &&CallFiles| {
            let at = |p: &PathBuf| list_matches(&of.files, FileRule::polarity, |rule| is_at(rule, p, ctx));
            is_touched(file.touch, of.touches, asked) && file.places.iter().any(at)
        };
        known.iter().any(one_of)
    })
}

/// Whether the file at `path` (absolute, normalised) is one `rule` names.
fn is_at(rule: &FileRule, path: &Path, ctx: &Context<'_>) -> bool {
    match rule.place() {
        FilePlace::Path(start, glob) => path_matches(*start, glob, path, ctx),
        FilePlace::Role { role, within } => {
            // outside the project, by its absolute path: a pattern at any depth holds there
            let path = text(path.strip_prefix(ctx.root).unwrap_or(path));
            ctx.world.has_role(&path, role) && within.as_ref().is_none_or(|glob| glob.is_match(&path))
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
