//! A tool's operations (spec 06 `operations`): each with what it names put in, and what is wrong in it.

use std::collections::BTreeMap;
use std::sync::Arc;

use forge_core::keypath::text;

use crate::ids::OpName;
use crate::issues::{FileRef, ptr};
use crate::load::Ctx;
use crate::model::support::{Formats, InEach, Operation};
use crate::model::tool_findings::{Findings, FindingsOf, Prepared};
use crate::model::tool_ops::{CONFIG, Word};
use crate::model::tool_release::ByRelease;
use crate::wire::tool as wt;

/// The operation `name` written at `pointer`, when the tool declares it (06.41).
pub(super) fn declared_op(
    name: &str,
    operations: &BTreeMap<OpName, Operation>,
    file: &FileRef,
    pointer: String,
    ctx: &mut Ctx<'_>,
) -> Option<OpName> {
    let declared = operations.get_key_value(name).map(|(op, _)| op.clone());
    if declared.is_none() {
        ctx.issues.error(file, pointer, format!("the operation {name} is not declared in operations"));
    }
    declared
}

/// The operations of the tool file `w`.
#[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
pub(super) fn operations(w: &wt::ToolFile, file: &FileRef, ctx: &mut Ctx<'_>) -> BTreeMap<OpName, Operation> {
    let mut operations = BTreeMap::new();
    for (name, written) in w.operations.iter().flatten() {
        let p = ptr("/operations", name);
        let n = match OpName::parse(name) {
            Ok(n) => n,
            Err(e) => {
                ctx.issues.error(file, p, e.to_string());
                continue;
            }
        };
        let operation = filled(written.clone(), file, &p, ctx);
        for (at, why) in wrong(&operation, w, &operations) {
            ctx.issues.error(file, format!("{p}{at}"), why);
        }
        operations.insert(n, operation);
    }
    share_findings(&mut operations, file, ctx);
    for (n, operation) in operations.iter().filter(|(_, o)| !o.select.is_empty()) {
        if operation.findings.as_ref().is_some_and(|findings| !findings.reads_codes()) {
            let why = "its findings have no `code`: nothing says which rule each is of (06.173)";
            ctx.issues.error(file, format!("/operations/{n}/select"), why);
        }
    }
    operations
}

/// `operation`, written at `p`, with the data its files hold and its own findings.
fn filled(mut operation: Operation, file: &FileRef, p: &str, ctx: &mut Ctx<'_>) -> Operation {
    for (name, prepared) in &mut operation.prepares {
        let Prepared::Data(d) = prepared else { continue };
        let at = ptr(&ptr(&ptr(p, "prepares"), name), "data");
        if let Some(entry) = ctx.data_entry(&d.data, file, at) {
            let value = ctx.names.data.get(entry.data()).and_then(|all| all.get(entry.key()));
            d.text = value.map(text).unwrap_or_default();
        }
    }
    if let Some(FindingsOf::Own(findings)) = &operation.findings_of {
        operation.findings = Some(Arc::new(ctx.findings(findings, file, &ptr(p, "findings"))));
    }
    operation
}

/// What is wrong in `operation`, one of the tool file `w` that comes after those of `before`, each with where it is
/// written in it.
fn wrong(operation: &Operation, w: &wt::ToolFile, before: &BTreeMap<OpName, Operation>) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    if let Some(program) = &operation.program
        && !w.programs.iter().flatten().any(|p| p == program)
    {
        out.push(("/program", format!("{program} is none of the tool's `programs` (06.172)")));
    }
    if !operation.select.is_empty() {
        out.extend(misselected(operation, w).map(|why| ("/select", why.to_owned())));
    }
    out.extend(operation.args.values().flatten().filter_map(|word| Some(("/args", missing(word, operation, w)?))));
    if operation.args.changes().next().is_none() && operation.served.is_none() {
        let why = "it says no words: `args`, or `served` where only the tool's server can answer (06.38)";
        out.push(("", why.to_owned()));
    }
    out.extend(misformats(operation, before).map(|why| ("/formats", why.to_owned())));
    let given_files = operation.reads_files() || !operation.reads.is_empty();
    if given_files && matches!(operation.in_each, Some(InEach::Holding(_))) {
        let why = "an operation run in each project is given no files: no {file}, {files}, `reads` or `copies` \
                   (06.168)";
        out.push(("/in_each", why.to_owned()));
    }
    out
}

/// Why the words of `select` do not switch the tool's codes on.
fn misselected(operation: &Operation, w: &wt::ToolFile) -> impl Iterator<Item = &'static str> {
    let names_codes = operation.select.iter().any(|word| word.holes().next().is_some());
    let in_config = w.config.iter().flat_map(ByRelease::values).any(|config| !config.codes.is_empty());
    let unnamed = (!names_codes).then_some("it names no `{codes}` (06.173)");
    let twice =
        in_config.then_some("the tool's codes are switched on in one place: `config.codes`, or `select` (06.173)");
    unnamed.into_iter().chain(twice)
}

/// Why `word`, the project's file or else Forge's, stands for one there is not.
fn missing(word: &Word, operation: &Operation, w: &wt::ToolFile) -> Option<String> {
    let Word::Theirs { names, ours } = word else { return None };
    if !operation.prepares.contains_key(ours) {
        return Some(format!("{ours} is none of the files it `prepares` (06.178)"));
    }
    let no_config = w.config.is_none() && names.iter().any(|name| name == CONFIG);
    no_config.then(|| "the tool says no `config` (06.178)".to_owned())
}

/// 06.148: a formatting operation that reads standard input takes one file, and a tool has at most one for each part of
/// formatting.
fn misformats(operation: &Operation, before: &BTreeMap<OpName, Operation>) -> Option<&'static str> {
    let formats = operation.formats?;
    if formats == Formats::Stdin && !operation.takes_a_file() {
        return Some("an operation that formats what it reads on its standard input takes one file (`{file}`)");
    }
    let twice = before.values().any(|o| o.formats == Some(formats));
    twice.then_some("a tool has one operation for each part of formatting: another one says the same")
}

/// Gives each operation that reads its findings as another one does (06.75) that one's.
fn share_findings(operations: &mut BTreeMap<OpName, Operation>, file: &FileRef, ctx: &mut Ctx<'_>) {
    let own = |name: &str| operations.get(name).and_then(|o| o.findings.clone());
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
}
