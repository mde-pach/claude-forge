//! Tools (spec 06): a tool file's sections and its pin.

use std::collections::{BTreeMap, BTreeSet};

use forge_core::version::Version;
use indexmap::IndexMap;

use super::serve::{check_language_server, check_served, mcp};
use super::versions::{check_releases, check_templates, declared_op, operations, refused, value_names};
use crate::ids::{EcosystemId, LanguageId, OpName, ToolId};
use crate::issues::{FileRef, Origin, ptr};
use crate::load::{Ctx, Found};
use crate::model::condition::Site;
use crate::model::ecosystem::{EcosystemIndex, EnvEntry, Language};
use crate::model::package::{Package, PackageOf};
use crate::model::support::{Asked, AskedKeep, AskedRun, Operation, Source, Substitute, Tool};
use crate::model::tool_audit::Audit;
use crate::model::tool_config::Config;
use crate::model::tool_pin::{Asset, Installer, Pin, PinSource};
use crate::model::tool_release::Codes;
use crate::model::tool_serve::{EVERY, LanguageServer, Reads};
use crate::model::values::is_plain;
use crate::wire::{Kind, OneOrMany, tool as wt};

/// How a program that is a file of the repository starts (06.171).
const IN_REPOSITORY: &str = "./";

/// A tool file read, before its sections are compiled.
struct ReadTool {
    id: ToolId,
    found: Found,
    origin: Origin,
    wire: wt::ToolFile,
    packages: Vec<PackageOf>,
    /// Its pin: that of the bundled file an override replaced (06.5).
    pin: Option<Pin>,
    /// How it installs packages, from the same file.
    installer: Option<Installer>,
    /// Whether it is a server's tool, of Forge's packs: it has a `language_server`, or the bundled file it replaced had
    /// one (06.4).
    serves: bool,
}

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

/// What the `values` of a tool ask, each with its value's name and where it is written.
fn asked(values: Option<&IndexMap<String, OneOrMany<Asked>>>) -> impl Iterator<Item = (&str, String, &Asked)> {
    values.into_iter().flatten().flat_map(|(name, asked)| {
        let one = matches!(asked, OneOrMany::One(_));
        let at = ptr("/values", name);
        asked
            .as_slice()
            .iter()
            .enumerate()
            .map(move |(i, a)| (name.as_str(), if one { at.clone() } else { ptr(&at, i) }, a))
    })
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
fn check_servers(read: &[ReadTool], ctx: &mut Ctx<'_>) {
    let by_id = |id: &ToolId| read.iter().find(|o| o.id == *id);
    let runs_once = |ecosystem: &EcosystemId| {
        let mut installers = read.iter().filter_map(|t| t.installer.as_ref());
        installers.any(|i| i.ecosystem == *ecosystem && i.run_once.is_some())
    };
    for t in read {
        let file = &t.found.file.file;
        for (pin, package) in t.wire.language_server.iter().flat_map(LanguageServer::pins) {
            let copy = by_id(pin).and_then(packaged);
            if !copy.is_some_and(|p| p.ecosystem == package.ecosystem && p.name == package.name) {
                let why = format!("invalid tool: {pin}'s pin is no copy of {}:{}", package.ecosystem, package.name);
                ctx.issues.error(file, "/language_server/servers", why);
            }
        }
        let Some(mcp) = &t.wire.mcp else { continue };
        for (id, server) in mcp.languages.iter().filter_map(|(id, l)| Some((id, l.server.as_ref()?))) {
            if !by_id(server).is_some_and(|s| s.serves) {
                let why = format!("{server} is no tool with a language_server");
                ctx.issues.error(file, ptr(&ptr("/mcp/languages", id), "server"), why);
            }
        }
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
}

/// The tools resolving `t` resolves first, each with how: its `values`' tools (06.151), and, for a
/// tool with a `project` source, the Forge tool that is the first word of a `launch` of an environment of an
/// ecosystem of its package, or of any when it has none (06.18).
fn needs<'r>(t: &'r ReadTool, envs: &'r [EnvEntry]) -> Vec<(&'r str, String)> {
    let of_tools = asked(t.wire.values.as_ref()).filter_map(|(name, _, value)| match &value.run {
        AskedRun::Operation(run) => Some((run.tool.as_str(), format!("takes {name} from"))),
        AskedRun::Command(_) => None,
    });
    let mut out: Vec<(&str, String)> = of_tools.collect();
    if t.wire.source.contains(&Source::Project) {
        let named = |eco: &EcosystemId| t.packages.is_empty() || t.packages.iter().any(|p| p.ecosystem == *eco);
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
    // a cycle is one mistake, said at the first of its tools
    let mut said: BTreeSet<&str> = BTreeSet::new();
    for t in read {
        if said.contains(t.id.as_str()) {
            continue;
        }
        // the path from `t`, as a tool and its `<tool> <how> <tool>` step, to each tool reached
        let mut paths: BTreeMap<&str, Vec<(&str, String)>> = BTreeMap::new();
        let mut next: Vec<(&ReadTool, Vec<(&str, String)>)> = vec![(t, Vec::new())];
        let mut cycle = None;
        while let Some((at, path)) = next.pop() {
            for (to, how) in needs(at, envs) {
                let mut step = path.clone();
                step.push((at.id.as_str(), format!("{} {how} {to}", at.id)));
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
            let (tools, steps): (Vec<&str>, Vec<String>) = steps.into_iter().unzip();
            said.extend(tools);
            let why = format!("invalid tool: {} leads back to itself: {}", t.id, steps.join(", "));
            ctx.issues.error(&t.found.file.file, "", why);
        }
    }
}

/// A tool file, read; `None` when its id or content does not read.
fn read_tool(f: Found, languages: &BTreeMap<LanguageId, Language>, ctx: &mut Ctx<'_>) -> Option<ReadTool> {
    let id = ToolId::parse(&f.id).ok()?;
    let origin = f.file.file.origin();
    let mut written = ctx.reader.yaml_of(&f.file.file, f.file.content.as_bytes(), &mut ctx.issues)?;
    if origin == Origin::Project {
        project_sections(&f, &id, &mut written, ctx);
    }
    let mut wire = ctx.reader.value::<wt::ToolFile>(Kind::Tool, &f.file.file, &written, &mut ctx.issues)?;
    let packages = packages_of(&wire, &f.file.file, ctx);
    let mut serves = wire.language_server.is_some();
    let (pin, installer) = match &f.replaced {
        None if origin == Origin::Bundled => {
            (compile_pin(&wire, &packages, &id, &f.file.file, ctx), wire.installer.take())
        }
        None => (None, None),
        // what only a bundled file says stays the replaced one's
        Some(b) => {
            let bundled =
                ctx.reader.read::<wt::ToolFile>(Kind::Tool, &b.file, b.content.as_bytes(), &mut ctx.issues)?;
            serves |= bundled.language_server.is_some();
            let packages = packages_of(&bundled, &b.file, ctx);
            let pin = compile_pin(&bundled, &packages, &id, &b.file, ctx);
            wire.mcp = wire.mcp.or(bundled.mcp);
            (pin, bundled.installer)
        }
    };
    if let Some(server) = &mut wire.language_server {
        server.reads = reads(&server.language, languages, &f.file.file, ctx);
        if let Some(PinSource::Package(package)) = pin.as_ref().map(|pin| &pin.source) {
            server.pinned_by(&id, package);
        }
    }
    Some(ReadTool { id, found: f, origin, wire, packages, pin, installer, serves })
}

/// 06.4: a project tool file holds nothing Forge downloads, installs or serves with, whatever the section holds: it is
/// taken out, and nothing else is said of it. A server is still checked, with what the rest of the file says.
fn project_sections(f: &Found, id: &ToolId, written: &mut serde_json::Value, ctx: &mut Ctx<'_>) {
    let Some(written) = written.as_object_mut() else { return };
    for section in ["pin", "on_path", "installer", "language_server", "mcp"] {
        let said = match section {
            "language_server" | "mcp" => written.contains_key(section),
            _ => written.shift_remove(section).is_some(),
        };
        if !said {
            continue;
        }
        ctx.issues.error(
            &f.file.file,
            ptr("", section),
            format!(
                "invalid tool: {id} says `{section}`; Forge downloads and serves only what its bundled packs declare"
            ),
        );
    }
}

/// Whether each `${` of `value` opens the name of a variable, closed.
fn variables_named(value: &str) -> bool {
    let named = |name: &str| {
        name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    value.split("${").skip(1).all(|of| of.split_once('}').is_some_and(|(name, _)| named(name)))
}

/// One tool's sections, compiled.
fn tool(t: ReadTool, ctx: &mut Ctx<'_>) -> Tool {
    let ReadTool { id, found: f, origin, wire: mut w, packages, pin, installer, serves: _ } = t;
    let file = f.file.file.clone();
    if let Some(i) = w.source.iter().position(|s| *s == Source::Pinned) {
        let why = match origin {
            Origin::Project if pin.is_none() => Some(format!("invalid tool: {id} pins a release no bundled pack pins")),
            Origin::Bundled if w.pin.is_none() => Some("pinned needs a pin".to_owned()),
            _ => None,
        };
        if let Some(why) = why {
            ctx.issues.error(&file, ptr("/source", i), why);
        }
    }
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
    let homes = w.env.iter().flatten().filter(|(_, v)| v.as_ref().is_some_and(|v| v.holes().next().is_some()));
    for (name, _) in homes.filter(|_| mcp.is_none()) {
        let why = "`{home}` is the folder of an MCP server, and this tool is none (`mcp`, 06.44)";
        ctx.issues.error(&file, ptr("/env", name), why);
    }
    for (name, value) in w.env.iter().flatten().filter_map(|(name, v)| Some((name, v.as_ref()?))) {
        if !variables_named(value.as_str()) {
            let why = "a variable of the machine is written `${NAME}`, its name alone (06.44)";
            ctx.issues.error(&file, ptr("/env", name), why);
        }
    }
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
    let preferred = w.preferred.iter().flatten();
    let preferred = preferred
        .filter_map(|(tool, guide)| Some((ctx.resolve::<ToolId>(tool, &file, ptr("/preferred", tool))?, guide.clone())))
        .collect();
    for (i, tool) in w.runs_on.iter().enumerate() {
        ctx.resolve::<ToolId>(tool.as_str(), &file, ptr("/runs_on", i));
    }
    for (i, program) in w.programs.iter().flatten().enumerate() {
        let named = match program.strip_prefix(IN_REPOSITORY) {
            Some(path) => !path.is_empty() && is_plain(path),
            None => !program.is_empty() && !program.contains('/'),
        };
        if !named {
            let why = format!(
                "{program:?} is no program: it is a name (`gradle`), or a file of the repository after `./` (`./gradlew`) (06.171)"
            );
            ctx.issues.error(&file, ptr("/programs", i), why);
        }
    }
    let (in_repository, programs) = programs_of(&w, &id);
    if !in_repository.is_empty() && !w.source.contains(&Source::Project) {
        let why = "a program that starts with `./` is the project's: `source` names no `project` (06.171)";
        ctx.issues.error(&file, "/programs", why);
    }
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
    for (_, at, asked) in asked(values) {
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

/// The files a server of the languages `named` reads.
fn reads(named: &[String], languages: &BTreeMap<LanguageId, Language>, file: &FileRef, ctx: &mut Ctx<'_>) -> Reads {
    let every = named.iter().any(|name| name == EVERY);
    for (i, name) in
        named.iter().enumerate().filter(|(_, name)| *name != EVERY && !languages.keys().any(|l| l.as_str() == *name))
    {
        let at =
            if named.len() == 1 { "/language_server/language".to_owned() } else { ptr("/language_server/language", i) };
        ctx.issues.error(file, at, format!("{name} is no language of a loaded ecosystem, nor `*` (06.128)"));
    }
    let read = languages.iter().filter(|(name, _)| every || named.iter().any(|n| n == name.as_str()));
    Reads { languages: read.map(|(name, l)| (name.to_string(), l.files.clone(), l.ids.clone())).collect(), every }
}

/// `package`, its ecosystem resolved.
fn resolved(package: &Package, file: &FileRef, at: String, ctx: &mut Ctx<'_>) -> Option<PackageOf> {
    let ecosystem = ctx.resolve::<EcosystemId>(&package.of, file, at)?;
    Some(PackageOf { ecosystem, name: package.name.clone(), range: package.range.clone() })
}

/// The tool's packages: names alone, their versions being those `releases` says.
fn packages_of(w: &wt::ToolFile, file: &FileRef, ctx: &mut Ctx<'_>) -> Vec<PackageOf> {
    let Some(written) = &w.package else { return Vec::new() };
    let mut out = Vec::new();
    for (i, package) in written.as_slice().iter().enumerate() {
        let at = if matches!(written, OneOrMany::One(_)) { "/package".to_owned() } else { ptr("/package", i) };
        if package.range.is_some() {
            let why = format!("{package} says versions: a tool's are in `releases.covers`");
            ctx.issues.error(file, at.clone(), why);
        }
        out.extend(resolved(package, file, at, ctx));
    }
    out
}

/// The names of a tool's executables, its id without any: the files of the repository (`./gradlew`), and the others.
fn programs_of(w: &wt::ToolFile, tool: &ToolId) -> (Vec<String>, Vec<String>) {
    let written = w.programs.clone().unwrap_or_else(|| vec![tool.to_string()]);
    written.into_iter().partition(|p| p.starts_with(IN_REPOSITORY))
}

/// A tool file's pin, if it has one.
fn compile_pin(
    w: &wt::ToolFile,
    packages: &[PackageOf],
    tool: &ToolId,
    file: &FileRef,
    ctx: &mut Ctx<'_>,
) -> Option<Pin> {
    let Some(pin) = w.pin.as_ref() else {
        if w.on_path.is_some() {
            ctx.issues.error(file, "/on_path", "`on_path` is about Forge's own copy: the tool has no pin");
        }
        if w.installer.is_some() && !w.source.contains(&Source::Path) {
            let why = "Forge installs with its own copy (`pin`) or the machine's (`source: [path]`): the tool has neither (06.89)";
            ctx.issues.error(file, "/installer", why);
        }
        return None;
    };
    let Some(source) = pin.source(packages) else {
        ctx.issues.error(
            file,
            "/pin",
            "a pin is a download (`url`, `assets`), or the tool's `package`: it has neither",
        );
        return None;
    };
    if let PinSource::Release { assets, .. } = &source {
        let named = |asset: &Asset| asset.file.fill(|_| pin.version.as_str().into());
        for (platform, name) in assets.iter().map(|(platform, asset)| (platform, named(asset))) {
            if forge_core::archive::is_read(&name) {
                continue;
            }
            let at = ptr(&ptr("/pin/assets", platform), "file");
            let why = format!(
                "Forge does not unpack {name}: a download is a zip, a tarball or the executable, as it is or in gz, xz or zst (06.88)"
            );
            ctx.issues.error(file, at, why);
        }
    }
    Some(Pin {
        tool: tool.clone(),
        version: pin.version.clone(),
        source,
        programs: programs_of(w, tool).1,
        linked: pin.linked.clone(),
        only_declared: w.on_path.is_some(),
    })
}
