//! What tools take from one another (spec 06): the pins and the servers their servers run, and the tools each is
//! resolved after.

use std::collections::BTreeSet;

use super::read_tool::ReadTool;
use crate::ids::EcosystemId;
use crate::issues::{Origin, ptr};
use crate::load::Ctx;
use crate::model::ecosystem::EnvEntry;
use crate::model::package::PackageOf;
use crate::model::support::{AskedRun, Source};
use crate::model::tool_pin::PinSource;
use crate::model::tool_serve::LanguageServer;

/// The tool `id`.
fn by_id<'r>(read: &'r [ReadTool], id: &str) -> Option<&'r ReadTool> {
    read.iter().find(|o| o.id.as_str() == id)
}

/// The package a tool's pin is a copy of; `None` for a download, and without a pin.
fn packaged(t: &ReadTool) -> Option<&PackageOf> {
    match &t.pin.as_ref()?.source {
        PinSource::Package(package) => Some(package),
        PinSource::Release { .. } => None,
    }
}

/// What a tool's servers take from other tools: Forge's copy of a package, a language server, the words that run the
/// MCP server where Forge is not installed (10.32).
pub(super) fn check_servers(read: &[ReadTool], ctx: &mut Ctx<'_>) {
    for t in read {
        for (pin, package) in t.wire.language_server.iter().flat_map(LanguageServer::pins) {
            let copy = by_id(read, pin.as_str()).and_then(packaged);
            if !copy.is_some_and(|p| p.ecosystem == package.ecosystem && p.name == package.name) {
                let why = format!("invalid tool: {pin}'s pin is no copy of {}:{}", package.ecosystem, package.name);
                ctx.issues.error(&t.found.file.file, "/language_server/servers", why);
            }
        }
        check_mcp(t, read, ctx);
    }
}

/// The language servers an MCP server names are tools that have one, and a machine without Forge can run it.
fn check_mcp(t: &ReadTool, read: &[ReadTool], ctx: &mut Ctx<'_>) {
    let Some(mcp) = &t.wire.mcp else { return };
    let file = &t.found.file.file;
    for (id, server) in mcp.languages.iter().filter_map(|(id, l)| Some((id, l.server.as_ref()?))) {
        if !by_id(read, server.as_str()).is_some_and(|s| s.serves) {
            let why = format!("{server} is no tool with a language_server");
            ctx.issues.error(file, ptr(&ptr("/mcp/languages", id), "server"), why);
        }
    }
    let runs_once = |ecosystem: &EcosystemId| {
        let mut installers = read.iter().filter_map(|t| t.installer.as_ref());
        installers.any(|i| i.ecosystem == *ecosystem && i.run_once.is_some())
    };
    // a project's file says no server (06.4), and a pin that does not read is said there
    let unpinned = t.origin == Origin::Bundled && t.wire.pin.is_none();
    // a download is run by its name
    if unpinned || packaged(t).is_some_and(|package| !runs_once(&package.ecosystem)) {
        let why = "a machine without Forge runs the server from its package, or by its name where the pin is a \
                   download: the tool has a pin, and the installer of its package's ecosystem says `run_once` \
                   (10.32)";
        ctx.issues.error(file, "/mcp", why);
    }
}

/// The tools resolving `t` resolves first, each with how: its `values`' tools (06.151), and, for a
/// tool with a `project` source, the Forge tool that is the first word of a `launch` of an environment of an
/// ecosystem of its package, or of any when it has none (06.18).
fn needs<'r>(t: &'r ReadTool, envs: &'r [EnvEntry]) -> Vec<(&'r str, String)> {
    let values = t.wire.values.iter().flatten();
    let asked = values.flat_map(|(name, asked)| asked.as_slice().iter().map(move |value| (name, value)));
    let of_tools = asked.filter_map(|(name, value)| match &value.run {
        AskedRun::Operation(run) => Some((run.tool.as_str(), format!("takes {name} from"))),
        AskedRun::Command(_) => None,
    });
    let named = |eco: &EcosystemId| t.packages.is_empty() || t.packages.iter().any(|p| p.ecosystem == *eco);
    let of_project = envs.iter().filter(|e| t.wire.source.contains(&Source::Project) && named(&e.ecosystem));
    let launchers = of_project.filter_map(|env| {
        let first = env.launch.as_ref()?.first()?.as_str();
        (first != t.id.as_str()).then(|| (first, format!("is launched ({} {}) by", env.ecosystem, env.manager)))
    });
    of_tools.chain(launchers).collect()
}

/// 06.151, 06.18: no tool leads back to itself through the tools its `values` come from and the launchers
/// of its environments, followed (resolving it would wait on itself), bundled and project tool files alike.
pub(super) fn check_cycles(read: &[ReadTool], envs: &[EnvEntry], ctx: &mut Ctx<'_>) {
    // a cycle is one mistake, said at the first of its tools
    let mut said: BTreeSet<&str> = BTreeSet::new();
    for t in read {
        if said.contains(t.id.as_str()) {
            continue;
        }
        let Some(cycle) = way_back(t, read, envs) else { continue };
        let (tools, steps): (Vec<&str>, Vec<String>) = cycle.into_iter().unzip();
        said.extend(tools);
        let why = format!("invalid tool: {} leads back to itself: {}", t.id, steps.join(", "));
        ctx.issues.error(&t.found.file.file, "", why);
    }
}

/// The steps that lead from `t` back to it: each the tool it leaves, and `<tool> <how> <tool>`.
fn way_back<'r>(t: &'r ReadTool, read: &'r [ReadTool], envs: &'r [EnvEntry]) -> Option<Vec<(&'r str, String)>> {
    let mut reached: BTreeSet<&str> = BTreeSet::new();
    let mut next: Vec<(&ReadTool, Vec<(&str, String)>)> = vec![(t, Vec::new())];
    while let Some((at, path)) = next.pop() {
        for (to, how) in needs(at, envs) {
            let mut path = path.clone();
            path.push((at.id.as_str(), format!("{} {how} {to}", at.id)));
            if to == t.id.as_str() {
                return Some(path);
            }
            if let Some(o) = by_id(read, to).filter(|_| reached.insert(to)) {
                next.push((o, path));
            }
        }
    }
    None
}
