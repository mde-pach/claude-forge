//! What a tool file's `language_server` and `mcp` sections name (spec 06 Formats): the tools, the packages and the pack
//! code of its servers, the values their texts take.

use std::collections::BTreeMap;

use indexmap::IndexMap;

use crate::ids::{EcosystemId, OpName, ToolId};
use crate::issues::{FileRef, ptr};
use crate::load::{Ctx, Owner};
use crate::model::code::kind;
use crate::model::condition::{Condition, Run as AtRun, Site};
use crate::model::support::{Operation, ServedAsk};
use crate::model::tool_ops::ValueHole;
use crate::model::tool_serve::{Candidate, Candidates, LanguageServer, Mcp, McpEdit, McpLanguage, Run, Server};
use crate::wire;

/// The section's names, each resolved; `value` says whether a name is one of the tool's values (06.150).
pub(super) fn check_language_server(
    serves: &LanguageServer,
    value: &dyn Fn(&str) -> bool,
    (file, owner): (&FileRef, &Owner),
    ctx: &mut Ctx<'_>,
) {
    let at = "/language_server/servers";
    if serves.servers.iter().any(|s| s.code.is_some()) && serves.servers.iter().any(|s| s.code.is_none()) {
        let why = "one of them has `code` and another none: the language's questions go to all of them, or to none";
        ctx.issues.error(file, at, why);
    }
    for (i, server) in serves.servers.iter().enumerate() {
        let p = ptr(at, i);
        if let Some(code) = &server.code {
            ctx.code_ref::<kind::TypeService>(code, owner, file, ptr(&p, "code"));
        }
        match &server.run {
            Some(Run::Tool(tool)) => {
                ctx.resolve::<ToolId>(tool.as_str(), file, ptr(&p, "run"));
            }
            Some(Run::Program(run)) => candidates(run, &ptr(&p, "run"), file, ctx),
            None => {}
        }
        for (name, places) in &server.files {
            candidates(places, &ptr(&ptr(&p, "files"), name), file, ctx);
        }
        for (at, hole) in values_of(server) {
            let name = hole.as_str();
            // `personal_layer`: Forge's layer of the tool's configuration (06.45)
            if name != "personal_layer" && !server.files.contains_key(name) && !value(name) {
                ctx.issues.error(file, format!("{p}{at}"), format!("{{{name}}} is no value of this tool (06.150)"));
            }
        }
    }
    for (i, package) in serves.tests.iter().flat_map(|t| &t.deps).enumerate() {
        let p = ptr("/language_server/tests/deps", i);
        ctx.resolve::<EcosystemId>(package.ecosystem.as_str(), file, p.clone());
        if package.version().is_none() {
            let why = "a test's package is of one version: `npm:typescript 5.9.3`";
            ctx.issues.error(file, p, why);
        }
    }
}

/// The values a server's texts name, each with where it is written.
fn values_of(server: &Server) -> impl Iterator<Item = (String, &ValueHole)> {
    let args = server.args.iter().enumerate().flat_map(|(i, a)| a.holes().map(move |h| (ptr("/args", i), h)));
    let sections =
        [("/configuration", &server.configuration), ("/initialization_options", &server.initialization_options)];
    let json = sections.into_iter().flat_map(|(at, section)| {
        section.iter().flat_map(move |(key, t)| t.holes().into_iter().map(move |h| (ptr(at, key), h)))
    });
    args.chain(json)
}

fn candidates(list: &Candidates, p: &str, file: &FileRef, ctx: &mut Ctx<'_>) {
    for (i, candidate) in list.as_slice().iter().enumerate() {
        let p = if matches!(list, Candidates::One(_)) { p.to_owned() } else { ptr(p, i) };
        let runs_on = match candidate {
            Candidate::Package(c) => {
                ctx.resolve::<EcosystemId>(c.package.ecosystem.as_str(), file, ptr(&p, "package"));
                &c.runs_on
            }
            // its pin is looked at with every tool read
            Candidate::Pin(c) => &c.runs_on,
        };
        for (j, tool) in runs_on.iter().enumerate() {
            ctx.resolve::<ToolId>(tool.as_str(), file, ptr(&ptr(&p, "runs_on"), j));
        }
    }
}

/// The `mcp` section, its languages' conditions compiled.
pub(super) fn mcp(w: Mcp<wire::condition::Condition>, file: &FileRef, ctx: &mut Ctx<'_>) -> Mcp<Condition<AtRun>> {
    // 10.33, 10.56: apply owns these files, and an owned file is below a dot directory
    for path in w.files.keys().filter(|path| !forge_core::relpath::in_dot_dir(path)) {
        let why = "Forge writes a server's files below a dot directory only (`.<server>/<file>`)";
        ctx.issues.error(file, ptr("/mcp/files", path), why.to_owned());
    }
    for (tool, edit) in &w.tools.edit {
        if let Some(why) = misfit(edit) {
            ctx.issues.error(file, ptr("/mcp/tools/edit", tool), why.to_owned());
        }
    }
    let language = |(id, l): (String, McpLanguage<wire::condition::Condition>)| {
        let at = ptr(&ptr("/mcp/languages", &id), "when");
        let when = ctx.run(Some(&l.when), file, at, Site::Language);
        (id, McpLanguage { when, server: l.server })
    };
    let languages: IndexMap<_, _> = w.languages.into_iter().map(language).collect();
    Mcp {
        label: w.label,
        args: w.args,
        home_variable: w.home_variable,
        settings: w.settings,
        files: w.files,
        state: w.state,
        languages,
        tools: w.tools,
        conflicting_plugins: w.conflicting_plugins,
    }
}

/// Why an edit tool's inputs do not tell a text.
fn misfit(edit: &McpEdit) -> Option<&'static str> {
    let replaces = edit.old.is_some() && edit.new.is_some();
    if edit.old.is_some() != edit.new.is_some() {
        Some("`old` and `new` go together: the text replaced, and what replaces it")
    } else if replaces && edit.content.is_some() {
        Some("a tool writes the whole text (`content`) or replaces one (`old`, `new`), not both")
    } else if !replaces && (edit.all.is_some() || !edit.if_input.is_empty()) {
        Some("`all` and `if_input` say how `old` is replaced: there is none")
    } else {
        None
    }
}

/// 06.155: an operation's `served.by` names a server of the tool's `language_server`.
pub(super) fn check_served(
    operations: &BTreeMap<OpName, Operation>,
    serves: Option<&LanguageServer>,
    file: &FileRef,
    ctx: &mut Ctx<'_>,
) {
    for (op, served) in operations.iter().filter_map(|(op, o)| Some((op, o.served.as_ref()?))) {
        if serves.and_then(|s| s.server(&served.by)).is_none() {
            let p = format!("/operations/{op}/served/by");
            ctx.issues.error(file, p, format!("{} is not a server of this tool's language_server", served.by));
        }
        let p = format!("/operations/{op}/served/files");
        if served.ask != ServedAsk::Formatting && operations[op].findings.is_none() {
            let why = "a server's diagnostics are read by the operation's findings, and it says none (06.155)";
            ctx.issues.error(file, format!("/operations/{op}/findings"), why.to_owned());
        }
        match &served.files {
            Some(_) if !served.ask.per_file() => {
                ctx.issues.error(file, p, "a whole-project ask lists no files".to_owned());
            }
            Some(list) => {
                super::versions::declared_op(list.as_str(), operations, file, p, ctx);
            }
            None => {}
        }
    }
}
