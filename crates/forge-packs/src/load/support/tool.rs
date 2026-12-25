//! Tools (spec 06): a tool file's sections and its pin.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::version::Version;
use indexmap::IndexMap;

use super::serve::{check_language_server, check_served, mcp};
use super::versions::{check_releases, check_templates, declared_op, is_value, operations};
use crate::ids::{EcosystemId, OpName, ToolId};
use crate::issues::{FileRef, Origin, ptr};
use crate::load::{Ctx, Found};
use crate::model::condition::Site;
use crate::model::ecosystem::EnvEntry;
use crate::model::package::{Package, PackageOf};
use crate::model::support::{Errors, FromTool, Operation, Source, Substitute, Tool, Usage};
use crate::model::tool_audit::Audit;
use crate::model::tool_config::{Config, DialectKind, Location, Within};
use crate::model::tool_pin::Pin;
use crate::model::tool_release::Codes;
use crate::model::tool_serve::LanguageServer;
use crate::model::values::DataFormat;
use crate::wire::{Kind, OneOrMany, tool as wt};

/// A tool file read, before its sections are compiled.
struct ReadTool {
    id: ToolId,
    found: Found,
    origin: Origin,
    wire: wt::ToolFile,
    /// The pin of the bundled file an override replaced (06.5).
    bundled_pin: Option<Pin>,
}

/// Tools: one pack each (02.4, 06.2), a project pack's replacing a bundled one (06.3, 02.30).
pub(crate) fn compile_tools(found: Vec<Found>, envs: &[EnvEntry], ctx: &mut Ctx<'_>) -> BTreeMap<ToolId, Tool> {
    let read: Vec<ReadTool> = found.into_iter().filter_map(|f| read_tool(f, ctx)).collect();
    // The tools a release is pinned for: a bundled file's pin, or the one an override replaced.
    let pinned: BTreeSet<ToolId> = read
        .iter()
        .filter(|t| (t.origin == Origin::Bundled && t.wire.pin.is_some()) || t.bundled_pin.is_some())
        .map(|t| t.id.clone())
        .collect();
    check_providers(&read, ctx);
    check_cycles(&read, envs, ctx);
    check_servers(&read, ctx);
    read.into_iter().map(|t| (t.id.clone(), tool(t, &pinned, ctx))).collect()
}

/// 06.151: an entry of `values` names another loaded tool and one of its operations, as an operation call must (06.40,
/// 06.41).
fn check_providers(read: &[ReadTool], ctx: &mut Ctx<'_>) {
    for t in read {
        for (name, value) in t.wire.values.iter().flatten() {
            let run = &value.run;
            let from = read.iter().find(|o| o.id == run.tool);
            let has = |o: &ReadTool| o.wire.operations.as_ref().is_some_and(|ops| ops.contains_key(run.op.as_str()));
            let why = match from {
                None => format!("invalid tool: {} takes {name} from {}, which no pack defines", t.id, run.tool),
                Some(o) if !has(o) => format!("invalid tool: {} has no operation {}", o.id, run.op),
                Some(_) => continue,
            };
            ctx.issues.error(&t.found.file.file, ptr(&ptr("/values", name), "run"), why);
        }
    }
}

/// What a tool's servers take from other tools: Forge's copy of a package, a language server, the words that run the
/// MCP server where Forge is not installed (10.32).
fn check_servers(read: &[ReadTool], ctx: &mut Ctx<'_>) {
    let by_id = |id: &ToolId| read.iter().find(|o| o.id == *id);
    // the package its pin is, not a download
    let packaged = |t: &ReadTool| {
        let pin = t.wire.pin.as_ref()?;
        (!pin.is_download()).then_some(t.wire.package.as_ref()?.of.clone())
    };
    let runs_once = |ecosystem: &str| {
        let mut installers = read.iter().filter_map(|t| t.wire.installer.as_ref());
        installers.any(|i| i.ecosystem.as_str() == ecosystem && i.run_once.is_some())
    };
    for t in read {
        let file = &t.found.file.file;
        for pin in t.wire.language_server.iter().flat_map(LanguageServer::pins) {
            if by_id(pin).and_then(packaged).is_none() {
                let why = format!("invalid tool: {} takes a file of {pin}'s pin, which is no package", t.id);
                ctx.issues.error(file, "/language_server/servers", why);
            }
        }
        let Some(mcp) = &t.wire.mcp else { continue };
        for (id, server) in mcp.languages.iter().filter_map(|(id, l)| Some((id, l.server.as_ref()?))) {
            if by_id(server).is_none_or(|s| s.wire.language_server.is_none()) {
                let why = format!("{server} is no tool with a language_server");
                ctx.issues.error(file, ptr(&ptr("/mcp/languages", id), "server"), why);
            }
        }
        if !packaged(t).is_some_and(|ecosystem| runs_once(&ecosystem)) {
            let why = "a machine without Forge runs the server from its package: the tool pins one, and the installer of \
                       its ecosystem says `run_once` (10.32)";
            ctx.issues.error(file, "/mcp", why);
        }
    }
}

/// The tools resolving `t` resolves first, each with how: its `values`' tools (06.151), and, for a
/// tool with a `project` source, the Forge tool that is the first word of a `launch` of an environment of an
/// ecosystem of its package, or of any when it has none (06.18).
fn needs<'r>(t: &'r ReadTool, envs: &'r [EnvEntry]) -> Vec<(&'r str, String)> {
    let mut out: Vec<(&str, String)> = t
        .wire
        .values
        .iter()
        .flatten()
        .map(|(name, value)| (value.run.tool.as_str(), format!("takes {name} from")))
        .collect();
    if t.wire.source.contains(&Source::Project) {
        let named = |eco: &EcosystemId| t.wire.package.as_ref().is_none_or(|p| p.of == eco.as_str());
        for env in envs.iter().filter(|e| named(&e.ecosystem)) {
            if let Some(first) = env.launch.as_ref().and_then(|l| l.first()).filter(|w| w.as_str() != t.id.as_str()) {
                out.push((first.as_str(), format!("is launched ({} {}) by", env.ecosystem, env.manager)));
            }
        }
    }
    out
}

/// 06.151, 06.18: no tool leads back to itself through the tools its `values` come from and the launchers
/// of its environments, followed (resolving it would wait on itself), bundled and project tool files alike.
fn check_cycles(read: &[ReadTool], envs: &[EnvEntry], ctx: &mut Ctx<'_>) {
    let by_id = |id: &str| read.iter().find(|o| o.id.as_str() == id);
    for t in read {
        // the path from `t`, as `<tool> <how> <tool>` steps, to each tool reached
        let mut paths: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        let mut next: Vec<(&ReadTool, Vec<String>)> = vec![(t, Vec::new())];
        let mut cycle = None;
        while let Some((at, path)) = next.pop() {
            for (to, how) in needs(at, envs) {
                let mut step = path.clone();
                step.push(format!("{} {how} {to}", at.id));
                if to == t.id.as_str() {
                    cycle = Some(step);
                    break;
                }
                if let Some(o) = by_id(to).filter(|_| !paths.contains_key(to)) {
                    paths.insert(o.id.as_str(), step.clone());
                    next.push((o, step));
                }
            }
            if cycle.is_some() {
                break;
            }
        }
        if let Some(steps) = cycle {
            let why = format!("invalid tool: {} leads back to itself: {}", t.id, steps.join(", "));
            ctx.issues.error(&t.found.file.file, "", why);
        }
    }
}

/// A tool file, read; `None` when its id or content does not read.
fn read_tool(f: Found, ctx: &mut Ctx<'_>) -> Option<ReadTool> {
    let id = ToolId::parse(&f.id).ok()?;
    let origin = f.file.file.origin();
    // A bundled file an override replaced still says whether a pin exists (06.5), and its pin is the override's
    // (a project tool file states none of its own, 06.4).
    let bundled_pin = f.replaced.clone().and_then(|b| {
        let wire = ctx.reader.read::<wt::ToolFile>(Kind::Tool, &b.file, b.content.as_bytes(), &mut ctx.issues)?;
        let package = package_of(&wire, &b.file, ctx);
        compile_pin(&wire, package.as_ref(), &id, &b.file, ctx)
    });
    let written = ctx.reader.yaml_of(&f.file.file, f.file.content.as_bytes(), &mut ctx.issues)?;
    if origin == Origin::Project {
        project_sections(&f, &id, &written, ctx);
    }
    let wire = ctx.reader.value::<wt::ToolFile>(Kind::Tool, &f.file.file, &written, &mut ctx.issues)?;
    Some(ReadTool { id, found: f, origin, wire, bundled_pin })
}

/// 06.4: a project tool file holds nothing Forge downloads, installs or serves with, whatever the section holds (so before the schema,
/// which an invalid section fails).
fn project_sections(f: &Found, id: &ToolId, written: &serde_json::Value, ctx: &mut Ctx<'_>) {
    for section in
        ["pin", "on_path_when", "installer", "language_server", "mcp"].into_iter().filter(|k| written.get(k).is_some())
    {
        ctx.issues.error(
            &f.file.file,
            ptr("", section),
            format!(
                "invalid tool: {id} says `{section}`; Forge downloads and serves only what its bundled packs declare"
            ),
        );
    }
}

/// One tool's sections, compiled.
fn tool(t: ReadTool, pinned: &BTreeSet<ToolId>, ctx: &mut Ctx<'_>) -> Tool {
    let ReadTool { id, found: f, origin, wire: mut w, bundled_pin } = t;
    let file = f.file.file.clone();
    if let Some(i) = w.source.iter().position(|s| *s == Source::Pinned) {
        let why = match origin {
            Origin::Project if !pinned.contains(&id) => {
                Some(format!("invalid tool: {id} pins a release no bundled pack pins"))
            }
            Origin::Bundled if w.pin.is_none() => Some("pinned needs a pin".to_owned()),
            _ => None,
        };
        if let Some(why) = why {
            ctx.issues.error(&file, ptr("/source", i), why);
        }
    }
    let package = package_of(&w, &file, ctx);
    let substitutes = w
        .substitutes
        .iter()
        .flatten()
        .enumerate()
        .filter_map(|(i, s)| substitute(s, ptr("/substitutes", i), &file, ctx))
        .collect();
    let operations = operations(&w, &file, ctx);
    check_releases(&w, &file, ctx);
    check_templates(&w, &file, ctx);
    check_values(w.values.as_ref(), &file, ctx);
    if let Some(audit) = &w.audit {
        check_audit(audit, &operations, &file, ctx);
    }
    let usage = match w.usage.take() {
        None => Usage::Default,
        Some(None) => Usage::None,
        Some(Some(u)) => Usage::Signature { exit: u.exit, pattern: u.pattern },
    };
    // 06.73: a tool that runs says how its failure reads
    let errors = w.errors.take().map(|e| Errors { stream: e.stream, lines: e.lines });
    if errors.is_none() && !operations.is_empty() {
        ctx.issues.error(
            &file,
            "",
            "a tool with operations declares `errors: {stream, lines?}`: where and how its failure reads (06.73)",
        );
    }
    let config_of =
        |from: Option<&Version>, c| config(c, &from.map_or("/config".to_owned(), |v| ptr("/config", v)), &file, ctx);
    let configs = w.config.take().unwrap_or_default().map(config_of);
    let newest = configs.values().next_back().cloned();
    let pin = if origin == Origin::Bundled { compile_pin(&w, package.as_ref(), &id, &file, ctx) } else { bundled_pin };
    check_served(&operations, w.language_server.as_ref(), &file, ctx);
    if let Some(serves) = &w.language_server {
        check_language_server(serves, &|name| is_value(name, w.values.as_ref()), (&file, &f.owner), ctx);
    }
    let mcp = w.mcp.take().map(|m| mcp(m, &file, ctx));
    let requires = (w.requires.iter().flat_map(OneOrMany::as_slice).enumerate())
        .filter_map(|(i, n)| {
            let at = ptr("/requires", i);
            if n.range.is_none() {
                let why = format!("{n} says no version: write those the tool works with (06.158)");
                ctx.issues.error(&file, at.clone(), why);
            }
            resolved(n, &file, at, ctx)
        })
        .collect();
    let preferred = w.preferred.as_ref().and_then(|p| {
        let tool = ctx.resolve::<ToolId>(&p.tool, &file, "/preferred/tool".into())?;
        let guide = crate::model::tool_release::Guide { guide: p.guide.clone(), sources: p.sources.clone() };
        Some(crate::model::support::Preferred { tool, guide })
    });
    Tool {
        label: w.label.clone().unwrap_or_else(|| id.to_string()),
        provenance: f.provenance(),
        description: w.description.clone(),
        sources: w.source.clone(),
        programs: w.programs.take().unwrap_or_else(|| vec![id.to_string()]),
        runtime: w.runtime.take(),
        package,
        substitutes,
        version: w.version.take().unwrap_or_default(),
        releases: w.releases.take(),
        operations,
        usage,
        errors,
        env: w.env.take().into_iter().flatten().collect(),
        codes: Codes { added: std::mem::take(&mut w.codes), renamed: std::mem::take(&mut w.renamed) },
        config: newest,
        configs,
        audit: w.audit.take(),
        pin,
        language_server: w.language_server.take(),
        mcp,
        values: w.values.take().unwrap_or_default().into_iter().collect(),
        requires,
        preferred,
        id,
    }
}

/// A `config` section, the format of each of its locations resolved. What Forge writes in a project's config is taken
/// out with no pack read, the file's name alone saying its dialect (06.149): each config it may write in has a name
/// that says the tool's.
pub(super) fn config(mut c: Config, p: &str, file: &FileRef, ctx: &mut Ctx<'_>) -> Config {
    c.locations = locations(c.locations, p, file, ctx);
    if c.layering.is_none() {
        return c;
    }
    let places = c.locations.iter().enumerate().map(|(i, l)| (ptr(&ptr(&ptr(p, "locations"), i), "file"), &l.file));
    for (at, name) in places.chain(c.create.iter().map(|name| (ptr(p, "create"), name))) {
        let said = DialectKind::of_config(name);
        if said.is_none() || said != c.dialect() {
            let m =
                format!("{name}: its extension does not say the format the tool's settings are written in (06.149)");
            ctx.issues.error(file, at, m);
        }
    }
    c
}

/// Config locations written under `p`, each with the format the `config-formats` data gives its file: a table is read
/// in it, so its file has one.
pub(super) fn locations(mut all: Vec<Location>, p: &str, file: &FileRef, ctx: &mut Ctx<'_>) -> Vec<Location> {
    for (i, l) in all.iter_mut().enumerate() {
        l.format = ctx.names.engine.format_of(&l.file);
        if l.format.is_none() && matches!(l.within, Within::Table(_)) {
            let why = "has no format: a config-formats entry gives it by its name or extension (03.59)";
            ctx.issues.error(file, ptr(&ptr(&ptr(p, "locations"), i), "file"), format!("{} {why}", l.file));
        }
        if let (Within::Table(name), Some(DataFormat::Ini)) = (&l.within, l.format) {
            l.within = Within::Section(name.segments().join("."));
        }
    }
    all
}

fn substitute(s: &wt::Substitute, p: String, file: &FileRef, ctx: &mut Ctx<'_>) -> Option<Substitute> {
    let tool = ctx.resolve::<ToolId>(&s.tool, file, ptr(&p, "tool"))?;
    let when = ctx.run(Some(&s.when), file, ptr(&p, "when"), Site::Substitute);
    Some(Substitute { tool, when })
}

/// The `audit` section: its operations are the tool's, the audited one says its findings, its texts name parts of its
/// codes.
fn check_audit(a: &Audit, operations: &BTreeMap<OpName, Operation>, file: &FileRef, ctx: &mut Ctx<'_>) {
    let audited = declared_op(a.op.as_str(), operations, file, "/audit/op".into(), ctx);
    if audited.and_then(|op| operations.get(&op)).is_some_and(|o| o.findings.is_none()) {
        ctx.issues.error(file, "/audit/op", format!("{} says no findings, so nothing audits its codes (06.110)", a.op));
    }
    for eco in a.applies.deps.keys() {
        ctx.resolve::<EcosystemId>(eco.as_str(), file, ptr("/audit/applies/deps", eco));
    }
    let Some(effective) = &a.effective else { return };
    if let Some(op) = &effective.op {
        declared_op(op.as_str(), operations, file, "/audit/effective/op".into(), ctx);
    }
    for (i, at) in effective.at.iter().enumerate() {
        for (pointer, name) in at.unknown() {
            let why = format!("{{{name}}} is neither the code nor a named group of its pattern (06.145)");
            ctx.issues.error(file, format!("/audit/effective/at/{i}{pointer}"), why);
        }
    }
}

/// The values the texts of an entry of `values` name are values of the tool (06.150).
fn check_values(values: Option<&IndexMap<String, FromTool>>, file: &FileRef, ctx: &mut Ctx<'_>) {
    for (name, p) in values.into_iter().flatten() {
        let args = p.with.iter().enumerate();
        let args = args.flat_map(|(i, a)| a.holes().map(move |h| (format!("with/{i}"), h)));
        let globs = p.kept_by.iter().enumerate().flat_map(|(i, g)| g.holes().map(move |h| (format!("kept_by/{i}"), h)));
        for (at, hole) in args.chain(globs).filter(|(_, h)| !is_value(h.as_str(), values)) {
            let why = format!("{{{}}} is no value of this tool (06.150)", hole.as_str());
            ctx.issues.error(file, format!("{}/{at}", ptr("/values", name)), why);
        }
    }
}

/// `package`, its ecosystem resolved.
fn resolved(package: &Package, file: &FileRef, at: String, ctx: &mut Ctx<'_>) -> Option<PackageOf> {
    let ecosystem = ctx.resolve::<EcosystemId>(&package.of, file, at)?;
    Some(PackageOf { ecosystem, name: package.name.clone(), range: package.range.clone() })
}

/// The tool's `package`: a name alone, its versions being those `releases` says.
fn package_of(w: &wt::ToolFile, file: &FileRef, ctx: &mut Ctx<'_>) -> Option<PackageOf> {
    let package = w.package.as_ref()?;
    if package.range.is_some() {
        ctx.issues.error(file, "/package", format!("{package} says versions: a tool's are in `releases.covers`"));
    }
    resolved(package, file, "/package".into(), ctx)
}

/// A tool file's pin, if it has one.
fn compile_pin(
    w: &wt::ToolFile,
    package: Option<&PackageOf>,
    tool: &ToolId,
    file: &FileRef,
    ctx: &mut Ctx<'_>,
) -> Option<Pin> {
    let Some(pin) = w.pin.as_ref() else {
        for (key, given) in [("on_path_when", w.on_path_when.is_some()), ("installer", w.installer.is_some())] {
            if given {
                ctx.issues.error(file, ptr("", key), format!("`{key}` is about Forge's own copy: the tool has no pin"));
            }
        }
        return None;
    };
    let Some(source) = pin.source(package) else {
        ctx.issues.error(
            file,
            "/pin",
            "a pin is a download (`url`, `assets`), or the tool's `package`: it has neither",
        );
        return None;
    };
    let on_path_when = w.on_path_when.as_ref().map(|c| ctx.plan(Some(c), file, "/on_path_when".into(), Site::OnPath));
    Some(Pin {
        tool: tool.clone(),
        version: pin.version.clone(),
        source,
        program: w.programs.iter().flatten().next().cloned().unwrap_or_else(|| tool.to_string()),
        linked: pin.linked.clone(),
        installer: w.installer.clone(),
        on_path_when,
    })
}
