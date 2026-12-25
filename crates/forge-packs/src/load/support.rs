//! Roles (spec 03), tools and command models (spec 06).

mod serve;
mod tool;
mod versions;

use std::collections::BTreeMap;

use crate::hook::Saved;
use crate::ids::{CommandId, EcosystemId, RoleName};
use crate::issues::{Origin, ptr};
use crate::load::cond::no_format;
use crate::load::{Ctx, Found, find_cycle, globs};
use crate::model::ecosystem::Lock;
use crate::model::support::{CommandModel, Role, RoleMarker};
use crate::wire::{Kind, role as wr};

pub(crate) use tool::compile_tools;

/// Roles: one pack each (02.4), a project-layer file overriding (02.29).
pub(crate) fn compile_roles(found: Vec<Found>, locks: &[Lock], ctx: &mut Ctx<'_>) -> BTreeMap<RoleName, Role> {
    let mut out = BTreeMap::new();
    let mut edges: BTreeMap<RoleName, Vec<RoleName>> = BTreeMap::new();
    for f in found {
        let file = f.file.file.clone();
        let Ok(name) = RoleName::parse(&f.id) else {
            continue;
        };
        let Some(mut w) =
            ctx.reader.read::<wr::RoleFile>(Kind::Role, &file, f.file.content.as_bytes(), &mut ctx.issues)
        else {
            continue;
        };
        let mut written = w.files.take().unwrap_or_default();
        if w.marks.contains(&RoleMarker::Locks) {
            written.extend(locks.iter().map(|l| format!("**/{}", l.file)));
        }
        let files = match globs::role_files(&written) {
            Ok(g) => g,
            Err(e) => {
                ctx.issues.error(&file, ptr("/files", e.index), e.why);
                continue;
            }
        };
        let mut part_of = Vec::new();
        for (i, p) in w.part_of.iter().flatten().enumerate() {
            part_of.extend(ctx.resolve::<RoleName>(p, &file, ptr("/part_of", i)));
        }
        for (i, part) in w.config.iter_mut().flatten().enumerate() {
            for (at, unknown) in part.read_formats(|f| ctx.names.engine.format_of(f)) {
                ctx.issues.error(&file, format!("/config/{i}{at}"), no_format(&unknown));
            }
            for (at, unknown) in part.unknown() {
                let why = format!("{{{unknown}}} is no value this part reads (03.44)");
                ctx.issues.error(&file, format!("/config/{i}{at}"), why);
            }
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

/// Command models: one pack each, a project pack's or the project layer's replacing a bundled one (06.8, 02.29);
/// their ecosystems exist, and no two answer to one alias (06.9).
pub(crate) fn compile_commands(found: Vec<Found>, ctx: &mut Ctx<'_>) -> BTreeMap<CommandId, CommandModel> {
    let mut out = BTreeMap::new();
    for f in found {
        let Ok(id) = CommandId::parse(&f.id) else {
            continue;
        };
        let file = f.file.file.clone();
        let Some((model, written)) = ctx.reader.read_raw::<crate::model::command::Command>(
            Kind::Command,
            &file,
            f.file.content.as_bytes(),
            &mut ctx.issues,
        ) else {
            continue;
        };
        if let Some(e) = &model.ecosystem {
            ctx.resolve::<EcosystemId>(e.as_str(), &file, "/ecosystem".into());
        }
        out.insert(id.clone(), CommandModel { id, provenance: f.provenance(), model: Saved::new(written, model) });
    }
    check_aliases(&out, ctx);
    out
}

/// Two command models answering to one alias are refused, in the project's file when one of them is bundled (06.9).
/// A command's own name is its model's, whatever another model's aliases.
fn check_aliases(models: &BTreeMap<CommandId, CommandModel>, ctx: &mut Ctx<'_>) {
    let mut by_file: Vec<&CommandModel> = models.values().collect();
    by_file.sort_by_key(|m| m.provenance.file.origin() != Origin::Bundled);
    let mut aliases: BTreeMap<&str, &CommandId> = BTreeMap::new();
    for m in by_file {
        for (i, alias) in m.model.aliases.iter().enumerate().filter(|(_, a)| !models.contains_key(a.as_str())) {
            if let Some(other) = aliases.insert(alias, &m.id).filter(|other| *other != &m.id) {
                let says = format!("the command models {other} and {} both answer to {alias} (06.9)", m.id);
                ctx.issues.error(&m.provenance.file, ptr("/aliases", i), says);
            }
        }
    }
}
