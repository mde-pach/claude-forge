//! What a tool file's `language_server` and `mcp` sections name (spec 06 Formats): the tools, the packages and the pack
//! code of its servers, the values their texts take.

use std::collections::BTreeMap;

use indexmap::IndexMap;

use super::versions::refused;
use crate::ids::{EcosystemId, OpName, ToolId};
use crate::issues::{FileRef, ptr};
use crate::load::{Ctx, Owner};
use crate::model::code::kind;
use crate::model::condition::{Condition, Run as AtRun, Site};
use crate::model::support::{Operation, ServedAsk};
use crate::model::tool_ops::ValueHole;
use crate::model::tool_serve::{LanguageServer, Mcp, McpEdit, McpFileHole, McpLanguage, PackageFile, Run, Server};
use crate::wire::{self, OneOrMany};

/// The section's names, each resolved; `value` says whether a name is one of the tool's values (06.150).
pub(super) fn check_language_server(
    serves: &LanguageServer,
    values: &[String],
    (file, owner): (&FileRef, &Owner),
    ctx: &mut Ctx<'_>,
) {
    let at = "/language_server/servers";
    if serves.servers.values().any(|s| s.code.is_some()) && serves.servers.values().any(|s| s.code.is_none()) {
        let why = "one of them has `code` and another none: the language's questions go to all of them, or to none";
        ctx.issues.error(file, at, why);
    }
    for (name, server) in &serves.servers {
        let p = ptr(at, name);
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
            let takes = || values.iter().chain(server.files.keys()).map(String::as_str).chain(["personal_layer"]);
            if !takes().any(|n| n == name) {
                ctx.issues.error(file, format!("{p}{at}"), refused(name, takes()));
            }
        }
    }
    if let Some(tests) = &serves.tests {
        ctx.test_packages(&tests.deps, "/language_server/tests/deps", file);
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

fn candidates(list: &OneOrMany<PackageFile>, p: &str, file: &FileRef, ctx: &mut Ctx<'_>) {
    if list.as_slice().is_empty() {
        ctx.issues.error(file, p, "it names no file of a package");
    }
    for (i, candidate) in list.as_slice().iter().enumerate() {
        let p = if matches!(list, OneOrMany::One(_)) { p.to_owned() } else { ptr(p, i) };
        ctx.resolve::<EcosystemId>(candidate.package.ecosystem.as_str(), file, ptr(&p, "package"));
        // its pin is looked at with every tool read
        for (j, tool) in candidate.runs_on.iter().enumerate() {
            ctx.resolve::<ToolId>(tool.as_str(), file, ptr(&ptr(&p, "runs_on"), j));
        }
    }
}

/// The `mcp` section, its languages' conditions compiled.
pub(super) fn mcp(w: Mcp<wire::condition::Condition>, file: &FileRef, ctx: &mut Ctx<'_>) -> Mcp<Condition<AtRun>> {
    // 10.33, 10.56: apply owns these files, and an owned file is below a dot directory
    for (path, text) in w.project_files() {
        if !forge_core::relpath::in_dot_dir(path) {
            let why = "Forge writes a server's files below a dot directory (`.<server>/<file>`) or in `{home}` only";
            ctx.issues.error(file, ptr("/mcp/files", path), why);
        }
        if text.holes().any(|hole| *hole == McpFileHole::Command) {
            let why = "`{command}` is a program of this machine: a file of the repository is everyone's (06.139)";
            ctx.issues.error(file, ptr("/mcp/files", path), why);
        }
    }
    for (path, text) in w.home_files() {
        if forge_core::relpath::join("", path).is_none_or(|clean| clean != path) {
            ctx.issues.error(file, ptr("/mcp/files", &format!("{{home}}/{path}")), "it is no file in `{home}`");
        }
        if text.holes().any(|hole| *hole == McpFileHole::Name) {
            let why = "`{name}` is the repository's: the server's folder is shared by them all (06.139)";
            ctx.issues.error(file, ptr("/mcp/files", &format!("{{home}}/{path}")), why);
        }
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
        args: w.args,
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

/// 06.155: an operation is served by a tool that has a `language_server`.
pub(super) fn check_served(
    operations: &BTreeMap<OpName, Operation>,
    serves: Option<&LanguageServer>,
    file: &FileRef,
    ctx: &mut Ctx<'_>,
) {
    for (op, served) in operations.iter().filter_map(|(op, o)| Some((op, o.served.as_ref()?))) {
        if serves.is_none() {
            let why = "a language server answers it, and this tool has none (`language_server`)";
            ctx.issues.error(file, format!("/operations/{op}/served"), why);
        }
        let p = format!("/operations/{op}/served/listed_by");
        if served.method != ServedAsk::Formatting && operations[op].findings.is_none() {
            let why = "a server's diagnostics are read by the operation's findings, and it says none (06.155)";
            ctx.issues.error(file, format!("/operations/{op}/findings"), why.to_owned());
        }
        match &served.listed_by {
            Some(_) if !served.method.per_file() => {
                ctx.issues.error(file, p, "a whole-project ask lists no files".to_owned());
            }
            Some(list) => {
                super::versions::declared_op(list.as_str(), operations, file, p, ctx);
            }
            None => {}
        }
    }
}
