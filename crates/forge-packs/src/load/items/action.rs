//! An action (spec 04 `run`, `fix`): a tool operation, an engine function, an extension or a shell command, everything
//! it names resolved.

use forge_core::template::Template;

use super::Here;
use crate::ids::{FactName, OpName, RoleName, ToolId};
use crate::issues::ptr;
use crate::load::Ctx;
use crate::model::Owner;
use crate::model::code::kind;
use crate::model::items::Action;
use crate::model::shell::{Script, ShellHole};
use crate::wire::rule as wr;

/// The action written at `pointer`; `None` when something it names does not resolve.
#[expect(clippy::disallowed_methods, reason = "a pack's text, compiled at load")]
pub(super) fn action(a: &wr::Action, here: &Here<'_>, pointer: String, ctx: &mut Ctx<'_>) -> Option<Action> {
    let (owner, file) = (here.owner, here.file);
    match a {
        wr::Action::Tool(t) => {
            let tool = ctx.resolve::<ToolId>(&t.tool, file, ptr(&pointer, "tool"))?;
            op(&tool, (&t.op, Some(t.args.as_ref().map_or(0, Vec::len))), here, ptr(&pointer, "op"), ctx)
                .map(|op| Action::Tool { tool, op, args: t.args.clone().unwrap_or_default() })
        }
        wr::Action::Function(f) => match ctx.builtin(&f.function, true) {
            Some(function) => Some(Action::Function { function, with: f.with.clone().unwrap_or_default() }),
            None => {
                ctx.issues.error(file, ptr(&pointer, "function"), format!("no engine function {}", f.function));
                None
            }
        },
        wr::Action::Extension(x) => {
            let code = ctx.code_ref::<kind::Check>(&x.extension, owner, file, ptr(&pointer, "extension"))?;
            let tools = ctx.code_entry(&code).map(|c| c.tools.clone()).unwrap_or_default();
            let reads = ctx.inventory.check_reads(code.name())?;
            Some(Action::Extension { code, reads, with: x.with.clone().unwrap_or_default(), tools })
        }
        wr::Action::Shell(s) => {
            let mut path = Vec::new();
            for (i, t) in s.tools.iter().flatten().enumerate() {
                path.push(ctx.resolve::<ToolId>(t, file, ptr(&ptr(&pointer, "tools"), i))?);
            }
            let pointer = ptr(&pointer, "shell");
            let text = Template::parse(&s.shell).map_err(|e| ctx.issues.error(file, pointer.clone(), e.to_string()));
            let script = Script { text: text.ok()?, path };
            let unknown = script.text.holes().filter(|hole| !names_loaded(hole, here, &pointer, ctx)).count();
            (unknown == 0).then(|| Action::Shell(script))
        }
    }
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
                "{{op:{tool}/{name}}} is answered by its server, which a shell command cannot ask: run it as a tool action (06.51)"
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
    let params = usize::try_from(decl.params).unwrap_or(usize::MAX);
    if let Some(args) = args.filter(|n| *n < params || (*n > params && !decl.rest)) {
        ctx.issues.error(file, pointer, format!("{tool} {n} takes {params} argument(s), {args} given"));
    }
    Some(n)
}
