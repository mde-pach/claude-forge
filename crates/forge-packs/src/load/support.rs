//! Roles (spec 03), tools and command models (spec 06).

use std::collections::{BTreeMap, BTreeSet};

use forge_core::version::Version;
use serde_json::Value;

use crate::ids::{CommandId, DataName, OpName, RoleName, ToolId};
use crate::issues::{Origin, ptr};
use crate::load::cond::{self, At};
use crate::load::layout::{ItemKind, Layout};
use crate::load::{Ctx, Found, eco, find_cycle, globs};
use crate::model::code::kind;
use crate::model::condition::Site;
use crate::model::support::{
    CodePlaces, Codes, CommandModel, Configured, OpFiles, Operation, Placed, Provision, Reader, Rename, Rest, Role,
    RoleAnchor, RoleMarker, SourceSpec, Substitute, SubstituteWhen, Tool, Usage, VersionSpan, Versions,
    template_placeholders,
};
use crate::model::values::Pattern;
use crate::model::{Owner, Section};
use crate::wire::{self, Kind, role as wr, tool as wt};

/// A role found and read.
pub(crate) struct RoleFound {
    found: Found,
    wire: wr::RoleFile,
    raw: Value,
}

/// Every role: one pack each (02.4), a project-layer file overriding (02.29).
pub(crate) fn gather_roles(layout: &Layout, ctx: &mut Ctx<'_>) -> Vec<(RoleName, RoleFound)> {
    let mut by: BTreeMap<RoleName, Found> = BTreeMap::new();
    for (pack, dir) in &layout.packs {
        for (stem, file) in dir.items.get(&ItemKind::Role).into_iter().flatten() {
            let Ok(name) = RoleName::parse(stem) else {
                continue;
            };
            if let Some(prev) = by.get(&name) {
                ctx.issues.error(
                    &file.file,
                    "",
                    format!("the role {name} is already defined in {} (02.4)", prev.file.file),
                );
                continue;
            }
            by.insert(
                name.clone(),
                Found { id: stem.clone(), owner: Owner::Pack(pack.clone()), file: file.clone(), overrides: None },
            );
        }
    }
    for (stem, file) in layout.layer.items.get(&ItemKind::Role).into_iter().flatten() {
        let Ok(name) = RoleName::parse(stem) else {
            continue;
        };
        let overrides = by.get(&name).map(|f| f.file.file.clone());
        by.insert(name, Found { id: stem.clone(), owner: Owner::Project, file: file.clone(), overrides });
    }
    let mut out = Vec::new();
    for (name, found) in by {
        if let Some((wire, raw)) = ctx.reader.read_raw::<wr::RoleFile>(
            Kind::Role,
            &found.file.file,
            found.file.content.as_bytes(),
            &mut ctx.issues,
        ) {
            out.push((name, RoleFound { found, wire, raw }));
        }
    }
    out
}

pub(crate) fn compile_roles(found: Vec<(RoleName, RoleFound)>, ctx: &mut Ctx<'_>) -> BTreeMap<RoleName, Role> {
    let mut out = BTreeMap::new();
    let mut edges: BTreeMap<RoleName, Vec<RoleName>> = BTreeMap::new();
    for (name, r) in found {
        let file = r.found.file.file.clone();
        let files = match globs::role_files(r.wire.files.as_deref().unwrap_or_default()) {
            Ok(g) => g,
            Err(e) => {
                ctx.issues.error(&file, "/files", e);
                continue;
            }
        };
        let mut part_of = Vec::new();
        for (i, p) in r.wire.part_of.iter().flatten().enumerate() {
            match RoleName::parse(p) {
                Ok(n) if ctx.role_names.contains_key(&n) => part_of.push(n),
                Ok(n) => ctx.issues.error(&file, ptr("/part_of", i), format!("no role {n} is loaded (03.45)")),
                Err(e) => ctx.issues.error(&file, ptr("/part_of", i), e.to_string()),
            }
        }
        let w = &r.wire;
        let markers: BTreeSet<RoleMarker> = [
            (w.vendored.is_some(), RoleMarker::Vendored),
            (w.non_source.is_some(), RoleMarker::NonSource),
            (w.excluded.is_some(), RoleMarker::Excluded),
            (w.tests.is_some(), RoleMarker::Tests),
            (w.prose.is_some(), RoleMarker::Prose),
            (w.tool_cache.is_some(), RoleMarker::ToolCache),
            (w.type_environment.is_some(), RoleMarker::TypeEnvironment),
            (w.packaging.is_some(), RoleMarker::Packaging),
            (w.formatter_config.is_some(), RoleMarker::FormatterConfig),
        ]
        .into_iter()
        .filter_map(|(on, m)| on.then_some(m))
        .collect();
        let anchor = match w.in_ {
            None | Some(wire::condition::Place::Unit) => RoleAnchor::Unit,
            Some(wire::condition::Place::Project) => RoleAnchor::ProjectRoot,
        };
        let config = r
            .raw
            .get("config")
            .and_then(Value::as_array)
            .map(|a| a.iter().cloned().map(Section::new).collect())
            .unwrap_or_default();
        edges.insert(name.clone(), part_of.clone());
        out.insert(
            name.clone(),
            Role {
                name,
                provenance: r.found.provenance(),
                description: r.wire.description,
                anchor,
                files,
                config,
                part_of,
                markers,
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

/// A tool's file found, with its layer and, for a project override, the bundled file it replaces.
pub(crate) struct ToolFound {
    found: Found,
    origin: Origin,
    replaced: Option<Found>,
}

/// Every tool's file: placement (02.32), bundled uniqueness (06.2), project overrides (06.3, 02.30).
pub(crate) fn gather_tools(layout: &Layout, ctx: &mut Ctx<'_>) -> BTreeMap<ToolId, ToolFound> {
    let mut out: BTreeMap<ToolId, ToolFound> = BTreeMap::new();
    let finals: BTreeMap<&str, &crate::ids::PackId> =
        layout.packs.iter().filter(|(_, d)| d.origin == Origin::Bundled).map(|(id, _)| (id.last(), id)).collect();
    for origin in [Origin::Bundled, Origin::Project] {
        for (pack, dir) in layout.packs.iter().filter(|(_, d)| d.origin == origin) {
            for (stem, file) in dir.items.get(&ItemKind::Tool).into_iter().flatten() {
                let Ok(id) = ToolId::parse(stem) else {
                    continue;
                };
                if origin == Origin::Bundled
                    && let Some(home) = finals.get(stem.as_str())
                    && *home != pack
                {
                    ctx.issues.error(&file.file, "", format!("the tool {id} belongs in {home}/tools/ (02.32)"));
                    continue;
                }
                let found =
                    Found { id: stem.clone(), owner: Owner::Pack(pack.clone()), file: file.clone(), overrides: None };
                match out.remove(&id) {
                    Some(ToolFound { found: prev, origin: Origin::Bundled, .. }) if origin == Origin::Project => {
                        let overrides = Some(prev.file.file.clone());
                        out.insert(id, ToolFound { found: Found { overrides, ..found }, origin, replaced: Some(prev) });
                    }
                    Some(prev) => {
                        let (rule, prev_file) = match prev.origin {
                            Origin::Project => ("also defined in", prev.found.file.file.clone()),
                            Origin::Bundled => ("already defined in", prev.found.file.file.clone()),
                        };
                        let spec = if prev.origin == Origin::Project { "02.30" } else { "06.2" };
                        ctx.issues.error(&file.file, "", format!("the tool {id} is {rule} {prev_file} ({spec})"));
                        out.insert(id, prev);
                    }
                    None => {
                        out.insert(id, ToolFound { found, origin, replaced: None });
                    }
                }
            }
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

pub(crate) fn compile_tools(found: BTreeMap<ToolId, ToolFound>, ctx: &mut Ctx<'_>) -> BTreeMap<ToolId, Tool> {
    let mut out = BTreeMap::new();
    let mut provisioned: BTreeSet<ToolId> = BTreeSet::new();
    let mut read: Vec<(ToolId, Found, Origin, wt::ToolFile, Value, Option<Provision>)> = Vec::new();
    for (id, ToolFound { found: f, origin, replaced }) in found {
        // A bundled file an override replaced still says whether a pin exists (06.5), and its pin is the
        // override's (resolution 104: a project tool file states no provision of its own, 06.4).
        let bundled_pin = replaced.and_then(|b| {
            let (wire, raw) = ctx.reader.read_raw::<wt::ToolFile>(
                Kind::Tool,
                &b.file.file,
                b.file.content.as_bytes(),
                &mut ctx.issues,
            )?;
            compile_provision(wire.provision.as_ref()?, &raw, &b.file.file, ctx)
        });
        // 06.4: a project tool file holds no provision or serve section, whatever the section holds.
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
    for (id, f, origin, w, raw, bundled_pin) in read {
        let file = f.file.file.clone();
        let owner = f.owner.clone();
        let mut sources = Vec::new();
        for (i, s) in w.source.iter().enumerate() {
            sources.push(match s {
                wt::SourceEntry::Bare(wt::SourceKind::Project) => {
                    SourceSpec::Project { configured: Configured::Any, runtime: None }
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
                    configured: if p.project.configured.is_some() { Configured::Required } else { Configured::Any },
                    runtime: p.project.runtime.clone(),
                },
                wt::SourceEntry::Path(p) => SourceSpec::Path { names: p.path.path_names.clone() },
            });
        }
        let mut packages = BTreeMap::new();
        for (eco_name, pkg) in w.packages.iter().flatten() {
            let at = At { file: &file, pointer: ptr("/packages", eco_name), site: Site::Signal, default_file: None };
            if let Some(e) = cond::ecosystem(eco_name, &at, &ctx.names, &mut ctx.issues) {
                packages.insert(e, pkg.clone());
            }
        }
        let mut substitutes = Vec::new();
        for (i, s) in w.substitutes.iter().flatten().enumerate() {
            let p = ptr("/substitutes", i);
            let Some(tool) = ctx.tool(&s.tool, &file, ptr(&p, "tool")) else {
                continue;
            };
            let when = match (&s.when, s.when_unavailable) {
                (Some(c), None) => {
                    let at = At { file: &file, pointer: ptr(&p, "when"), site: Site::Substitute, default_file: None };
                    SubstituteWhen::Holds(cond::run(Some(c), &at, &ctx.names, &mut ctx.issues))
                }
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
            operations.insert(
                n,
                Operation {
                    params: op.params.unwrap_or(0),
                    rest: if op.rest == Some(true) { Rest::Allowed } else { Rest::Fixed },
                    files: match op.files {
                        Some(wt::OpFiles::One) => OpFiles::One,
                        Some(wt::OpFiles::Many) => OpFiles::Many,
                        _ => OpFiles::None,
                    },
                    options: Section::new(raw.pointer(&p).cloned().unwrap_or(Value::Null)),
                },
            );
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
        let mut readers = BTreeMap::new();
        for (name, r) in w.read.iter().flatten() {
            let p = ptr("/read", name);
            let at = At { file: &file, pointer: ptr(&p, "when"), site: Site::Reader, default_file: None };
            let when = cond::run(r.when.as_ref(), &at, &ctx.names, &mut ctx.issues);
            let mut data: Vec<DataName> = Vec::new();
            for (k, written) in r.writes.iter().flatten() {
                if let Some(d) = &written.data
                    && let Some((d, _)) = ctx.data_entry(d, &file, format!("{p}/writes/{k}/data"))
                {
                    data.push(d);
                }
            }
            if let Some(keep) = &r.keep
                && let Some((d, _)) = ctx.data_entry(keep, &file, ptr(&p, "keep"))
            {
                data.push(d);
            }
            if let Some(role) = &r.role
                && RoleName::parse(role.strip_prefix('@').unwrap_or(role))
                    .map_or(true, |n| !ctx.role_names.contains_key(&n))
            {
                ctx.issues.error(&file, ptr(&p, "role"), format!("no role {role} is loaded (02.54)"));
            }
            for (pattern_ptr, text) in reader_patterns(r, &p) {
                if let Err(e) = Pattern::new(text) {
                    ctx.issues.error(&file, pattern_ptr, e);
                }
            }
            readers.insert(
                name.clone(),
                Reader { when, data, spec: Section::new(raw.pointer(&p).cloned().unwrap_or(Value::Null)) },
            );
        }
        let provision = match (&w.provision, origin) {
            (Some(pv), Origin::Bundled) => compile_provision(pv, &raw, &file, ctx),
            _ => bundled_pin,
        };
        let type_service = w
            .serve
            .as_ref()
            .and_then(|s| s.types.as_ref())
            .and_then(|t| ctx.code_ref::<kind::TypeService>(&t.code, &owner, &file, "/serve/types/code".into()));
        let section = |key: &str| Section::new(raw.get(key).cloned().unwrap_or(Value::Null));
        let mut launch = serde_json::Map::new();
        for k in ["direct", "env", "unset"] {
            if let Some(v) = raw.get(k) {
                launch.insert(k.to_owned(), v.clone());
            }
        }
        out.insert(
            id.clone(),
            Tool {
                label: w.label.clone().unwrap_or_else(|| id.to_string()),
                id,
                provenance: f.provenance(),
                description: w.description.clone(),
                sources,
                packages,
                substitutes,
                version: section("version"),
                versions,
                operations,
                usage,
                launch: Section::new(Value::Object(launch)),
                codes,
                config: section("config"),
                audit: w.audit.as_ref().map(|_| section("audit")),
                code_places: CodePlaces {
                    codes: placed(
                        w.audit
                            .as_ref()
                            .and_then(|a| a.effective.as_ref())
                            .and_then(|e| e.at.as_ref())
                            .is_some_and(|at| !at.is_empty()),
                    ),
                    options: placed(w.config.as_ref().is_some_and(|c| c.options_at.is_some())),
                },
                code_keys: code_keys(&w),
                readers,
                diagnostics: section("diagnostics"),
                provision,
                serve: w.serve.as_ref().map(|_| section("serve")),
                type_service,
            },
        );
    }
    out
}

fn compile_provision(
    pv: &wt::Provision,
    raw: &Value,
    file: &crate::issues::FileRef,
    ctx: &mut Ctx<'_>,
) -> Option<Provision> {
    let v = version(&pv.version, file, "/provision/version".into(), ctx)?;
    let expose = pv.expose.as_ref().map(|e| {
        let at = At { file, pointer: "/provision/expose/when".into(), site: Site::Expose, default_file: None };
        cond::plan(Some(&e.when), &at, &ctx.names, &mut ctx.issues)
    });
    Some(Provision { version: v, expose, spec: Section::new(raw.get("provision").cloned().unwrap_or(Value::Null)) })
}

fn placed(declared: bool) -> Placed {
    if declared { Placed::Declared } else { Placed::Undeclared }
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
            let files = decl.files.unwrap_or(wt::OpFiles::None);
            let declared = |n: &str| match n {
                "args" => decl.rest == Some(true),
                "file" => files == wt::OpFiles::One,
                "files" => files == wt::OpFiles::Many,
                "base" => decl.base == Some(true),
                "report" => reader.is_some_and(|r| r.report.is_some()),
                n => match n.parse::<u32>() {
                    Ok(k) => k >= 1 && k <= decl.params.unwrap_or(0),
                    Err(_) => reader.is_some_and(|r| {
                        READER_NAMES.contains(&n) || r.writes.as_ref().is_some_and(|wr| wr.contains_key(n))
                    }),
                },
            };
            let mut why: Vec<String> = used
                .iter()
                .filter(|n| !declared(n))
                .map(|n| format!("{{{n}}} is not declared by the operation {name}"))
                .collect();
            let mut needs: Vec<String> = (1..=decl.params.unwrap_or(0)).map(|k| k.to_string()).collect();
            match files {
                wt::OpFiles::One => needs.push("file".into()),
                wt::OpFiles::Many => needs.push("files".into()),
                wt::OpFiles::None => {}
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
fn reader_patterns<'a>(r: &'a wt::Reader, p: &str) -> Vec<(String, &'a str)> {
    let mut out = Vec::new();
    for (i, l) in r.lines.iter().flatten().enumerate() {
        out.push((format!("{p}/lines/{i}/pattern"), l.pattern.as_str()));
    }
    for (i, s) in r.skips.iter().flatten().enumerate() {
        out.push((format!("{p}/skips/{i}/pattern"), s.pattern.as_str()));
    }
    if let Some(f) = &r.fails {
        out.push((format!("{p}/fails"), f.as_str()));
    }
    out
}

/// Command models: one pack each, a project pack's or the project layer's replacing a bundled one (06.8, 02.29);
/// their facts exist (06.9).
pub(crate) fn compile_commands(layout: &Layout, ctx: &mut Ctx<'_>) -> BTreeMap<CommandId, CommandModel> {
    let mut by: BTreeMap<CommandId, (Found, Origin)> = BTreeMap::new();
    for origin in [Origin::Bundled, Origin::Project] {
        for (pack, dir) in layout.packs.iter().filter(|(_, d)| d.origin == origin) {
            for (stem, file) in dir.items.get(&ItemKind::Command).into_iter().flatten() {
                let Ok(id) = CommandId::parse(stem) else {
                    continue;
                };
                let found =
                    Found { id: stem.clone(), owner: Owner::Pack(pack.clone()), file: file.clone(), overrides: None };
                match by.get(&id) {
                    Some((prev, Origin::Bundled)) if origin == Origin::Project => {
                        let overrides = Some(prev.file.file.clone());
                        by.insert(id, (Found { overrides, ..found }, origin));
                    }
                    Some((prev, _)) => {
                        ctx.issues.error(
                            &file.file,
                            "",
                            format!("the command {id} is already defined in {} (02.4)", prev.file.file),
                        );
                    }
                    None => {
                        by.insert(id, (found, origin));
                    }
                }
            }
        }
    }
    for (stem, file) in layout.layer.items.get(&ItemKind::Command).into_iter().flatten() {
        let Ok(id) = CommandId::parse(stem) else {
            continue;
        };
        let overrides = by.get(&id).map(|(f, _)| f.file.file.clone());
        by.insert(
            id,
            (Found { id: stem.clone(), owner: Owner::Project, file: file.clone(), overrides }, Origin::Project),
        );
    }
    let mut out = BTreeMap::new();
    for (id, (f, _)) in by {
        let file = f.file.file.clone();
        let Some((w, raw)) = ctx.reader.read_raw::<crate::wire::command::CommandFile>(
            Kind::Command,
            &file,
            f.file.content.as_bytes(),
            &mut ctx.issues,
        ) else {
            continue;
        };
        if let Some(m) = &w.managed_by {
            eco::fact(m, &file, "/managed_by".into(), ctx);
        }
        if let Some(m) = &w.manager {
            eco::fact(&m.fact, &file, "/manager/fact".into(), ctx);
        }
        for (i, d) in w.declared.iter().flatten().enumerate() {
            eco::fact(&d.fact, &file, format!("/declared/{i}/fact"), ctx);
        }
        out.insert(id.clone(), CommandModel { id, provenance: f.provenance(), model: Section::new(raw) });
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
    let at = w.audit.as_ref().and_then(|a| a.effective.as_ref()).and_then(|e| e.at.as_ref());
    out.extend(at.iter().flat_map(|list| list.iter()).flat_map(|c| c.pointers.iter()).map(|p| pointer(p)));
    if let Some(c) = &w.config {
        out.extend(c.options_at.as_deref().map(pointer));
        out.extend(c.replaces.iter().flatten().flat_map(|(k, v)| [dotted(k), dotted(v)]));
    }
    out.retain(|k| !k.is_empty());
    out.sort();
    out.dedup();
    out
}
