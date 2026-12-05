//! `pre-turn-changes` (spec 04.115): a command whose pathspecs reach a path that had uncommitted changes when the
//! turn opened. With no turn snapshot, or paths that cannot be known, it finds the command with no detail.

use super::Inputs;
use crate::context::TurnChanges;
use crate::line::{Args, Call, SimpleCommand, normalize};
use crate::model::OptionClass;

/// What a command discards: the repository-relative paths its pathspecs name ("" is the whole repository). The
/// command is the first position whose model knows its subcommand; its directory options move where it runs, its
/// subcommand's `leading` positionals come before the paths. `None` when that cannot be known (an unknown
/// directory, a `files_from` option, a path outside the repository).
fn discarded(cmd: &SimpleCommand, inputs: &Inputs<'_>) -> Option<Vec<String>> {
    let ctx = inputs.ctx;
    let call = cmd.positions.iter().find_map(|&i| {
        Call::at(inputs.models, &cmd.words, i, &cmd.dir, ctx.home).filter(|c| c.sub.is_some())
    })?;
    let sub = call.subcommand()?;
    let dir = call.dir.known()?.to_path_buf();
    let words = &cmd.words[call.rest.min(cmd.words.len())..];
    let args = Args::read(words, |o| sub.options.takes_value(o));
    if args
        .options
        .iter()
        .any(|(o, _)| sub.options.is(OptionClass::FilesFrom, o))
    {
        return None;
    }
    let specs: Vec<&str> = match words.iter().position(|w| w.text == "--") {
        Some(i) => words[i + 1..].iter().map(|w| w.text.as_str()).collect(),
        None => {
            let rest = &args.positionals;
            if rest.len() > sub.leading {
                rest[sub.leading..].to_vec()
            } else {
                rest.clone()
            }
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
        // a glob: the directory before its first wildcard
        let literal = match spec.find(['*', '?', '[']) {
            Some(i) => spec[..i].rsplit_once('/').map_or("", |(d, _)| d),
            None => spec,
        };
        let abs = normalize(&dir.join(literal));
        let rel = abs.strip_prefix(&root).ok()?;
        out.push(rel.to_string_lossy().into_owned());
    }
    Some(out)
}

/// Whether `path` is `spec` or below it ("" is everything).
fn covers(spec: &str, path: &str) -> bool {
    spec.is_empty()
        || path == spec
        || path
            .strip_prefix(spec)
            .is_some_and(|rest| rest.starts_with('/'))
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
        if let Some(p) = before.iter().find(|p| specs.iter().any(|s| covers(s, p))) {
            return Some(Some(format!(
                "{p} has uncommitted changes from before this task, which this would discard"
            )));
        }
    }
    None
}
