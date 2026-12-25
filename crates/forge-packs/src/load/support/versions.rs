//! A tool's operations and their templates, and the releases it changes at (spec 06).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use indexmap::IndexMap;

use super::tool::reader;
use crate::ids::OpName;
use crate::issues::ptr;
use crate::load::Ctx;
use crate::model::support::{ENVIRONMENT_VALUE, Operation, Provided};
use crate::model::tool_ops::Word;
use crate::model::tool_reader::{Reader, ReportFile};
use crate::wire::tool as wt;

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
        if let Some(r) = &mut operation.read {
            reader(r, &ptr(&p, "read"), file, ctx);
        }
        if operation.formats && !(operation.stdin && operation.takes_a_file()) {
            ctx.issues.error(
                file,
                ptr(&p, "formats"),
                "an operation that formats reads standard input and takes one file (`stdin: true`, `{file}`)",
            );
        } else if operation.formats && operations.values().any(|o: &Operation| o.formats) {
            ctx.issues.error(file, ptr(&p, "formats"), "a tool has one operation that formats");
        }
        operations.insert(n, operation);
    }
    operations
}

/// Each release something of the tool changes at has its changelog in `releases.sources` (06.33).
pub(super) fn check_releases(w: &wt::ToolFile, file: &crate::issues::FileRef, ctx: &mut Ctx<'_>) {
    let Some(releases) = &w.releases else { return };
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

/// The placeholder names a reader declares for its operation's template (06.38): its `writes`, `{report}` when it
/// reads a report, and the run's `{scratch}`, `{cache}` and `{dir}`.
const READER_NAMES: &[&str] = &["scratch", "cache", "dir"];

/// 06.38: every placeholder of an operation's words is a call's, a value of the tool or of its reader; and its words name
/// the same things of a call on every release.
pub(super) fn check_templates(w: &wt::ToolFile, file: &crate::issues::FileRef, ctx: &mut Ctx<'_>) {
    for (name, op) in w.operations.iter().flatten() {
        let mut asked: Option<BTreeSet<Cow<'_, str>>> = None;
        for (from, words) in op.args.changes().filter_map(|(from, words)| Some((from, words?))) {
            let p = ptr(&ptr("/operations", name), "args");
            let p = from.map_or(p.clone(), |v| ptr(&p, v));
            let names: BTreeSet<Cow<'_, str>> = words.iter().flat_map(Word::names).collect();
            // `state_dir`: the calling rule's state directory (04.131)
            let of_the_run = |n: &str| n == "state_dir" || of_a_reader(n, op.read.as_ref());
            let known = |n: &str| of_a_call(n) || is_value(n, w.provided.as_ref()) || of_the_run(n);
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

/// Whether a template of the tool may name `name` as a value of its unit (06.150), given what the tool file provides.
pub(super) fn is_value(name: &str, provided: Option<&IndexMap<String, Provided>>) -> bool {
    name.starts_with(ENVIRONMENT_VALUE) || provided.is_some_and(|p| p.contains_key(name))
}

/// Whether the placeholder `n` is what a call gives: its arguments, its files, the base.
fn of_a_call(n: &str) -> bool {
    matches!(n, "args" | "file" | "files" | "base") || n.parse::<u32>().is_ok_and(|k| k >= 1)
}

/// Whether the placeholder `n` is declared by the operation's reader.
fn of_a_reader(n: &str, reader: Option<&Reader>) -> bool {
    reader.is_some_and(|r| match n {
        "report" => r.report != ReportFile::Output,
        n => READER_NAMES.contains(&n) || r.writes_file.contains_key(n),
    })
}
