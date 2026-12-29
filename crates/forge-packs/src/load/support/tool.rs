//! Tools (spec 06): a tool file's sections, compiled.

use std::collections::BTreeMap;

use forge_core::version::Version;
use indexmap::IndexMap;

use super::links::{check_cycles, check_servers};
use super::operations::{declared_op, operations};
use super::read_tool::{IN_REPOSITORY, ReadTool, programs_of, read_tool, resolved};
use super::serve::{check_language_server, check_served, mcp};
use super::versions::{check_releases, check_templates, refused, value_names};
use crate::ids::{OpName, ToolId};
use crate::issues::{FileRef, Origin, ptr};
use crate::load::{Ctx, Found};
use crate::model::condition::Site;
use crate::model::ecosystem::EcosystemIndex;
use crate::model::package::{Package, PackageOf};
use crate::model::support::{Asked, AskedKeep, AskedRun, Operation, Source, Substitute, Tool};
use crate::model::tool_audit::Audit;
use crate::model::tool_config::Config;
use crate::model::tool_release::Codes;
use crate::model::values::is_plain;
use crate::wire::{OneOrMany, tool as wt};

/// Tools: one pack each (02.4, 06.2), a project pack's replacing a bundled one (06.3, 02.30).
pub(crate) fn compile_tools(
    found: Vec<Found>,
    ecosystems: &EcosystemIndex,
    ctx: &mut Ctx<'_>,
) -> BTreeMap<ToolId, Tool> {
    let read: Vec<ReadTool> = found.into_iter().filter_map(|f| read_tool(f, &ecosystems.languages, ctx)).collect();
    check_cycles(&read, &ecosystems.environments, ctx);
    check_servers(&read, ctx);
    read.into_iter().map(|t| (t.id.clone(), tool(t, ctx))).collect()
}

/// A tool resolved from a pin has one: Forge's, which a project's file does not write (06.4).
fn check_pinned(t: &ReadTool, ctx: &mut Ctx<'_>) {
    let Some(i) = t.wire.source.iter().position(|s| *s == Source::Pinned) else { return };
    let why = match t.origin {
        Origin::Project if t.pin.is_none() => format!("invalid tool: {} pins a release no bundled pack pins", t.id),
        Origin::Bundled if t.wire.pin.is_none() => "pinned needs a pin".to_owned(),
        _ => return,
    };
    ctx.issues.error(&t.found.file.file, ptr("/source", i), why);
}

/// Whether each `${` of `value` opens the name of a variable, closed.
fn variables_named(value: &str) -> bool {
    let named = |name: &str| {
        name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    value.split("${").skip(1).all(|of| of.split_once('}').is_some_and(|(name, _)| named(name)))
}

/// The variables of its runs name those of the machine as they are written there, and the folder of an MCP server where
/// the tool is one (06.44).
fn check_env(w: &wt::ToolFile, file: &FileRef, ctx: &mut Ctx<'_>) {
    for (name, value) in w.env.iter().flatten().filter_map(|(name, v)| Some((name, v.as_ref()?))) {
        if w.mcp.is_none() && value.holes().next().is_some() {
            let why = "`{home}` is the folder of an MCP server, and this tool is none (`mcp`, 06.44)";
            ctx.issues.error(file, ptr("/env", name), why);
        }
        if !variables_named(value.as_str()) {
            let why = "a variable of the machine is written `${NAME}`, its name alone (06.44)";
            ctx.issues.error(file, ptr("/env", name), why);
        }
    }
}

/// 06.171: each of its programs is a name, or a file of the repository, which is the project's.
fn check_programs(w: &wt::ToolFile, file: &FileRef, ctx: &mut Ctx<'_>) {
    let is_program = |program: &str| match program.strip_prefix(IN_REPOSITORY) {
        Some(path) => !path.is_empty() && is_plain(path),
        None => !program.is_empty() && !program.contains('/'),
    };
    let programs = || w.programs.iter().flatten();
    for (i, program) in programs().enumerate().filter(|(_, program)| !is_program(program)) {
        let why = format!(
            "{program:?} is no program: it is a name (`gradle`), or a file of the repository after `./` (`./gradlew`) (06.171)"
        );
        ctx.issues.error(file, ptr("/programs", i), why);
    }
    if programs().any(|program| program.starts_with(IN_REPOSITORY)) && !w.source.contains(&Source::Project) {
        let why = "a program that starts with `./` is the project's: `source` names no `project` (06.171)";
        ctx.issues.error(file, "/programs", why);
    }
}

/// What a project must be on for the tool to work with it: packages, each with its versions (06.158).
fn requires(w: &wt::ToolFile, file: &FileRef, ctx: &mut Ctx<'_>) -> Vec<PackageOf> {
    let required = |(i, package): (usize, &Package)| {
        let at = ptr("/requires", i);
        if package.range.is_none() {
            let why = format!("{package} says no version: write those the tool works with (06.158)");
            ctx.issues.error(file, at.clone(), why);
        }
        resolved(package, file, at, ctx)
    };
    w.requires.iter().flat_map(OneOrMany::as_slice).enumerate().filter_map(required).collect()
}

/// One tool's sections, compiled.
fn tool(t: ReadTool, ctx: &mut Ctx<'_>) -> Tool {
    check_pinned(&t, ctx);
    let ReadTool { id, found: f, origin: _, wire: mut w, packages, pin, installer, serves: _ } = t;
    let file = f.file.file.clone();
    check_env(&w, &file, ctx);
    check_programs(&w, &file, ctx);
    let substitutes = w
        .substitutes
        .iter()
        .flatten()
        .filter_map(|(tool, when)| {
            let at = ptr("/substitutes", tool);
            let tool = ctx.resolve::<ToolId>(tool, &file, at.clone())?;
            Some(Substitute { tool, when: ctx.run(Some(when), &file, at, Site::Substitute) })
        })
        .collect();
    let operations = operations(&w, &file, ctx);
    check_releases(&w, &file, ctx);
    check_templates(&w, &file, ctx);
    check_values(w.values.as_ref(), &file, ctx);
    let audit = w.audit.take().map(|a| audit(a, &operations, &file, ctx));
    let config_of = |from: Option<&Version>, c| {
        config(c, &from.map_or("/config".to_owned(), |v| ptr("/config", v)), &operations, &file, ctx)
    };
    let configs = w.config.take().unwrap_or_default().map(config_of);
    let newest = configs.values().next_back().cloned();
    check_served(&operations, w.language_server.as_ref(), &file, ctx);
    if let Some(serves) = &w.language_server {
        check_language_server(serves, &value_names(w.values.as_ref()), (&file, &f.owner), ctx);
    }
    let mcp = w.mcp.take().map(|m| mcp(m, &file, ctx));
    let requires = requires(&w, &file, ctx);
    let preferred = w.preferred.iter().flatten();
    let preferred = preferred
        .filter_map(|(tool, guide)| Some((ctx.resolve::<ToolId>(tool, &file, ptr("/preferred", tool))?, guide.clone())))
        .collect();
    for (i, tool) in w.runs_on.iter().enumerate() {
        ctx.resolve::<ToolId>(tool.as_str(), &file, ptr("/runs_on", i));
    }
    let (in_repository, programs) = programs_of(&w, &id);
    Tool {
        label: w.label.clone().unwrap_or_else(|| id.to_string()),
        provenance: f.provenance(),
        description: w.description.clone(),
        sources: w.source.clone(),
        programs,
        in_repository,
        runs_on: std::mem::take(&mut w.runs_on),
        packages,
        substitutes,
        version: w.version.take().unwrap_or_default(),
        releases: w.releases.take(),
        operations,
        usage: w.usage.take(),
        errors: w.errors.take(),
        env: w.env.take().into_iter().flatten().collect(),
        codes: Codes { added: std::mem::take(&mut w.codes), renamed: std::mem::take(&mut w.renamed) },
        config: newest,
        configs,
        audit,
        pin,
        installer,
        language_server: w.language_server.take(),
        mcp,
        values: w.values.take().into_iter().flatten().map(|(name, asked)| (name, asked.into_vec())).collect(),
        requires,
        preferred,
        id,
    }
}

/// A `config` section written at `p`, each of its files with the format the `config-formats` data gives it: a key is
/// read in it, so its file has one.
fn config(
    mut c: Config,
    p: &str,
    operations: &BTreeMap<OpName, Operation>,
    file: &FileRef,
    ctx: &mut Ctx<'_>,
) -> Config {
    for l in &mut c.files {
        l.format = match l.key {
            Some(_) => ctx.format(&l.file, file, ptr(&ptr(p, "files"), l.entry)),
            None => ctx.names.engine.format_of(&l.file).ok(),
        };
    }
    for (at, why) in c.wrong() {
        ctx.issues.error(file, format!("{p}{at}"), why);
    }
    if let Some(shown) = &c.shown_by {
        declared_op(shown.as_str(), operations, file, format!("{p}/shown_by"), ctx);
    }
    for (i, listed) in c.codes.iter().enumerate().filter_map(|(i, codes)| Some((i, codes.by_default.as_ref()?))) {
        let at = format!("{p}/codes/{i}/by_default");
        let listed = declared_op(listed.as_str(), operations, file, at.clone(), ctx);
        if listed.is_some_and(|op| operations[&op].findings.is_none()) {
            ctx.issues.error(file, at, "it lists codes: its `findings` say how they are read (06.167)");
        }
    }
    c
}

/// The `audit` section: its operation is one of the tool's, which says its findings.
fn audit(a: wt::Audit, operations: &BTreeMap<OpName, Operation>, file: &FileRef, ctx: &mut Ctx<'_>) -> Audit {
    let (at, op, also_when, example_config) = match a {
        wt::Audit::Op(op) => ("/audit", op, None, None),
        wt::Audit::With(a) => ("/audit/op", a.op, a.also_when, a.example_config),
    };
    let audited = declared_op(op.as_str(), operations, file, at.into(), ctx);
    if audited.and_then(|op| operations.get(&op)).is_some_and(|o| o.findings.is_none()) {
        ctx.issues.error(file, at, format!("{op} says no findings, so nothing audits its codes (06.110)"));
    }
    let also_when = also_when.map(|c| ctx.plan(Some(&c), file, "/audit/also_when".into(), Site::Audit));
    Audit { op, also_when, example_config }
}

/// What an entry of `values` asks is an operation there is (06.151), and the files it depends on name values of the
/// tool (06.150).
fn check_values(values: Option<&IndexMap<String, OneOrMany<Asked>>>, file: &FileRef, ctx: &mut Ctx<'_>) {
    let names = value_names(values);
    let asked = values.into_iter().flatten().flat_map(|(name, asked)| asked.placed(ptr("/values", name)));
    for (at, asked) in asked {
        if let AskedRun::Operation(run) = &asked.run {
            ctx.asks(run, file, ptr(&at, "run"));
        }
        check_kept_by(asked, &names, (file, &at), ctx);
    }
}

/// What the answer of `asked`, written at `at`, is kept by names only what `takes` lists.
pub(crate) fn check_kept_by(asked: &Asked, takes: &[impl AsRef<str>], (file, at): (&FileRef, &str), ctx: &mut Ctx<'_>) {
    for (i, keep) in asked.kept_by.iter().enumerate() {
        let AskedKeep::Files(glob) = keep else { continue };
        for hole in glob.holes().filter(|h| !takes.iter().any(|name| name.as_ref() == h.as_str())) {
            let why = refused(hole.as_str(), takes.iter().map(AsRef::as_ref));
            ctx.issues.error(file, ptr(&ptr(at, "kept_by"), i), why);
        }
    }
}
