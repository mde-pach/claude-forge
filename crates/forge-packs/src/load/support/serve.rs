//! What a tool file's `serve` section names (spec 06 Formats): its servers, the tools and ecosystems of its launch
//! candidates, the values its servers' texts take.

use std::collections::BTreeMap;

use forge_core::template::Template;

use crate::ids::{EcosystemId, OpName, ToolId};
use crate::issues::{FileRef, ptr};
use crate::load::Ctx;
use crate::model::support::{DiagnosticHole, Operation, ServedAsk};
use crate::model::tool_ops::ValueHole;
use crate::model::tool_serve::{Candidate, McpServe, PackageVersion, Serve, TypesServe, TypesServer};

/// The section's names, each resolved; `value` says whether a name is one of the tool's values (06.150).
pub(super) fn check_serve(serve: &Serve, value: &dyn Fn(&str) -> bool, file: &FileRef, ctx: &mut Ctx<'_>) {
    if let Some(types) = &serve.types {
        check_types(types, value, file, ctx);
    }
    if let Some(mcp) = &serve.mcp {
        check_mcp(mcp, file, ctx);
    }
}

fn check_types(types: &TypesServe, value: &dyn Fn(&str) -> bool, file: &FileRef, ctx: &mut Ctx<'_>) {
    if let Some(p) = &types.package {
        ctx.resolve::<EcosystemId>(p.ecosystem.as_str(), file, "/serve/types/package/ecosystem".into());
    }
    for (i, tool) in types.runtimes.iter().enumerate() {
        ctx.resolve::<ToolId>(tool.as_str(), file, ptr("/serve/types/runtimes", i));
    }
    for (i, server) in types.servers.iter().enumerate() {
        let p = ptr("/serve/types/servers", i);
        candidates(&server.run, &ptr(&p, "run"), file, ctx);
        for (name, path) in &server.paths {
            candidates(&path.candidates, &format!("{p}/paths/{name}/candidates"), file, ctx);
        }
        for (at, hole) in values_of(server) {
            let name = hole.as_str();
            // `personal_layer`: Forge's layer of the tool's configuration (06.45)
            if name != "personal_layer" && !server.paths.contains_key(name) && !value(name) {
                ctx.issues.error(file, format!("{p}{at}"), format!("{{{name}}} is no value of this tool (06.150)"));
            }
        }
    }
}

/// The values a server's texts name, each with where it is written.
fn values_of(server: &TypesServer) -> impl Iterator<Item = (String, &ValueHole)> {
    let args = server.args.iter().enumerate().flat_map(|(i, a)| a.holes().map(move |h| (ptr("/args", i), h)));
    let sections = [("/configuration", &server.configuration), ("/initialization", &server.initialization)];
    let json = sections.into_iter().flat_map(|(at, section)| {
        section.iter().flat_map(move |(key, t)| t.holes().into_iter().map(move |h| (ptr(at, key), h)))
    });
    args.chain(json)
}

fn candidates(list: &[Candidate], p: &str, file: &FileRef, ctx: &mut Ctx<'_>) {
    for (i, candidate) in list.iter().enumerate() {
        match candidate {
            Candidate::Tool { tool, .. } => {
                ctx.resolve::<ToolId>(tool.as_str(), file, format!("{p}/{i}/tool"));
            }
            Candidate::Project { version, .. } => package(version.as_ref(), &ptr(p, i), file, ctx),
            Candidate::Native { .. } | Candidate::Script { .. } => {}
        }
    }
}

fn package(version: Option<&PackageVersion>, p: &str, file: &FileRef, ctx: &mut Ctx<'_>) {
    if let Some(v) = version {
        ctx.resolve::<EcosystemId>(v.ecosystem.as_str(), file, format!("{p}/version/ecosystem"));
    }
}

fn check_mcp(mcp: &McpServe, file: &FileRef, ctx: &mut Ctx<'_>) {
    // 10.33, 10.56: apply owns these files, and an owned file is below a dot directory
    for path in mcp.files.keys().filter(|path| !forge_core::relpath::in_dot_dir(path)) {
        let why = "Forge writes a server's files below a dot directory only (`.<server>/<file>`)";
        ctx.issues.error(file, ptr("/serve/mcp/files", path), why.to_owned());
    }
    let edits = |tool: &String| mcp.tools.as_ref().is_some_and(|t| t.edit.contains(tool));
    for tool in mcp.edits.keys().filter(|tool| !edits(tool)) {
        ctx.issues.error(file, ptr("/serve/mcp/edits", tool), format!("{tool} is not one of the server's tools.edit"));
    }
    for (i, language) in mcp.languages.iter().enumerate() {
        let p = ptr("/serve/mcp/languages", i);
        package(language.version.as_ref(), &p, file, ctx);
        for (j, tool) in language.provider.forge().into_iter().flatten().enumerate() {
            ctx.resolve::<ToolId>(tool.as_str(), file, format!("{p}/provider/forge/{j}"));
        }
    }
}

/// 06.155: an operation's `served.by` names a server of the tool's `serve.types`; so does `serve.lsp.server`
/// (06.133).
pub(super) fn check_served(
    operations: &BTreeMap<OpName, Operation>,
    serve: Option<&Serve>,
    file: &FileRef,
    ctx: &mut Ctx<'_>,
) {
    let types = serve.and_then(|s| s.types.as_ref());
    if let Some(lsp) = serve.and_then(|s| s.lsp.as_ref())
        && types.and_then(|t| t.server(&lsp.server)).is_none()
    {
        let why = format!("{} is not a server of this tool's serve.types", lsp.server);
        ctx.issues.error(file, "/serve/lsp/server".to_owned(), why);
    }
    for (op, served) in operations.iter().filter_map(|(op, o)| Some((op, o.served.as_ref()?))) {
        if types.and_then(|t| t.server(&served.by)).is_none() {
            let p = format!("/operations/{op}/served/by");
            ctx.issues.error(file, p, format!("{} is not a server of this tool's serve.types", served.by));
        }
        let formats = served.ask == ServedAsk::Formatting;
        if (formats && served.json.is_some()) || (!formats && served.line.is_some() == served.json.is_some()) {
            let p = format!("/operations/{op}/served");
            let why = if formats {
                "a formatting operation's output is its text, its files, or a line per file it would reformat"
            } else {
                "a served operation's output is written by one of line and json"
            };
            ctx.issues.error(file, p, why.to_owned());
        }
        let other = |line: &Template<DiagnosticHole>| line.holes().any(|h| *h != DiagnosticHole::Path);
        if formats && served.line.as_ref().is_some_and(other) {
            let p = format!("/operations/{op}/served/line");
            ctx.issues.error(file, p, "the line of a file it would reformat names only its {path}".to_owned());
        }
        let p = format!("/operations/{op}/served/files");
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
