//! An action (spec 04 `run`, `fix`): a tool's operation, Forge's own code or a shell command, everything it names
//! resolved.

use forge_core::template::Template;
use serde::Deserialize as _;
use serde_json::{Map, Value};

use super::Here;
use crate::ids::{FactName, OpName, RoleName, ToolId};
use crate::issues::{FileRef, ptr};
use crate::load::Ctx;
use crate::model::Owner;
use crate::model::code::kind;
use crate::model::items::{Action, Takes};
use crate::model::shell::{Script, ShellHole};
use crate::model::support::{Formats, Operation};
use crate::wire::call::Call;
use crate::wire::rule as wr;

/// An action whose findings are judged, which may take only the new ones.
pub(super) fn judging(a: &wr::Judging, here: &Here<'_>, pointer: &str, ctx: &mut Ctx<'_>) -> Option<Action> {
    if let Some(call @ Call::Forge(_)) = &a.action.run {
        let of_operation = [("only_new", a.only_new.is_some()), ("new_file", a.new_file.is_some())];
        beside(call, &of_operation, false, (here.file, pointer), ctx);
    }
    let mut action = action(&a.action, here, pointer, ctx)?;
    if let Action::Tool { tool, op, takes, .. } = &mut action
        && a.only_new.is_some()
    {
        says_findings((tool, op), here, &ptr(pointer, "run"), ctx);
        takes.only_new = true;
        takes.new_file_advice = a.new_file.is_some();
    }
    Some(action)
}

/// A `format_stdin` (04.76): the tool's operation that `formats`, which takes nothing beside it, or a shell command.
pub(super) fn filter(w: &wr::Filter, here: &Here<'_>, pointer: &str, ctx: &mut Ctx<'_>) -> Option<Action> {
    let Some(call) = &w.run else { return shell(w.shell.as_ref()?, w.tools.as_deref(), here, pointer, ctx) };
    let at = ptr(pointer, "run");
    let refused = match call {
        Call::Forge(name) => format!("forge/{name}"),
        Call::Operation { tool, op: name } => {
            let tool = ctx.resolve::<ToolId>(tool, here.file, at.clone())?;
            let op = op(&tool, (name, None), here, at.clone(), ctx)?;
            if declared(&tool, &op, here).is_none_or(|o| o.formats == Some(Formats::Stdin)) {
                return Some(Action::Tool { tool, op, args: Vec::new(), takes: Takes::default() });
            }
            format!("{tool}/{op}")
        }
    };
    let why = format!(
        "{refused} formats no text: format_stdin runs a tool's operation with `formats: stdin`, or a shell command (04.76)"
    );
    ctx.issues.error(here.file, at, why);
    None
}

/// The action written at `pointer`; `None` when something it names does not resolve.
pub(super) fn action(a: &wr::Action, here: &Here<'_>, pointer: &str, ctx: &mut Ctx<'_>) -> Option<Action> {
    // the schema has `run` or `shell`, each with what goes beside it
    let Some(call) = &a.run else { return shell(a.shell.as_ref()?, a.tools.as_deref(), here, pointer, ctx) };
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
    let codes = codes(a, here, pointer, ctx);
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

/// An operation of which only some findings are taken says findings (04.70).
fn says_findings((tool, op): (&ToolId, &OpName), here: &Here<'_>, at: &str, ctx: &mut Ctx<'_>) {
    if declared(tool, op, here).is_some_and(|o| o.findings.is_none()) {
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

/// A shell command, with the `tools` on its PATH.
#[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
fn shell(written: &str, tools: Option<&[String]>, here: &Here<'_>, pointer: &str, ctx: &mut Ctx<'_>) -> Option<Action> {
    let mut path = Vec::new();
    for (i, t) in tools.iter().flat_map(|tools| tools.iter()).enumerate() {
        path.push(ctx.resolve::<ToolId>(t, here.file, ptr(&ptr(pointer, "tools"), i))?);
    }
    let pointer = ptr(pointer, "shell");
    let text = Template::parse(written).map_err(|e| ctx.issues.error(here.file, pointer.clone(), e.to_string()));
    let script = Script { text: text.ok()?, path };
    let unknown = script.text.holes().filter(|hole| !names_loaded(hole, here, &pointer, ctx)).count();
    (unknown == 0).then(|| Action::Shell(script))
}

/// The codes of its operation's findings that the rule takes.
fn codes(a: &wr::Action, here: &Here<'_>, pointer: &str, ctx: &mut Ctx<'_>) -> Option<Vec<String>> {
    a.codes.as_ref().map(|codes| match codes {
        wr::FindingCodes::These(codes) => codes.clone(),
        wr::FindingCodes::Data { data } => {
            let at = ptr(&ptr(pointer, "codes"), "data");
            let listed = ctx.data_entry(data, here.file, at.clone()).map(|entry| {
                let value = ctx.names.data.get(entry.data()).and_then(|all| all.get(entry.key()));
                value.and_then(|v| Vec::<String>::deserialize(v).ok())
            });
            if listed == Some(None) {
                ctx.issues.error(here.file, at, format!("{data} is no list of codes"));
            }
            listed.flatten().unwrap_or_default()
        }
    })
}

/// Whether what a shell command's placeholder names is loaded (04.73): a role, a fact, a key the pack's `settings`
/// Shape declares, an operation that no server answers (06.51: a command line never asks the server).
fn names_loaded(hole: &ShellHole, here: &Here<'_>, pointer: &str, ctx: &mut Ctx<'_>) -> bool {
    let refused = match hole {
        ShellHole::Files | ShellHole::File | ShellHole::Base | ShellHole::Tmp | ShellHole::StateDir => return true,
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
