//! What a tool file says release by release (spec 06): the releases it changes at, and what the words of its operations
//! name on each.

use std::borrow::Cow;
use std::collections::BTreeSet;

use forge_core::template::{TemplateError, only};
use indexmap::IndexMap;
use strum::VariantArray;

use crate::issues::{FileRef, ptr};
use crate::load::Ctx;
use crate::model::support::{Asked, EnvironmentValue};
use crate::model::tool_ops::Word;
use crate::wire::{OneOrMany, tool as wt};

/// Each release something of the tool changes at has its changelog in `releases.sources`, where it is written (06.33).
pub(super) fn check_releases(w: &wt::ToolFile, file: &FileRef, ctx: &mut Ctx<'_>) {
    let Some(releases) = &w.releases else { return };
    if releases.sources.is_empty() {
        if releases.migration.changes().next().is_some() {
            let why = "a move goes to the newest release of `sources`: it is written beside `migration` (05.107)";
            ctx.issues.error(file, "/releases/migration", why);
        }
        return;
    }
    let ops =
        w.operations.iter().flatten().flat_map(|(name, op)| {
            op.args.changes().map(move |(from, _)| (ptr(&ptr("/operations", name), "args"), from))
        });
    let config = w.config.iter().flat_map(|c| c.changes().map(|(from, _)| ("/config".to_owned(), from)));
    let migration = releases.migration.changes().map(|(from, _)| ("/releases/migration".to_owned(), from));
    let changes = ops.chain(config).chain(migration).filter_map(|(at, from)| Some((at, from?)));
    for (at, from) in changes.filter(|(_, from)| !releases.sources.contains_key(from)) {
        ctx.issues.error(file, ptr(&at, from), format!("releases.sources says no changelog for {from} (06.33)"));
    }
}

/// What every run of an operation has: its scratch directory, a cache in it, the directory it runs from, and the
/// calling rule's state directory (04.131).
const OF_THE_RUN: &[&str] = &["scratch", "cache", "dir", "state_dir"];

/// 06.38: every placeholder of an operation's words is a call's, the run's or a value of the tool; and its words name
/// the same things of a call on every release.
pub(super) fn check_templates(w: &wt::ToolFile, file: &FileRef, ctx: &mut Ctx<'_>) {
    let of_the_run: Vec<String> =
        OF_THE_RUN.iter().map(|&n| n.to_owned()).chain(value_names(w.values.as_ref())).collect();
    for (name, op) in w.operations.iter().flatten() {
        let mut asked: Option<BTreeSet<Cow<'_, str>>> = None;
        for (from, words) in op.args.changes().filter_map(|(from, words)| Some((from, words?))) {
            let p = ptr(&ptr("/operations", name), "args");
            let p = from.map_or(p.clone(), |v| ptr(&p, v));
            for (i, word) in words.iter().enumerate() {
                for n in word.names().iter().filter(|n| !of_a_call(n) && !of_the_run.iter().any(|k| k == *n)) {
                    let takes = OF_A_CALL.iter().copied().chain(of_the_run.iter().map(String::as_str));
                    ctx.issues.error(file, ptr(&p, i), refused(n, takes));
                }
            }
            let of_call: BTreeSet<_> = words.iter().flat_map(Word::names).filter(|n| of_a_call(n)).collect();
            if asked.get_or_insert_with(|| of_call.clone()) != &of_call {
                let why = format!("{name} does not take from a call what it takes on its other releases (06.38)");
                ctx.issues.error(file, p, why);
            }
        }
    }
}

/// The values of its unit a template of the tool may name (06.150), given the tool file's `values`: its environment's,
/// and those.
pub(super) fn value_names(values: Option<&IndexMap<String, OneOrMany<Asked>>>) -> Vec<String> {
    let of_environment = EnvironmentValue::VARIANTS.iter().map(|v| v.name());
    of_environment.chain(values.into_iter().flat_map(IndexMap::keys).cloned()).collect()
}

/// What is said of the placeholder `name` where only those of `takes` stand.
pub(crate) fn refused<'n>(name: &str, takes: impl IntoIterator<Item = &'n str>) -> String {
    let takes: Vec<&str> = takes.into_iter().collect();
    TemplateError { name: name.to_owned(), reason: only(&takes) }.to_string()
}

/// What a call gives: its arguments, those after them, its files, the base.
const OF_A_CALL: &[&str] = &["1", "args", "file", "files", "base"];

/// Whether the placeholder `n` is what a call gives ([`OF_A_CALL`], `{2}` as `{1}`).
fn of_a_call(n: &str) -> bool {
    OF_A_CALL.contains(&n) || n.parse::<u32>().is_ok_and(|k| k >= 1)
}
