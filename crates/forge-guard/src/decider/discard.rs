//! `pre-turn-changes` (spec 04.115): a command whose pathspecs reach a path that had uncommitted changes when the
//! turn opened. With no turn snapshot, or paths that cannot be known, it finds the command with no detail.

use super::Inputs;
use crate::context::TurnChanges;
use crate::line::args::Args;
use crate::line::{Call, SimpleCommand};
use crate::model::OptionKind;
use forge_core::relpath::normalize_lexically as normalize;

/// What a command discards: the repository-relative paths its pathspecs name ("" is the whole repository). The
/// command is the first position whose model knows its subcommand; its directory options move where it runs, its
/// subcommand's operands say how many words come before the paths. `None` when that cannot be known (an unknown
/// directory, a `<paths-file>` option, a path outside the repository).
fn discarded(cmd: &SimpleCommand, inputs: &Inputs<'_>) -> Option<Vec<String>> {
    let ctx = inputs.ctx;
    let call =
        cmd.positions.iter().find_map(|&i| Call::at(inputs.models, &cmd.words, i).filter(|c| c.sub.is_some()))?;
    let sub = call.subcommand()?;
    let dir = call.runs_in(&cmd.words, cmd.dirs.likely(), ctx.home);
    let dir = dir.known()?;
    let words = &cmd.words[call.rest.min(cmd.words.len())..];
    let args = Args::read(words, &sub.options);
    if args.options.iter().any(|o| o.is(&sub.options, OptionKind::PathsFile)) {
        return None;
    }
    let specs: Vec<&str> = match words.iter().position(|w| w.text == "--") {
        Some(i) => words[i + 1..].iter().map(|w| w.text.as_str()).collect(),
        None => {
            let given = args.options.iter().filter(|o| o.is(&sub.options, OptionKind::FirstOperand)).count();
            let (rest, before) = (&args.positionals, sub.operands.values().saturating_sub(given));
            if rest.len() > before { rest[before..].to_vec() } else { rest.clone() }
        }
    };
    let root = normalize(ctx.root);
    let mut out = Vec::new();
    for spec in specs {
        // pathspec magic (`:/`, `:(glob)…`): the whole repository
        if spec.starts_with(':') {
            out.push(String::new());
            continue;
        }
        // a glob, which git reads, in its own dialect (no braces): the directory before its first wildcard
        let literal = match spec.find(['*', '?', '[']) {
            Some(i) => forge_core::relpath::dir_of(&spec[..i]),
            None => spec,
        };
        let abs = normalize(&dir.join(literal));
        let rel = abs.strip_prefix(&root).ok()?;
        out.push(rel.to_string_lossy().into_owned());
    }
    Some(out)
}

/// `Some(detail)`: found (`None` detail when the turn or the paths are not known); `None`: nothing from before the
/// turn is discarded.
pub(super) fn decide(inputs: &Inputs<'_>) -> Option<Option<String>> {
    let TurnChanges::Known(before) = inputs.ctx.world.turn_changes() else {
        return Some(None);
    };
    for cmd in inputs.commands {
        let Some(specs) = discarded(cmd, inputs) else {
            return Some(None);
        };
        if let Some(p) = before.iter().find(|p| specs.iter().any(|s| forge_core::relpath::under(s, p))) {
            return Some(Some(format!("{p} has uncommitted changes from before this task, which this would discard")));
        }
    }
    None
}
