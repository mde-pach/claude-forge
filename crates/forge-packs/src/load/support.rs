//! Roles (spec 03), tools and command models (spec 06).

use std::collections::{BTreeMap, BTreeSet};

use forge_core::version::Version;
use serde_json::Value;

use crate::ids::{CommandId, EcosystemId, FactName, OpName, RoleName, ToolId};
use crate::issues::{Origin, ptr};
use crate::load::{Ctx, Found, find_cycle, globs};
use crate::model::Section;
use crate::model::code::kind;
use crate::model::condition::Site;
use crate::model::support::{
    CodePlaces, Codes, CommandModel, OpFiles, Operation, Rename, Role, SourceSpec, Substitute, SubstituteWhen, Tool,
    Usage, VersionSpan, Versions, template_placeholders,
};
use crate::model::tool_provision::{Provision, ProvisionFile};
use crate::model::tool_reader::{ReportFile, WrittenFrom};
use crate::model::values::Pattern;
use crate::wire::{Kind, role as wr, tool as wt};

/// Roles: one pack each (02.4), a project-layer file overriding (02.29).
pub(crate) fn compile_roles(found: Vec<Found>, ctx: &mut Ctx<'_>) -> BTreeMap<RoleName, Role> {
    let mut out = BTreeMap::new();
    let mut edges: BTreeMap<RoleName, Vec<RoleName>> = BTreeMap::new();
    for f in found {
        let file = f.file.file.clone();
        let Ok(name) = RoleName::parse(&f.id) else {
            continue;
        };
        let Some(w) = ctx.reader.read::<wr::RoleFile>(Kind::Role, &file, f.file.content.as_bytes(), &mut ctx.issues)
        else {
            continue;
        };
        let files = match globs::role_files(w.files.as_deref().unwrap_or_default()) {
            Ok(g) => g,
            Err(e) => {
                ctx.issues.error(&file, "/files", e);
                continue;
            }
        };
        let mut part_of = Vec::new();
        for (i, p) in w.part_of.iter().flatten().enumerate() {
            part_of.extend(ctx.resolve::<RoleName>(p, &file, ptr("/part_of", i)));
        }
        edges.insert(name.clone(), part_of.clone());
        out.insert(
            name.clone(),
            Role {
                name,
                provenance: f.provenance(),
                description: w.description,
                files,
                config: w.config.unwrap_or_default(),
                part_of,
                markers: w.marks,
            },
        );
    }
    // 03.45: no cycle through part_of.
    let mut state = BTreeMap::new();
    for name in edges.keys() {
        if let Some(cycle) = find_cycle(name, &edges, &mut state, &mut Vec::new())
            && let Some(role) = out.get(name)
        {
            let path: Vec<String> = cycle.iter().map(ToString::to_string).collect();
            ctx.issues.error(
                &role.provenance.file,
                "/part_of",
                format!("part_of forms a cycle: {} (03.45)", path.join(" → ")),
            );
        }
    }
    out
}

/// A tool version: semver, or a shorter dotted version (`2.16`) read as its semver (`2.16.0`).
fn version(s: &str, file: &crate::issues::FileRef, pointer: String, ctx: &mut Ctx<'_>) -> Option<Version> {
    let dotted = s.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    match Version::parse(s) {
        Ok(v) => Some(v),
        Err(_) if dotted && Version::coerce(s).is_some() => Version::coerce(s),
        Err(e) => {
            ctx.issues.error(file, pointer, format!("the version {s:?} does not parse: {e}"));
            None
        }
    }
}

/// Tools: one pack each (02.4, 06.2), a project pack's replacing a bundled one (06.3, 02.30).
pub(crate) fn compile_tools(found: Vec<Found>, ctx: &mut Ctx<'_>) -> BTreeMap<ToolId, Tool> {
    let mut out = BTreeMap::new();
    let mut provisioned: BTreeSet<ToolId> = BTreeSet::new();
    let mut read: Vec<(ToolId, Found, Origin, wt::ToolFile, Value, Option<Provision>)> = Vec::new();
    for f in found {
        let Ok(id) = ToolId::parse(&f.id) else {
            continue;
        };
        let origin = f.file.file.origin();
        let replaced = f.replaced.clone();
        // A bundled file an override replaced still says whether a pin exists (06.5), and its pin is the
        // override's (resolution 104: a project tool file states no provision of its own, 06.4).
        let bundled_pin = replaced.and_then(|b| {
            let (wire, _) =
                ctx.reader.read_raw::<wt::ToolFile>(Kind::Tool, &b.file, b.content.as_bytes(), &mut ctx.issues)?;
            compile_provision(wire.provision.as_ref()?, &id, &b.file, ctx)
        });
        // 06.4: a project tool file holds no provision or serve section, whatever the section holds (so before
        // the schema, which an invalid section fails).
        if origin == Origin::Project {
            let value = crate::wire::Reader::yaml(
                &f.file.file,
                f.file.content.as_bytes(),
                &mut crate::issues::Issues::default(),
            );
            for section in
                ["provision", "serve"].into_iter().filter(|k| value.as_ref().is_some_and(|v| v.get(k).is_some()))
            {
                ctx.issues.error(
                    &f.file.file,
                    ptr("", section),
                    format!("invalid tool: {id} has a {section} section; Forge downloads and serves only what its bundled packs declare"),
                );
            }
        }
        if let Some((wire, raw)) =
            ctx.reader.read_raw::<wt::ToolFile>(Kind::Tool, &f.file.file, f.file.content.as_bytes(), &mut ctx.issues)
        {
            if (origin == Origin::Bundled && wire.provision.is_some()) || bundled_pin.is_some() {
                provisioned.insert(id.clone());
            }
            read.push((id, f, origin, wire, raw, bundled_pin));
        }
    }
    for (id, f, origin, mut w, raw, bundled_pin) in read {
        let file = f.file.file.clone();
        let owner = f.owner.clone();
        let mut sources = Vec::new();
        for (i, s) in w.source.iter().enumerate() {
            sources.push(match s {
                wt::SourceEntry::Bare(wt::SourceKind::Project) => {
                    SourceSpec::Project { configured: false, runtime: None }
                }
                wt::SourceEntry::Bare(wt::SourceKind::Pinned) => {
                    if origin == Origin::Project && !provisioned.contains(&id) {
                        ctx.issues.error(
                            &file,
                            ptr("/source", i),
                            format!("invalid tool: {id} pins a release no bundled pack pins"),
                        );
                    }
                    if origin == Origin::Bundled && w.provision.is_none() {
                        ctx.issues.error(&file, ptr("/source", i), "pinned needs a provision section");
                    }
                    SourceSpec::Pinned
                }
                wt::SourceEntry::Bare(wt::SourceKind::Path) => SourceSpec::Path { names: vec![id.to_string()] },
                wt::SourceEntry::Project(p) => SourceSpec::Project {
                    configured: p.project.configured.is_some(),
                    runtime: p.project.runtime.clone(),
                },
                wt::SourceEntry::Path(p) => SourceSpec::Path { names: p.path.path_names.clone() },
            });
        }
        let mut packages = BTreeMap::new();
        for (eco_name, pkg) in w.packages.iter().flatten() {
            if let Some(e) = ctx.resolve::<EcosystemId>(eco_name, &file, ptr("/packages", eco_name)) {
                packages.insert(e, pkg.clone());
            }
        }
        let mut substitutes = Vec::new();
        for (i, s) in w.substitutes.iter().flatten().enumerate() {
            let p = ptr("/substitutes", i);
            let Some(tool) = ctx.resolve::<ToolId>(&s.tool, &file, ptr(&p, "tool")) else {
                continue;
            };
            let when = match (&s.when, s.when_unavailable) {
                (Some(c), None) => SubstituteWhen::Holds(ctx.run(Some(c), &file, ptr(&p, "when"), Site::Substitute)),
                (None, Some(_)) => SubstituteWhen::Unavailable,
                _ => {
                    ctx.issues.error(&file, p, "a substitute gives when or when_unavailable: true, one of them");
                    continue;
                }
            };
            substitutes.push(Substitute { tool, when });
        }
        let mut operations = BTreeMap::new();
        for (name, op) in w.operations.iter().flatten() {
            let p = ptr("/operations", name);
            let Ok(n) = OpName::parse(name).map_err(|e| ctx.issues.error(&file, p.clone(), e.to_string())) else {
                continue;
            };
            let operation = Operation {
                params: op.params.unwrap_or(0),
                rest: op.rest == Some(true),
                files: op.files.unwrap_or_default(),
                stdin: op.stdin == Some(true),
                formats: op.formats.is_some(),
            };
            // 06.148: a formatting operation reads standard input and takes one file; a tool has at most one.
            if operation.formats && (!operation.stdin || operation.files != OpFiles::One) {
                ctx.issues.error(
                    &file,
                    ptr(&p, "formats"),
                    "an operation that formats reads standard input and takes one file (`stdin: true`, `files: one`)",
                );
            } else if operation.formats && operations.values().any(|o: &Operation| o.formats) {
                ctx.issues.error(&file, ptr(&p, "formats"), "a tool has one operation that formats");
            }
            operations.insert(n, operation);
        }
        let versions = w.versions.as_ref().and_then(|v| {
            let verified = version(&v.verified, &file, "/versions/verified".into(), ctx)?;
            let mut spans = Vec::new();
            for (i, r) in v.ranges.iter().enumerate() {
                let p = ptr("/versions/ranges", i);
                let Some(from) = version(&r.from, &file, ptr(&p, "from"), ctx) else {
                    continue;
                };
                let to = match &r.to {
                    Some(t) => match version(t, &file, ptr(&p, "to"), ctx) {
                        Some(t) => Some(t),
                        None => continue,
                    },
                    None => None,
                };
                let mut ops = BTreeMap::new();
                for (name, words) in &r.ops {
                    match OpName::parse(name) {
                        Ok(n) if operations.contains_key(&n) => {
                            ops.insert(n, words.clone());
                        }
                        _ => ctx.issues.error(
                            &file,
                            ptr(&ptr(&p, "ops"), name),
                            format!("the operation {name} is not declared in operations"),
                        ),
                    }
                }
                spans.push(VersionSpan { from, to, source: r.source.clone(), ops });
            }
            if spans.len() == v.ranges.len() {
                check_ranges(&spans, &operations, &file, ctx);
            }
            Some(Versions { verified, spans })
        });
        check_templates(&w, &file, ctx);
        let usage = match &w.usage {
            None => Usage::Default,
            Some(None) => Usage::None,
            Some(Some(u)) => match Pattern::new(&u.pattern) {
                Ok(pattern) => Usage::Signature { exit: u.exit.clone(), pattern },
                Err(e) => {
                    ctx.issues.error(&file, "/usage/pattern", e);
                    Usage::Default
                }
            },
        };
        let mut codes = Codes::default();
        if let Some(c) = &w.codes {
            codes.list = c.list.clone();
            for (code, s) in &c.since {
                if let Some(v) = version(&s.since, &file, format!("/codes/{code}/since"), ctx) {
                    codes.since.insert(code.clone(), v);
                }
            }
            for (i, r) in c.renames.iter().flatten().enumerate() {
                if let Some(since) = version(&r.since, &file, format!("/codes/renames/{i}/since"), ctx) {
                    codes.renames.push(Rename { code: r.code.clone(), since, earlier: r.earlier.clone() });
                }
            }
        }
        let code_keys = code_keys(&w);
        let code_places = CodePlaces {
            codes: w.audit.as_ref().and_then(|a| a.effective.as_ref()).is_some_and(|e| !e.at.is_empty()),
            options: w
                .audit
                .as_ref()
                .and_then(|a| a.effective.as_ref())
                .is_some_and(|e| e.at.iter().any(|c| c.options.is_some())),
        };
        let mut readers = BTreeMap::new();
        for (name, mut r) in w.read.take().into_iter().flatten() {
            let p = ptr("/read", &name);
            let Ok(op) = OpName::parse(&name).map_err(|e| ctx.issues.error(&file, p.clone(), e.to_string())) else {
                continue;
            };
            if !operations.contains_key(&op) {
                ctx.issues.error(&file, p, format!("the operation {name} is not declared in operations"));
                continue;
            }
            r.when = ctx.run(r.when_file.as_ref(), &file, ptr(&p, "when"), Site::Reader);
            for (k, written) in &r.writes {
                if let WrittenFrom::Data(d) = &written.from
                    && let Some((d, _)) = ctx.data_entry(d, &file, format!("{p}/writes/{k}/data"))
                {
                    r.data.push(d);
                }
            }
            if let Some(keep) = &r.keep
                && let Some((d, _)) = ctx.data_entry(keep, &file, ptr(&p, "keep"))
            {
                r.data.push(d);
            }
            if let Some(role) = &r.role {
                ctx.resolve::<RoleName>(role.strip_prefix('@').unwrap_or(role), &file, ptr(&p, "role"));
            }
            readers.insert(op, r);
        }
        let provision = match (&w.provision, origin) {
            (Some(pv), Origin::Bundled) => compile_provision(pv, &id, &file, ctx),
            _ => bundled_pin,
        };
        let type_service = w
            .serve
            .as_ref()
            .and_then(|s| s.types.as_ref())
            .and_then(|t| ctx.code_ref::<kind::TypeService>(&t.code, &owner, &file, "/serve/types/code".into()));
        out.insert(
            id.clone(),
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
                env: w.env.take().into_iter().flatten().collect(),
                direct: w.direct.take().map(|d| d.subcommands),
                codes,
                config: w.config.take(),
                audit: w.audit.take(),
                code_places,
                code_keys,
                readers,
                diagnostics: w.diagnostics.take().unwrap_or_default(),
                provision,
                serve: w.serve.as_ref().map(|_| Section::at(&raw, "/serve")),
                type_service,
                id,
            },
        );
    }
    out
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

/// The placeholder names a reader declares for its operation's template (06.38): its `writes`, `{report}` when it
/// reads a report, and the run's `{scratch}`, `{cache}` and `{dir}`.
const READER_NAMES: &[&str] = &["scratch", "cache", "dir"];

/// 06.33: the ranges are consecutive, oldest first, with no gap or overlap; only the last is open; each gives a
/// template (words or `null`) for every declared operation.
fn check_ranges(
    spans: &[VersionSpan],
    operations: &BTreeMap<OpName, Operation>,
    file: &crate::issues::FileRef,
    ctx: &mut Ctx<'_>,
) {
    for (i, s) in spans.iter().enumerate() {
        let p = ptr("/versions/ranges", i);
        let last = i + 1 == spans.len();
        match &s.to {
            None if !last => ctx.issues.error(
                file,
                ptr(&p, "to"),
                format!("the range from {} is open but not the last (06.33)", s.from),
            ),
            Some(to) if *to <= s.from => ctx.issues.error(
                file,
                ptr(&p, "to"),
                format!("the range from {} ends before it starts (06.33)", s.from),
            ),
            _ => {}
        }
        if let (Some(to), Some(next)) = (&s.to, spans.get(i + 1))
            && *to != next.from
        {
            ctx.issues.error(
                file,
                ptr(&p, "to"),
                format!("the range from {} ends at {to}, the next starts at {} (06.33)", s.from, next.from),
            );
        }
        for name in operations.keys().filter(|n| !s.ops.contains_key(*n)) {
            ctx.issues.error(
                file,
                ptr(&p, "ops"),
                format!("the range from {} gives no template for {name} (06.33)", s.from),
            );
        }
    }
}

/// 06.38: every placeholder of a template is declared by its operation (or by the operation's reader), and every
/// declared parameter, file and base is used.
fn check_templates(w: &wt::ToolFile, file: &crate::issues::FileRef, ctx: &mut Ctx<'_>) {
    let Some(v) = &w.versions else { return };
    let none = wt::OperationDecl::default();
    for (i, r) in v.ranges.iter().enumerate() {
        for (name, words) in &r.ops {
            let Some(words) = words else { continue };
            let decl = w.operations.as_ref().and_then(|o| o.get(name)).unwrap_or(&none);
            let reader = w.read.as_ref().and_then(|rd| rd.get(name));
            let used: Vec<&str> = words.iter().flat_map(|x| template_placeholders(x)).collect();
            let files = decl.files.unwrap_or_default();
            let declared = |n: &str| match n {
                "args" => decl.rest == Some(true),
                "file" => files == OpFiles::One,
                "files" => files == OpFiles::Many,
                "base" => decl.base == Some(true),
                "report" => reader.is_some_and(|r| r.report != ReportFile::Output),
                n => match n.parse::<u32>() {
                    Ok(k) => k >= 1 && k <= decl.params.unwrap_or(0),
                    Err(_) => reader.is_some_and(|r| READER_NAMES.contains(&n) || r.writes.contains_key(n)),
                },
            };
            let mut why: Vec<String> = used
                .iter()
                .filter(|n| !declared(n))
                .map(|n| format!("{{{n}}} is not declared by the operation {name}"))
                .collect();
            let mut needs: Vec<String> = (1..=decl.params.unwrap_or(0)).map(|k| k.to_string()).collect();
            match files {
                OpFiles::One => needs.push("file".into()),
                OpFiles::Many => needs.push("files".into()),
                OpFiles::None => {}
            }
            if decl.base == Some(true) {
                needs.push("base".into());
            }
            why.extend(
                needs
                    .iter()
                    .filter(|n| !used.contains(&n.as_str()))
                    .map(|n| format!("{{{n}}} is declared by the operation {name} but not used")),
            );
            why.dedup();
            for y in why {
                ctx.issues.error(file, ptr(&ptr(&ptr("/versions/ranges", i), "ops"), name), format!("{y} (06.38)"));
            }
        }
    }
}

/// The regular expressions of a reader, with their pointers (02.55).
/// Command models: one pack each, a project pack's or the project layer's replacing a bundled one (06.8, 02.29);
/// their facts exist (06.9).
pub(crate) fn compile_commands(found: Vec<Found>, ctx: &mut Ctx<'_>) -> BTreeMap<CommandId, CommandModel> {
    let mut out = BTreeMap::new();
    for f in found {
        let Ok(id) = CommandId::parse(&f.id) else {
            continue;
        };
        let file = f.file.file.clone();
        let Some(model) = ctx.reader.read::<crate::model::command::Command>(
            Kind::Command,
            &file,
            f.file.content.as_bytes(),
            &mut ctx.issues,
        ) else {
            continue;
        };
        if let Some(m) = &model.managed_by {
            ctx.resolve::<FactName>(m.as_str(), &file, "/managed_by".into());
        }
        if let Some(m) = &model.manager {
            ctx.resolve::<FactName>(m.fact.as_str(), &file, "/manager/fact".into());
        }
        for (i, d) in model.declared.iter().enumerate() {
            ctx.resolve::<FactName>(d.fact.as_str(), &file, format!("/declared/{i}/fact"));
        }
        out.insert(id.clone(), CommandModel { id, provenance: f.provenance(), model });
    }
    out
}

/// A tool's code locations (04.46), as key segments.
fn code_keys(w: &wt::ToolFile) -> Vec<Vec<String>> {
    fn cut(segments: impl Iterator<Item = String>) -> Vec<String> {
        segments.take_while(|s| s != "-" && !s.contains('{')).collect()
    }
    let pointer = |p: &str| cut(p.split('/').skip(1).map(|s| s.replace("~1", "/").replace("~0", "~")));
    let dotted = |k: &str| cut(k.split('.').map(str::to_owned));
    let mut out: Vec<Vec<String>> = Vec::new();
    let at = w.audit.as_ref().and_then(|a| a.effective.as_ref()).map(|e| e.at.as_slice()).unwrap_or_default();
    out.extend(at.iter().flat_map(|c| c.pointers.iter().chain(&c.options)).map(|p| pointer(p)));
    if let Some(c) = &w.config {
        out.extend(c.replaces.iter().flat_map(|(k, v)| [dotted(k), dotted(v)]));
    }
    out.retain(|k| !k.is_empty());
    out.sort();
    out.dedup();
    out
}
