//! An action (spec 04 `run`, `fix`): a tool's operation, Forge's own code or a shell command, everything it names
//! resolved.

use std::time::Duration;

use forge_core::duration;
use forge_core::template::Template;
use serde::Deserialize as _;
use serde_json::{Map, Value};

use super::Here;
use crate::ids::{FactName, OpName, RoleName, ToolId};
use crate::issues::{FileRef, ptr};
use crate::load::Ctx;
use crate::model::Owner;
use crate::model::code::kind;
use crate::model::items::{Action, Runs, Takes};
use crate::model::shell::{Script, ShellHole};
use crate::model::support::{InEach, Operation};
use crate::model::tool_findings::Exits;
use crate::wire::call::Call;
use crate::wire::rule as wr;

/// An action whose findings are judged, which may take only the new ones.
pub(super) fn judging(a: &wr::Judging, here: &Here<'_>, pointer: &str, ctx: &mut Ctx<'_>) -> Option<Runs> {
    if let Some(call @ Call::Forge(_)) = &a.action.run {
        let of_operation = [("only_new", a.only_new.is_some()), ("new_file", a.new_file.is_some())];
        beside(call, &of_operation, false, (here.file, pointer), ctx);
    }
    let mut runs = runs(&a.action, here, pointer, ctx)?;
    if let Action::Tool { tool, op, takes, .. } = &mut runs.action
        && a.only_new.is_some()
    {
        says_findings((tool, op), here, &ptr(pointer, "run"), ctx);
        takes.only_new = true;
        takes.new_file_advice = a.new_file.is_some();
    }
    Some(runs)
}

/// The action written at `pointer`, and how it runs; `None` when something of it is refused.
pub(super) fn runs(a: &wr::Action, here: &Here<'_>, pointer: &str, ctx: &mut Ctx<'_>) -> Option<Runs> {
    let action = action(a, here, pointer, ctx);
    let timeout = a.timeout.as_ref().map(|text| {
        // what a run may ask (04.76)
        let asked = duration::parse(text).filter(|d| (Duration::from_secs(1)..=Duration::from_secs(600)).contains(d));
        if asked.is_none() {
            let why = format!("{text} is no duration from 1s to 10m (04.76)");
            ctx.issues.error(here.file, ptr(pointer, "timeout"), why);
        }
        asked
    });
    let runs = Runs { action: action?, in_each: a.in_each.clone(), timeout: timeout.flatten() };
    if let Some(why) = misplaced(&runs, here) {
        ctx.issues.error(here.file, ptr(pointer, if a.in_each.is_some() { "in_each" } else { "shell" }), why);
        return None;
    }
    Some(runs)
}

/// What is wrong with what `runs` runs in each of (04.75).
fn misplaced(runs: &Runs, here: &Here<'_>) -> Option<String> {
    let in_each = runs.in_each.as_ref();
    let one_file = in_each == Some(&InEach::File);
    match (&runs.action, in_each) {
        (Action::Function { .. } | Action::Extension { .. }, Some(_)) => Some(
            "Forge's own code is given all its files at once: in_each is of a tool's operation or a shell command"
                .into(),
        ),
        (Action::Shell(script), _) if !one_file && script.text.holes().any(|hole| *hole == ShellHole::File) => {
            Some("{file} is the one file of a run: write `in_each: file` beside shell, or {files}".into())
        }
        (Action::Tool { tool, op, .. }, Some(asked)) => {
            let op = declared(tool, op, here)?;
            match asked {
                InEach::File | InEach::Directory if !op.reads_files() => {
                    Some(format!("this operation of {tool} is given no files, so it has none to run in each of"))
                }
                InEach::Directory | InEach::Holding(_) if op.takes_a_file() => {
                    Some(format!("this operation of {tool} takes one file: it runs in each `file`"))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// The action written at `pointer`; `None` when something it names does not resolve.
fn action(a: &wr::Action, here: &Here<'_>, pointer: &str, ctx: &mut Ctx<'_>) -> Option<Action> {
    // the schema has `run` or `shell`, each with what goes beside it
    let Some(call) = &a.run else { return shell(a, here, pointer, ctx) };
    let of_operation = [("args", a.args.is_some()), ("codes", a.codes.is_some())];
    beside(call, &of_operation, a.with.is_some(), (here.file, pointer), ctx);
    match call {
        Call::Operation { tool, op } => operation(a, (tool, op), here, pointer, ctx),
        Call::Forge(name) => forge(name, a.with.clone().unwrap_or_default(), here, ptr(pointer, "run"), ctx),
    }
}

/// What stands beside `run` is of what it names: `of_operation`, each a key and whether it is given, of a tool's
/// operation; `with` of Forge's own code.
pub(super) fn beside(
    call: &Call,
    of_operation: &[(&str, bool)],
    with: bool,
    (file, p): (&FileRef, &str),
    ctx: &mut Ctx<'_>,
) {
    match call {
        Call::Forge(_) => {
            for (key, _) in of_operation.iter().filter(|(_, given)| *given) {
                ctx.issues.error(file, ptr(p, key), format!("`{key}` is of a tool's operation (04.68, 05.111)"));
            }
        }
        Call::Operation { .. } if with => {
            ctx.issues.error(file, ptr(p, "with"), "`with` is what `forge/<name>` is given (04.68, 05.111)");
        }
        Call::Operation { .. } => {}
    }
}

/// A tool's operation, with its arguments and which of its findings the rule takes.
fn operation(
    a: &wr::Action,
    (tool, name): (&str, &str),
    here: &Here<'_>,
    pointer: &str,
    ctx: &mut Ctx<'_>,
) -> Option<Action> {
    let at = ptr(pointer, "run");
    let tool = ctx.resolve::<ToolId>(tool, here.file, at.clone())?;
    let op = op(&tool, (name, Some(a.args.as_ref().map_or(0, Vec::len))), here, at.clone(), ctx)?;
    let codes = codes(a, &tool, here, pointer, ctx);
    if codes.is_some() {
        says_findings((&tool, &op), here, &at, ctx);
    }
    let takes = Takes { codes, ..Takes::default() };
    Some(Action::Tool { tool, op, args: a.args.clone().unwrap_or_default(), takes })
}

/// What the file of `tool` says of its operation; `None` for a tool whose own file has issues, reported there.
pub(super) fn declared<'h>(tool: &ToolId, op: &OpName, here: &Here<'h>) -> Option<&'h Operation> {
    here.env.tools.get(tool)?.operations.get(op)
}

/// An operation of which only some findings are taken says findings, or is told which (04.70).
fn says_findings((tool, op): (&ToolId, &OpName), here: &Here<'_>, at: &str, ctx: &mut Ctx<'_>) {
    if declared(tool, op, here).is_some_and(|o| o.findings.is_none() && !o.is_told_codes()) {
        ctx.issues.error(here.file, at, format!("{tool} {op} says no findings to choose from (04.70)"));
    }
}

/// Forge's own code: one of the engine's functions (04.72), else a `check` of a pack (04.71).
fn forge(name: &str, with: Map<String, Value>, here: &Here<'_>, pointer: String, ctx: &mut Ctx<'_>) -> Option<Action> {
    if let Some(function) = ctx.builtin(name, true) {
        return Some(Action::Function { function, with });
    }
    let code = ctx.code_ref::<kind::Check>(name, here.owner, here.file, pointer)?;
    let tools = ctx.code_entry(&code).map(|c| c.tools.clone()).unwrap_or_default();
    let reads = ctx.inventory.check_reads(code.name())?;
    Some(Action::Extension { code, reads, with, tools })
}

/// A shell command, and how what it prints is read.
#[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
fn shell(a: &wr::Action, here: &Here<'_>, pointer: &str, ctx: &mut Ctx<'_>) -> Option<Action> {
    let findings = a.findings.as_ref();
    let findings = findings.map(|written| ctx.findings(written, here.file, &ptr(pointer, "findings")));
    let pointer = ptr(pointer, "shell");
    let text =
        Template::parse(a.shell.as_ref()?).map_err(|e| ctx.issues.error(here.file, pointer.clone(), e.to_string()));
    let findings = findings.map(|mut findings| {
        // the statuses of every shell command (04.74), where it says no others
        findings.exits.get_or_insert_with(|| Exits { ok: vec![0], found: vec![1] });
        Box::new(findings)
    });
    let script = Script { text: text.ok()?, findings };
    let unknown = script.text.holes().filter(|hole| !names_loaded(hole, here, &pointer, ctx)).count();
    (unknown == 0).then(|| Action::Shell(script))
}

/// A code of `tool` goes on a command line with commas between it and the others where an operation is told it
/// (06.173): it is one word. `at`: where the code of an index is written.
pub(super) fn are_codes(
    codes: &[String],
    tool: &ToolId,
    here: &Here<'_>,
    at: impl Fn(usize) -> String,
    ctx: &mut Ctx<'_>,
) {
    if !here.env.tools.get(tool).is_some_and(|tool| tool.operations.values().any(Operation::is_told_codes)) {
        return;
    }
    let one_word = |code: &str| !code.is_empty() && !code.starts_with('-') && !code.contains([',', ' ']);
    for (i, code) in codes.iter().enumerate().filter(|(_, code)| !one_word(code)) {
        let why = format!(
            "{code:?} is no code that {tool} can be told: it is one word, without a comma, that does not start with `-` (06.173)"
        );
        ctx.issues.error(here.file, at(i), why);
    }
}

/// The codes of its operation's findings, one of `tool`'s, that the rule takes.
fn codes(a: &wr::Action, tool: &ToolId, here: &Here<'_>, pointer: &str, ctx: &mut Ctx<'_>) -> Option<Vec<String>> {
    a.codes.as_ref().map(|codes| match codes {
        wr::FindingCodes::These(codes) => {
            are_codes(codes, tool, here, |i| ptr(&ptr(pointer, "codes"), i), ctx);
            codes.clone()
        }
        wr::FindingCodes::Data { data } => {
            let at = ptr(&ptr(pointer, "codes"), "data");
            let listed = ctx.data_entry(data, here.file, at.clone()).map(|entry| {
                let value = ctx.names.data.get(entry.data()).and_then(|all| all.get(entry.key()));
                value.and_then(|v| Vec::<String>::deserialize(v).ok())
            });
            if listed == Some(None) {
                ctx.issues.error(here.file, at.clone(), format!("{data} is no list of codes"));
            }
            let codes = listed.flatten().unwrap_or_default();
            are_codes(&codes, tool, here, |_| at.clone(), ctx);
            codes
        }
    })
}

/// Whether what a shell command's placeholder names is loaded (04.73): a role, a fact, a key the pack's `settings`
/// Shape declares, an operation that no server answers (06.51: a command line never asks the server).
fn names_loaded(hole: &ShellHole, here: &Here<'_>, pointer: &str, ctx: &mut Ctx<'_>) -> bool {
    let refused = match hole {
        ShellHole::Files | ShellHole::File | ShellHole::Base | ShellHole::Scratch | ShellHole::StateDir => return true,
        ShellHole::Role(name) => {
            return ctx.resolve::<RoleName>(name.as_str(), here.file, pointer.to_owned()).is_some();
        }
        ShellHole::Fact(name) => {
            return ctx.resolve::<FactName>(name.as_str(), here.file, pointer.to_owned()).is_some();
        }
        ShellHole::Op(tool, name) => {
            let of = ctx.resolve::<ToolId>(tool.as_str(), here.file, pointer.to_owned());
            if of.and_then(|t| op(&t, (name.as_str(), None), here, pointer.to_owned(), ctx)).is_none() {
                return false;
            }
            if !here.env.tools.get(tool).is_some_and(|t| t.is_served(name.as_str())) {
                return true;
            }
            format!(
                "{{op:{tool}/{name}}} is answered by its server, which a shell command cannot ask: run it as `run: {tool}/{name}` (06.51)"
            )
        }
        ShellHole::Setting(key) => {
            let shape = match here.owner {
                Owner::Pack(id) => here.env.settings.get(id),
                Owner::Project => None,
            };
            if shape.is_some_and(|s| s.declares(key)) {
                return true;
            }
            format!("{{setting.{key}}} names a key the pack's settings do not declare (04.73)")
        }
    };
    ctx.issues.error(here.file, pointer, refused);
    false
}

/// An operation of a tool, declared, taking `args` arguments; `None`: the shell command naming it writes them after it.
#[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
pub(super) fn op(
    tool: &ToolId,
    (name, args): (&str, Option<usize>),
    here: &Here<'_>,
    pointer: String,
    ctx: &mut Ctx<'_>,
) -> Option<OpName> {
    let (file, env) = (here.file, here.env);
    let n = OpName::parse(name).map_err(|e| ctx.issues.error(file, pointer.clone(), e.to_string())).ok()?;
    // A tool whose own file has issues is reported there; its operations are not judged twice.
    let Some(t) = env.tools.get(tool) else {
        return Some(n);
    };
    let Some(decl) = t.operations.get(&n) else {
        ctx.issues.error(file, pointer, format!("invalid rule: {tool} has no operation {n}"));
        return None;
    };
    let params = decl.params();
    if let Some(args) = args.filter(|n| *n < params || (*n > params && !decl.takes_more())) {
        ctx.issues.error(file, pointer, format!("{tool} {n} takes {params} argument(s), {args} given"));
    }
    Some(n)
}
