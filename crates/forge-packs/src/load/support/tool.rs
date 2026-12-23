//! Tools (spec 06): a tool file's sections, its readers and its provision.

use std::collections::{BTreeMap, BTreeSet};

use super::versions::{check_templates, operations, version, versions};
use crate::ids::{EcosystemId, OpName, RoleName, ToolId};
use crate::issues::{Origin, ptr};
use crate::load::{Ctx, Found};
use crate::model::code::kind;
use crate::model::condition::Site;
use crate::model::ecosystem::EnvEntry;
use crate::model::support::{
    Codes, Errors, Operation, Rename, ServedAsk, SourceSpec, Substitute, SubstituteWhen, Tool, Usage,
};
use crate::model::tool_provision::{Provision, ProvisionFile};
use crate::model::tool_reader::WrittenFrom;
use crate::model::values::Pattern;
use crate::wire::{Kind, tool as wt};

/// A tool file read, before its sections are compiled.
struct ReadTool {
    id: ToolId,
    found: Found,
    origin: Origin,
    wire: wt::ToolFile,
    /// The pin of the bundled file an override replaced (06.5, resolution 104).
    bundled_pin: Option<Provision>,
}

/// Tools: one pack each (02.4, 06.2), a project pack's replacing a bundled one (06.3, 02.30).
pub(crate) fn compile_tools(found: Vec<Found>, envs: &[EnvEntry], ctx: &mut Ctx<'_>) -> BTreeMap<ToolId, Tool> {
    let read: Vec<ReadTool> = found.into_iter().filter_map(|f| read_tool(f, ctx)).collect();
    // The tools a release is pinned for: a bundled file's provision, or the one an override replaced.
    let provisioned: BTreeSet<ToolId> = read
        .iter()
        .filter(|t| (t.origin == Origin::Bundled && t.wire.provision.is_some()) || t.bundled_pin.is_some())
        .map(|t| t.id.clone())
        .collect();
    check_providers(&read, ctx);
    check_cycles(&read, envs, ctx);
    read.into_iter().map(|t| (t.id.clone(), tool(t, &provisioned, ctx))).collect()
}

/// 06.151: a `provided` value names another loaded tool and one of its operations, as an operation call must (06.40,
/// 06.41).
fn check_providers(read: &[ReadTool], ctx: &mut Ctx<'_>) {
    for t in read {
        for (name, p) in t.wire.provided.iter().flatten() {
            let from = read.iter().find(|o| o.id.as_str() == p.from.tool);
            let has = |o: &ReadTool| o.wire.operations.as_ref().is_some_and(|ops| ops.contains_key(&p.from.op));
            let why = match from {
                None => format!("invalid tool: {} provides {name} from {}, which no pack defines", t.id, p.from.tool),
                Some(o) if !has(o) => format!("invalid tool: {} has no operation {}", o.id, p.from.op),
                Some(_) => continue,
            };
            ctx.issues.error(&t.found.file.file, ptr(&ptr("/provided", name), "from"), why);
        }
    }
}

/// The tools resolving `t` resolves first, each with how: its `provided` values' providers (06.151), and, for a
/// tool with a `project` source, the Forge tool that is the first word of a `launch` of an environment of an
/// ecosystem it names a package of, or of any when it names none (06.18).
fn needs<'r>(t: &'r ReadTool, envs: &'r [EnvEntry]) -> Vec<(&'r str, String)> {
    let mut out: Vec<(&str, String)> = t
        .wire
        .provided
        .iter()
        .flatten()
        .map(|(name, p)| (p.from.tool.as_str(), format!("provides {name} from")))
        .collect();
    let project = t
        .wire
        .source
        .iter()
        .any(|s| matches!(s, wt::SourceEntry::Bare(wt::SourceKind::Project) | wt::SourceEntry::Project(_)));
    if project {
        let named =
            |eco: &EcosystemId| t.wire.packages.as_ref().is_none_or(|p| p.is_empty() || p.contains_key(eco.as_str()));
        for env in envs.iter().filter(|e| named(&e.ecosystem)) {
            if let Some(first) = env.launch.as_ref().and_then(|l| l.first()).filter(|w| *w != t.id.as_str()) {
                out.push((first.as_str(), format!("is launched ({} {}) by", env.ecosystem, env.manager)));
            }
        }
    }
    out
}

/// 06.151, 06.18: no tool leads back to itself through the providers of its `provided` values and the launchers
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
    // (resolution 104: a project tool file states no provision of its own, 06.4).
    let bundled_pin = f.replaced.clone().and_then(|b| {
        let (wire, _) =
            ctx.reader.read_raw::<wt::ToolFile>(Kind::Tool, &b.file, b.content.as_bytes(), &mut ctx.issues)?;
        compile_provision(wire.provision.as_ref()?, &id, &b.file, ctx)
    });
    if origin == Origin::Project {
        project_sections(&f, &id, ctx);
    }
    let (wire, _) =
        ctx.reader.read_raw::<wt::ToolFile>(Kind::Tool, &f.file.file, f.file.content.as_bytes(), &mut ctx.issues)?;
    Some(ReadTool { id, found: f, origin, wire, bundled_pin })
}

/// 06.4: a project tool file holds no provision or serve section, whatever the section holds (so before the schema,
/// which an invalid section fails).
fn project_sections(f: &Found, id: &ToolId, ctx: &mut Ctx<'_>) {
    let value =
        crate::wire::Reader::yaml(&f.file.file, f.file.content.as_bytes(), &mut crate::issues::Issues::default());
    for section in ["provision", "serve"].into_iter().filter(|k| value.as_ref().is_some_and(|v| v.get(k).is_some())) {
        ctx.issues.error(
            &f.file.file,
            ptr("", section),
            format!("invalid tool: {id} has a {section} section; Forge downloads and serves only what its bundled packs declare"),
        );
    }
}

/// One tool's sections, compiled.
fn tool(t: ReadTool, provisioned: &BTreeSet<ToolId>, ctx: &mut Ctx<'_>) -> Tool {
    let ReadTool { id, found: f, origin, wire: mut w, bundled_pin } = t;
    let file = f.file.file.clone();
    let here = (&id, origin, w.provision.is_some(), provisioned.contains(&id));
    let sources = w.source.iter().enumerate().map(|(i, s)| source(s, ptr("/source", i), here, &file, ctx)).collect();
    let packages = w
        .packages
        .iter()
        .flatten()
        .filter_map(|(eco, pkg)| Some((ctx.resolve::<EcosystemId>(eco, &file, ptr("/packages", eco))?, pkg.clone())))
        .collect();
    let substitutes = w
        .substitutes
        .iter()
        .flatten()
        .enumerate()
        .filter_map(|(i, s)| substitute(s, ptr("/substitutes", i), &file, ctx))
        .collect();
    let operations = operations(&w, &file, ctx);
    let versions = w.versions.as_ref().and_then(|v| versions(v, &operations, &file, ctx));
    check_templates(&w, &file, ctx);
    let usage = usage(w.usage.as_ref(), &file, ctx);
    // 06.73: a tool that runs says how its failure reads
    let errors = w.errors.take().map(|e| Errors { stream: e.stream, lines: e.lines });
    if errors.is_none() && !operations.is_empty() {
        ctx.issues.error(
            &file,
            "",
            "a tool with operations declares `errors: {stream, lines?}`: where and how its failure reads (06.73)",
        );
    }
    let codes = w.codes.as_ref().map(|c| codes(c, &file, ctx)).unwrap_or_default();
    let readers =
        w.read.take().into_iter().flatten().filter_map(|(name, r)| reader(&name, r, &operations, &file, ctx)).collect();
    let provision = match (&w.provision, origin) {
        (Some(pv), Origin::Bundled) => compile_provision(pv, &id, &file, ctx),
        _ => bundled_pin,
    };
    check_served(&operations, w.serve.as_ref(), &file, ctx);
    let needs = (w.needs.iter().flatten().enumerate())
        .filter_map(|(i, n)| {
            let ecosystem = ctx.resolve(&n.ecosystem, &file, format!("/needs/{i}/ecosystem"))?;
            let from = version(&n.from, &file, format!("/needs/{i}/from"), ctx)?;
            Some(crate::model::support::Need { ecosystem, name: n.name.clone(), from })
        })
        .collect();
    let preferred = w.preferred.as_ref().and_then(|p| {
        let tool = ctx.resolve::<ToolId>(&p.tool, &file, "/preferred/tool".into())?;
        let guide = crate::model::support::Guide { guide: p.guide.clone(), sources: p.sources.clone() };
        Some(crate::model::support::Preferred { tool, guide })
    });
    let type_service = w
        .serve
        .as_ref()
        .and_then(|s| s.types.as_ref())
        .and_then(|t| t.code.as_ref())
        .and_then(|code| ctx.code_ref::<kind::TypeService>(code, &f.owner, &file, "/serve/types/code".into()));
    Tool {
        label: w.label.clone().unwrap_or_else(|| id.to_string()),
        provenance: f.provenance(),
        description: w.description.clone(),
        sources,
        packages,
        substitutes,
        version: w.version.take().unwrap_or_default(),
        versions,
        operations,
        usage,
        errors,
        env: w.env.take().into_iter().flatten().collect(),
        codes,
        config: w.config.take(),
        audit: w.audit.take(),
        readers,
        diagnostics: w.diagnostics.take().unwrap_or_default(),
        provision,
        serve: w.serve.take(),
        type_service,
        provided: w.provided.clone().unwrap_or_default().into_iter().collect(),
        needs,
        preferred,
        id,
    }
}

/// 06.155: an operation's `served.by` names a server of the tool's `serve.types`; so does `serve.lsp.server`
/// (06.133).
fn check_served(
    operations: &BTreeMap<OpName, Operation>,
    serve: Option<&crate::model::tool_serve::Serve>,
    file: &crate::issues::FileRef,
    ctx: &mut Ctx<'_>,
) {
    // 10.33, 10.56: apply owns these files, and an owned file is below a dot directory
    for path in serve.and_then(|s| s.mcp.as_ref()).into_iter().flat_map(|m| m.files.keys()) {
        if !forge_core::relpath::in_dot_dir(path) {
            let why = "Forge writes a server's files below a dot directory only (`.<server>/<file>`)";
            ctx.issues.error(file, format!("/serve/mcp/files/{}", path.replace('/', "~1")), why.to_owned());
        }
    }
    let types = serve.and_then(|s| s.types.as_ref());
    if let Some(lsp) = serve.and_then(|s| s.lsp.as_ref())
        && types.and_then(|t| t.server(&lsp.server)).is_none()
    {
        let why = format!("{} is not a server of this tool's serve.types", lsp.server);
        ctx.issues.error(file, "/serve/lsp/server".to_owned(), why);
    }
    for (op, served) in operations.iter().filter_map(|(op, o)| Some((op, o.served.as_ref()?))) {
        if serve.and_then(|s| s.types.as_ref()).and_then(|t| t.server(&served.by)).is_none() {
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
        match &served.files {
            Some(_) if !served.ask.per_file() => {
                let p = format!("/operations/{op}/served/files");
                ctx.issues.error(file, p, "a whole-project ask lists no files".to_owned());
            }
            Some(list) if !operations.keys().any(|o| o.as_str() == list) => {
                let p = format!("/operations/{op}/served/files");
                ctx.issues.error(file, p, format!("{list} is not an operation of this tool"));
            }
            _ => {}
        }
    }
}

/// One `source` entry: `pinned` needs a pin, a bundled provision or the one a project file's tool keeps.
fn source(
    s: &wt::SourceEntry,
    p: String,
    (id, origin, has_provision, provisioned): (&ToolId, Origin, bool, bool),
    file: &crate::issues::FileRef,
    ctx: &mut Ctx<'_>,
) -> SourceSpec {
    match s {
        wt::SourceEntry::Bare(wt::SourceKind::Project) => SourceSpec::Project { declared: false, runtime: None },
        wt::SourceEntry::Bare(wt::SourceKind::Pinned) => {
            if origin == Origin::Project && !provisioned {
                ctx.issues.error(file, p.clone(), format!("invalid tool: {id} pins a release no bundled pack pins"));
            }
            if origin == Origin::Bundled && !has_provision {
                ctx.issues.error(file, p, "pinned needs a provision section");
            }
            SourceSpec::Pinned
        }
        wt::SourceEntry::Bare(wt::SourceKind::Path) => SourceSpec::Path { names: vec![id.to_string()] },
        wt::SourceEntry::Project(p) => {
            SourceSpec::Project { declared: p.project.declared.is_some(), runtime: p.project.runtime.clone() }
        }
        wt::SourceEntry::Path(p) => SourceSpec::Path { names: p.path.path_names.clone() },
    }
}

/// One substitute: when a condition holds, or when the tool is unavailable, one of them.
fn substitute(s: &wt::Substitute, p: String, file: &crate::issues::FileRef, ctx: &mut Ctx<'_>) -> Option<Substitute> {
    let tool = ctx.resolve::<ToolId>(&s.tool, file, ptr(&p, "tool"))?;
    let when = match (&s.when, s.when_unavailable) {
        (Some(c), None) => SubstituteWhen::Holds(ctx.run(Some(c), file, ptr(&p, "when"), Site::Substitute)),
        (None, Some(_)) => SubstituteWhen::Unavailable,
        _ => {
            ctx.issues.error(file, p, "a substitute gives when or when_unavailable: true, one of them");
            return None;
        }
    };
    Some(Substitute { tool, when })
}

/// `usage`: absent, the default; null, none; else its exit and signature pattern.
fn usage(u: Option<&Option<wt::Usage>>, file: &crate::issues::FileRef, ctx: &mut Ctx<'_>) -> Usage {
    match u {
        None => Usage::Default,
        Some(None) => Usage::None,
        Some(Some(u)) => match Pattern::new(&u.pattern) {
            Ok(pattern) => Usage::Signature { exit: u.exit.clone(), pattern },
            Err(e) => {
                ctx.issues.error(file, "/usage/pattern", e.to_string());
                Usage::Default
            }
        },
    }
}

/// `codes`: the list, each code's first version, and the renames.
fn codes(c: &wt::Codes, file: &crate::issues::FileRef, ctx: &mut Ctx<'_>) -> Codes {
    let since = c
        .since
        .iter()
        .filter_map(|(code, s)| Some((code.clone(), version(&s.since, file, format!("/codes/{code}/since"), ctx)?)))
        .collect();
    let renames = c
        .renames
        .iter()
        .flatten()
        .enumerate()
        .filter_map(|(i, r)| {
            let since = version(&r.since, file, format!("/codes/renames/{i}/since"), ctx)?;
            Some(Rename { code: r.code.clone(), since, earlier: r.earlier.clone() })
        })
        .collect();
    Codes { list: c.list.clone(), since, renames }
}

/// One reader: of a declared operation; its `when`, the data it writes from and keeps, and its role resolve.
fn reader(
    name: &str,
    mut r: crate::model::tool_reader::Reader,
    operations: &BTreeMap<OpName, Operation>,
    file: &crate::issues::FileRef,
    ctx: &mut Ctx<'_>,
) -> Option<(OpName, crate::model::tool_reader::Reader)> {
    let p = ptr("/read", name);
    let op = OpName::parse(name).map_err(|e| ctx.issues.error(file, p.clone(), e.to_string())).ok()?;
    if !operations.contains_key(&op) {
        ctx.issues.error(file, p, format!("the operation {name} is not declared in operations"));
        return None;
    }
    r.when = ctx.run(r.when_file.as_ref(), file, ptr(&p, "when"), Site::Reader);
    for (k, written) in &r.writes {
        if let WrittenFrom::Data(d) = &written.from
            && let Some(entry) = ctx.data_entry(d, file, format!("{p}/writes/{k}/data"))
        {
            r.data.push(entry.data().clone());
        }
    }
    if let Some(keep) = &r.keep
        && let Some(entry) = ctx.data_entry(keep, file, ptr(&p, "keep"))
    {
        r.data.push(entry.data().clone());
    }
    if let Some(role) = &r.role {
        ctx.resolve::<RoleName>(role.strip_prefix('@').unwrap_or(role), file, ptr(&p, "role"));
    }
    Some((op, r))
}

fn compile_provision(
    pv: &ProvisionFile,
    tool: &ToolId,
    file: &crate::issues::FileRef,
    ctx: &mut Ctx<'_>,
) -> Option<Provision> {
    let Some(source) = pv.source(tool.as_str()) else {
        ctx.issues.error(file, "/provision", "exactly one of release and package is given");
        return None;
    };
    let expose =
        pv.expose.as_ref().map(|e| ctx.plan(Some(&e.when), file, "/provision/expose/when".into(), Site::Expose));
    Some(Provision {
        tool: tool.clone(),
        version: pv.version.clone(),
        source,
        path: pv.path.clone().unwrap_or_default(),
        installs: pv.installs.clone(),
        expose,
    })
}
