//! A tool file, read before its sections are compiled: its packages, and what only a bundled file says of it (its pin,
//! its installer, whether it serves).

use std::collections::BTreeMap;

use crate::ids::{EcosystemId, LanguageId, ToolId};
use crate::issues::{FileRef, Origin, ptr};
use crate::load::{Ctx, Found};
use crate::model::ecosystem::Language;
use crate::model::package::{Package, PackageOf};
use crate::model::support::Source;
use crate::model::tool_pin::{Asset, Installer, Pin, PinSource};
use crate::model::tool_serve::{EVERY, Reads};
use crate::wire::{Kind, tool as wt};

/// How a program that is a file of the repository starts (06.171).
pub(super) const IN_REPOSITORY: &str = "./";

/// A tool file read, before its sections are compiled.
pub(super) struct ReadTool {
    pub(super) id: ToolId,
    pub(super) found: Found,
    pub(super) origin: Origin,
    pub(super) wire: wt::ToolFile,
    pub(super) packages: Vec<PackageOf>,
    /// Its pin: that of the bundled file an override replaced (06.5).
    pub(super) pin: Option<Pin>,
    /// How it installs packages, from the same file.
    pub(super) installer: Option<Installer>,
    /// Whether it is a server's tool, of Forge's packs: it has a `language_server`, or the bundled file it replaced had
    /// one (06.4).
    pub(super) serves: bool,
}

/// A tool file, read; `None` when its id or content does not read.
pub(super) fn read_tool(f: Found, languages: &BTreeMap<LanguageId, Language>, ctx: &mut Ctx<'_>) -> Option<ReadTool> {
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
pub(super) fn resolved(package: &Package, file: &FileRef, at: String, ctx: &mut Ctx<'_>) -> Option<PackageOf> {
    let ecosystem = ctx.resolve::<EcosystemId>(&package.of, file, at)?;
    Some(PackageOf { ecosystem, name: package.name.clone(), range: package.range.clone() })
}

/// The tool's packages: names alone, their versions being those `releases` says.
fn packages_of(w: &wt::ToolFile, file: &FileRef, ctx: &mut Ctx<'_>) -> Vec<PackageOf> {
    let Some(written) = &w.package else { return Vec::new() };
    let mut out = Vec::new();
    for (at, package) in written.placed("/package") {
        if package.range.is_some() {
            let why = format!("{package} says versions: a tool's are in `releases.covers`");
            ctx.issues.error(file, at.clone(), why);
        }
        out.extend(resolved(package, file, at, ctx));
    }
    out
}

/// The names of a tool's executables, its id without any: the files of the repository (`./gradlew`), and the others.
pub(super) fn programs_of(w: &wt::ToolFile, tool: &ToolId) -> (Vec<String>, Vec<String>) {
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
