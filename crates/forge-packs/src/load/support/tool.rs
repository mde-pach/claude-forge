//! Tools (spec 06): a tool file's sections, its readers and its provision.

use std::collections::{BTreeMap, BTreeSet};

use indexmap::IndexMap;

use super::serve::{check_serve, check_served};
use super::versions::{check_templates, declared_op, is_value, operations, version, versions};
use crate::ids::{EcosystemId, OpName, ToolId};
use crate::issues::{FileRef, Origin, ptr};
use crate::load::{Ctx, Found};
use crate::model::code::kind;
use crate::model::condition::Site;
use crate::model::ecosystem::EnvEntry;
use crate::model::support::{Codes, Errors, Operation, Provided, Rename, SourceSpec, Substitute, Tool, Usage};
use crate::model::tool_audit::Audit;
use crate::model::tool_config::{Config, DialectKind, Location, Within};
use crate::model::tool_diagnostics::Diagnostics;
use crate::model::tool_provision::{Provision, ProvisionFile};
use crate::model::tool_reader::{LineRead, Reader, Written, WrittenFrom};
use crate::wire::{Kind, tool as wt};

/// A tool file read, before its sections are compiled.
struct ReadTool {
    id: ToolId,
    found: Found,
    origin: Origin,
    wire: wt::ToolFile,
    /// The pin of the bundled file an override replaced (06.5).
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
            let from = read.iter().find(|o| o.id.as_str() == p.from.tool.as_str());
            let has = |o: &ReadTool| o.wire.operations.as_ref().is_some_and(|ops| ops.contains_key(p.from.op.as_str()));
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
            if let Some(first) = env.launch.as_ref().and_then(|l| l.first()).filter(|w| w.as_str() != t.id.as_str()) {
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
    // (a project tool file states none of its own, 06.4).
    let bundled_pin = f.replaced.clone().and_then(|b| {
        let wire = ctx.reader.read::<wt::ToolFile>(Kind::Tool, &b.file, b.content.as_bytes(), &mut ctx.issues)?;
        compile_provision(wire.provision.as_ref()?, &id, &b.file, ctx)
    });
    let written = ctx.reader.yaml_of(&f.file.file, f.file.content.as_bytes(), &mut ctx.issues)?;
    if origin == Origin::Project {
        project_sections(&f, &id, &written, ctx);
    }
    let wire = ctx.reader.value::<wt::ToolFile>(Kind::Tool, &f.file.file, &written, &mut ctx.issues)?;
    Some(ReadTool { id, found: f, origin, wire, bundled_pin })
}

/// 06.4: a project tool file holds no provision or serve section, whatever the section holds (so before the schema,
/// which an invalid section fails).
fn project_sections(f: &Found, id: &ToolId, written: &serde_json::Value, ctx: &mut Ctx<'_>) {
    for section in ["provision", "serve"].into_iter().filter(|k| written.get(k).is_some()) {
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
    check_provided(w.provided.as_ref(), &file, ctx);
    if let Some(audit) = &w.audit {
        check_audit(audit, &operations, &file, ctx);
    }
    for (at, name) in w.diagnostics.iter().flat_map(Diagnostics::unknown) {
        ctx.issues.error(&file, format!("/diagnostics{at}"), format!("{name} is read by nothing here (06.80)"));
    }
    if let Some(u) = w.diagnostics.as_ref().and_then(|d| d.unresolved.as_ref()) {
        ctx.resolve::<EcosystemId>(u.ecosystem.as_str(), &file, "/diagnostics/unresolved/ecosystem".into());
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
    let codes = w.codes.as_ref().map(|c| codes(c, &file, ctx)).unwrap_or_default();
    let readers =
        w.read.take().into_iter().flatten().filter_map(|(name, r)| reader(&name, r, &operations, &file, ctx)).collect();
    let provision = match (&w.provision, origin) {
        (Some(pv), Origin::Bundled) => compile_provision(pv, &id, &file, ctx),
        _ => bundled_pin,
    };
    check_served(&operations, w.serve.as_ref(), &file, ctx);
    if let Some(serve) = &w.serve {
        check_serve(serve, &|name| is_value(name, w.provided.as_ref()), &file, ctx);
    }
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
        config: w.config.take().map(|c| config(c, "/config", &file, ctx)),
        audit: w.audit.take(),
        readers,
        diagnostics: w.diagnostics.take().unwrap_or_default(),
        provision,
        serve: w.serve.take(),
        type_service,
        provided: w.provided.take().unwrap_or_default().into_iter().collect(),
        needs,
        preferred,
        id,
    }
}

/// A `config` section, the format of each of its locations resolved. What Forge writes in a project's config is taken
/// out with no pack read, the file's name alone saying its dialect (06.149): each config it may write in has a name
/// that says the tool's, and a tool Forge writes for has a dialect.
pub(super) fn config(mut c: Config, p: &str, file: &FileRef, ctx: &mut Ctx<'_>) -> Config {
    c.locations = locations(c.locations, p, file, ctx);
    if c.layering.is_none() {
        return c;
    }
    let mut places = c.locations.iter().enumerate().map(|(i, l)| (ptr(&ptr(&ptr(p, "locations"), i), "file"), &l.file));
    let Some(dialect) = c.dialect_kind() else {
        let at = places.next().map_or_else(|| ptr(p, "layering"), |(at, _)| at);
        ctx.issues.error(file, at, "a tool with a `layering` has a `dialect`, or a first location whose name says it: the one Forge writes its settings in and takes them out in (06.149)");
        return c;
    };
    for (at, name) in places.chain(c.create.iter().map(|name| (ptr(p, "create"), name))) {
        if DialectKind::of_config(name) != Some(dialect) {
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
    }
    all
}

/// One `source` entry: `pinned` needs a pin, a bundled provision or the one a project file's tool keeps.
fn source(
    s: &wt::SourceEntry,
    p: String,
    (id, origin, has_provision, provisioned): (&ToolId, Origin, bool, bool),
    file: &FileRef,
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

fn substitute(s: &wt::Substitute, p: String, file: &FileRef, ctx: &mut Ctx<'_>) -> Option<Substitute> {
    let tool = ctx.resolve::<ToolId>(&s.tool, file, ptr(&p, "tool"))?;
    let when = ctx.run(Some(&s.when), file, ptr(&p, "when"), Site::Substitute);
    Some(Substitute { tool, when })
}

/// `codes`: each code's first version, and the renames.
fn codes(c: &wt::Codes, file: &FileRef, ctx: &mut Ctx<'_>) -> Codes {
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
    Codes { since, renames }
}

/// One reader: of a declared operation; its `when`, the data it writes from and keeps resolve, and its texts name fields
/// it reads.
fn reader(
    name: &str,
    mut r: Reader,
    operations: &BTreeMap<OpName, Operation>,
    file: &FileRef,
    ctx: &mut Ctx<'_>,
) -> Option<(OpName, Reader)> {
    let p = ptr("/read", name);
    let op = declared_op(name, operations, file, p.clone(), ctx)?;
    r.when = ctx.run(r.when_file.as_ref(), file, ptr(&p, "when"), Site::Reader);
    for (k, w) in std::mem::take(&mut r.writes_file) {
        let from = match (w.text, w.data, w.blocks) {
            (Some(t), _, _) => WrittenFrom::Text(t),
            (None, Some(d), _) => match ctx.data_entry(&d, file, format!("{p}/writes/{k}/data")) {
                Some(entry) => WrittenFrom::Data(entry),
                None => continue,
            },
            (None, None, Some(b)) => WrittenFrom::Blocks { files: b.files, keep: b.keep },
            (None, None, None) => WrittenFrom::Empty,
        };
        r.writes.insert(k, Written { file: w.file, from });
    }
    r.keep = r.keep_file.as_ref().and_then(|keep| ctx.data_entry(keep, file, ptr(&p, "keep")));
    check_fields(&p, &r.read, r.named(), file, ctx);
    Some((op, r))
}

/// The fields a reader's texts name (`named`, each with its pointer under `p`) are among those `read` gives.
fn check_fields(p: &str, read: &LineRead, named: Vec<(String, &str)>, file: &FileRef, ctx: &mut Ctx<'_>) {
    let fields = read.fields();
    for (at, name) in named.into_iter().filter(|(_, name)| !fields.contains(name)) {
        ctx.issues.error(file, format!("{p}{at}"), format!("{{{name}}} is no field this reader reads (06.75)"));
    }
}

/// The `audit` section: its operations are the tool's, its texts name fields its report reads and parts of its codes.
fn check_audit(a: &Audit, operations: &BTreeMap<OpName, Operation>, file: &FileRef, ctx: &mut Ctx<'_>) {
    declared_op(a.op.as_str(), operations, file, "/audit/op".into(), ctx);
    check_fields("/audit/report", &a.report.read, a.report.named(), file, ctx);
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

/// The values a `provided` entry's texts name are values of the tool (06.150).
fn check_provided(provided: Option<&IndexMap<String, Provided>>, file: &FileRef, ctx: &mut Ctx<'_>) {
    for (name, p) in provided.into_iter().flatten() {
        let args = p.from.args.iter().enumerate();
        let args = args.flat_map(|(i, a)| a.holes().map(move |h| (format!("from/args/{i}"), h)));
        let globs = p.kept_by.iter().enumerate().flat_map(|(i, g)| g.holes().map(move |h| (format!("kept_by/{i}"), h)));
        for (at, hole) in args.chain(globs).filter(|(_, h)| !is_value(h.as_str(), provided)) {
            let why = format!("{{{}}} is no value of this tool (06.150)", hole.as_str());
            ctx.issues.error(file, format!("{}/{at}", ptr("/provided", name)), why);
        }
    }
}

fn compile_provision(pv: &ProvisionFile, tool: &ToolId, file: &FileRef, ctx: &mut Ctx<'_>) -> Option<Provision> {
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
