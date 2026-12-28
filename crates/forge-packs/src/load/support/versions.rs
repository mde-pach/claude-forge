//! A tool's operations and their templates, and the releases it changes at (spec 06).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use indexmap::IndexMap;

use crate::ids::OpName;
use crate::issues::ptr;
use crate::load::Ctx;
use crate::model::support::{Asked, ENVIRONMENT_VALUE, Formats, Operation};
use crate::model::tool_findings::{Findings, FindingsOf, Prepared};
use crate::model::tool_ops::Word;
use crate::wire::{OneOrMany, tool as wt};
use forge_core::keypath::text;

/// The operation `name` written at `pointer`, when the tool declares it (06.41).
pub(super) fn declared_op(
    name: &str,
    operations: &BTreeMap<OpName, Operation>,
    file: &crate::issues::FileRef,
    pointer: String,
    ctx: &mut Ctx<'_>,
) -> Option<OpName> {
    let declared = operations.get_key_value(name).map(|(op, _)| op.clone());
    if declared.is_none() {
        ctx.issues.error(file, pointer, format!("the operation {name} is not declared in operations"));
    }
    declared
}

/// The operations; 06.148: a formatting operation reads standard input and takes one file, and a tool has
/// at most one.
#[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
pub(super) fn operations(
    w: &wt::ToolFile,
    file: &crate::issues::FileRef,
    ctx: &mut Ctx<'_>,
) -> BTreeMap<OpName, Operation> {
    let mut operations = BTreeMap::new();
    for (name, op) in w.operations.iter().flatten() {
        let p = ptr("/operations", name);
        let Ok(n) = OpName::parse(name).map_err(|e| ctx.issues.error(file, p.clone(), e.to_string())) else {
            continue;
        };
        let mut operation = op.clone();
        for (name, prepared) in &mut operation.prepares {
            if let Prepared::Data(d) = prepared
                && let Some(entry) = ctx.data_entry(&d.data, file, ptr(&ptr(&ptr(&p, "prepares"), name), "data"))
            {
                d.text =
                    ctx.names.data.get(entry.data()).and_then(|all| all.get(entry.key())).map(text).unwrap_or_default();
            }
        }
        if let Some(FindingsOf::Own(findings)) = &operation.findings_of {
            for (at, why) in findings.wrong() {
                ctx.issues.error(file, format!("{p}/findings{at}"), why);
            }
            operation.findings = Some(Arc::new((**findings).clone()));
        }
        if operation.args.changes().next().is_none() && operation.served.is_none() {
            let why = "it says no words: `args`, or `served` where only the tool's server can answer (06.38)";
            ctx.issues.error(file, p.clone(), why);
        }
        if let Some(formats) = operation.formats {
            let why = if formats == Formats::Stdin && !operation.takes_a_file() {
                Some("an operation that formats what it reads on its standard input takes one file (`{file}`)")
            } else if operations.values().any(|o: &Operation| o.formats == Some(formats)) {
                Some("a tool has one operation for each part of formatting: another one says the same")
            } else {
                None
            };
            if let Some(why) = why {
                ctx.issues.error(file, ptr(&p, "formats"), why);
            }
        }
        if let Some(manifest) = operation.in_each_project() {
            let p = ptr(&p, "in_each");
            if !ctx.names.package_manifests.contains(manifest) {
                let why = format!(
                    "{manifest} is neither `file`, `directory` nor a package manifest: no ecosystem lists it in \
                     `workspaces.units`"
                );
                ctx.issues.error(file, p, why);
            } else if operation.reads_files() || !operation.reads.is_empty() {
                let why = "an operation run in each project is given no files: no {file}, {files}, `reads` or `copies` \
                           (06.168)";
                ctx.issues.error(file, p, why);
            }
        }
        operations.insert(n, operation);
    }
    let own = |name: &str| operations.get(name).and_then(|o: &Operation| o.findings.clone());
    let shared: Vec<(OpName, String, Option<Arc<Findings>>)> = operations
        .iter()
        .filter_map(|(n, o)| match &o.findings_of {
            Some(FindingsOf::As(name)) => Some((n.clone(), name.clone(), own(name))),
            _ => None,
        })
        .collect();
    for (n, name, findings) in shared {
        if findings.is_none() {
            let why = format!("the operation {name} says no findings of its own (06.75)");
            ctx.issues.error(file, format!("/operations/{n}/findings"), why);
        }
        if let Some(operation) = operations.get_mut(&n) {
            operation.findings = findings;
        }
    }
    operations
}

/// Each release something of the tool changes at has its changelog in `releases.sources`, where it is written (06.33).
pub(super) fn check_releases(w: &wt::ToolFile, file: &crate::issues::FileRef, ctx: &mut Ctx<'_>) {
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

/// What every run of an operation has: its scratch directory, a cache in it, the directory it runs from, and the calling
/// rule's state directory (04.131).
const OF_THE_RUN: &[&str] = &["scratch", "cache", "dir", "state_dir"];

/// 06.38: every placeholder of an operation's words is a call's, the run's or a value of the tool; and its words name
/// the same things of a call on every release.
pub(super) fn check_templates(w: &wt::ToolFile, file: &crate::issues::FileRef, ctx: &mut Ctx<'_>) {
    for (name, op) in w.operations.iter().flatten() {
        let mut asked: Option<BTreeSet<Cow<'_, str>>> = None;
        for (from, words) in op.args.changes().filter_map(|(from, words)| Some((from, words?))) {
            let p = ptr(&ptr("/operations", name), "args");
            let p = from.map_or(p.clone(), |v| ptr(&p, v));
            let names: BTreeSet<Cow<'_, str>> = words.iter().flat_map(Word::names).collect();
            let known = |n: &str| of_a_call(n) || is_value(n, w.values.as_ref()) || OF_THE_RUN.contains(&n);
            for n in names.iter().filter(|n| !known(n)) {
                let why = format!("{{{n}}} is not declared by the operation {name} (06.38)");
                ctx.issues.error(file, p.clone(), why);
            }
            let of_call: BTreeSet<_> = names.into_iter().filter(|n| of_a_call(n)).collect();
            if asked.get_or_insert_with(|| of_call.clone()) != &of_call {
                let why = format!("{name} does not take from a call what it takes on its other releases (06.38)");
                ctx.issues.error(file, p, why);
            }
        }
    }
}

/// Whether a template of the tool may name `name` as a value of its unit (06.150), given the tool file's `values`.
pub(super) fn is_value(name: &str, values: Option<&IndexMap<String, OneOrMany<Asked>>>) -> bool {
    name.starts_with(ENVIRONMENT_VALUE) || values.is_some_and(|v| v.contains_key(name))
}

/// Whether the placeholder `n` is what a call gives: its arguments, its files, the base.
fn of_a_call(n: &str) -> bool {
    matches!(n, "args" | "file" | "files" | "base") || n.parse::<u32>().is_ok_and(|k| k >= 1)
}
