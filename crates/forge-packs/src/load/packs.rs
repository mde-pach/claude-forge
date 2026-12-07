//! Packs compiled from their `pack.yaml`s: composition (02.21, 02.44), level (02.17–02.19), condition, norms,
//! settings shape, tool_off, and the whens' cycles (02.14).

use std::collections::{BTreeMap, BTreeSet};

use super::code::check_shape;
use super::layout::{self, ItemKind, Layout, PackDir};
use super::{Ctx, find_cycle};
use crate::ids::{PackId, ToolId};
use crate::issues::{FileRef, Issues, ptr};
use crate::model::condition::Site;
use crate::model::items::{Activation, Level, Norm, Pack, Shape, ToolOff};
use crate::model::{Owner, Provenance};
use crate::wire::pack::PackFile;

/// Each pack's composed packs: itself, its parent chain, and the packs its own `when` names positively.
pub(super) fn composes(packs: &BTreeMap<PackId, PackFile>) -> BTreeMap<PackId, BTreeSet<PackId>> {
    let composed = |id: &PackId, w: &PackFile| -> BTreeSet<PackId> {
        let named = w.when.iter().flat_map(|when| when.packs_named(true)).filter_map(|p| PackId::parse(p).ok());
        let with_ancestors = |p: PackId| p.ancestors().chain([p.clone()]).collect::<Vec<_>>();
        std::iter::once(id.clone()).chain(named).flat_map(with_ancestors).collect()
    };
    packs.iter().map(|(id, w)| (id.clone(), composed(id, w))).collect()
}

/// Compiles every pack; checks the whens across packs (02.14).
pub(super) fn compile_packs(
    layout: &Layout,
    wire: BTreeMap<PackId, PackFile>,
    ctx: &mut Ctx<'_>,
) -> BTreeMap<PackId, Pack> {
    check_whens(layout, &wire, &mut ctx.issues);
    let levels: BTreeMap<PackId, Level> = wire
        .iter()
        .filter(|(id, _)| id.is_root())
        .map(|(id, w)| (id.clone(), w.level.unwrap_or(Level::Project)))
        .collect();
    let mut out = BTreeMap::new();
    for (id, w) in wire {
        let Some(dir) = layout.packs.get(&id) else { continue };
        check_lineage(&id, &w, layout, &dir.pack.file, &mut ctx.issues);
        let level = root_of(&id).and_then(|r| levels.get(&r)).copied().unwrap_or(Level::Project);
        out.insert(id.clone(), compile_pack(id, w, dir, level, ctx));
    }
    out
}

/// Each pack lists its child packs.
pub(super) fn link_children(packs: &mut BTreeMap<PackId, Pack>) {
    let ids: Vec<PackId> = packs.keys().cloned().collect();
    for id in ids {
        if let Some(p) = id.parent().and_then(|parent| packs.get_mut(&parent)) {
            p.children.push(id);
        }
    }
}

/// The root pack of `id`.
fn root_of(id: &PackId) -> Option<PackId> {
    id.segments().next().and_then(|s| PackId::parse(s).ok())
}

/// A child pack takes its root pack's level (02.17), and its root and parent packs are loaded (02.35).
fn check_lineage(id: &PackId, w: &PackFile, layout: &Layout, file: &FileRef, issues: &mut Issues) {
    if id.is_root() {
        return;
    }
    if w.level.is_some() {
        issues.error(file, "/level", "a child pack takes its root pack's level (02.17)");
    }
    if root_of(id).is_some_and(|r| !layout.packs.contains_key(&r)) {
        issues.error(file, "", "a child pack's root pack is not loaded");
    }
    if let Some(parent) = id.parent().filter(|p| !layout.packs.contains_key(p)) {
        issues.error(file, "", format!("the parent pack {parent} is not loaded (02.35)"));
    }
}

/// One pack, of `level`.
fn compile_pack(id: PackId, w: PackFile, dir: &PackDir, level: Level, ctx: &mut Ctx<'_>) -> Pack {
    let file = &dir.pack.file;
    let activation = match level {
        Level::User => user_level(dir, &w, &mut ctx.issues),
        Level::Project => Activation::When(ctx.plan(w.when.as_ref(), file, "/when".into(), Site::Pack)),
    };
    let norms = w.norms.iter().flatten().enumerate().map(|(i, n)| Norm {
        text: n.text.clone(),
        when: ctx.plan(n.when.as_ref(), file, ptr(&ptr("/norms", i), "when"), Site::Norm),
    });
    let norms = norms.collect();
    let settings = w.settings.as_ref().filter(|s| check_shape(s, "/settings", file, &mut ctx.issues));
    let tool_off = w.tool_off.iter().flatten().enumerate().filter_map(|(i, t)| {
        let tool = ctx.resolve::<ToolId>(&t.tool, file, ptr(&ptr("/tool_off", i), "tool"))?;
        Some(ToolOff { tool, code: t.code.clone(), reason: t.reason.clone() })
    });
    let tool_off = tool_off.collect();
    let code = ctx.code.values().filter(|c| c.pack == id).cloned().collect();
    let provenance = Provenance {
        file: file.clone(),
        owner: Owner::Pack(id.clone()),
        overrides: None,
        hash: layout::hash(&dir.pack),
    };
    let composes = ctx.composes.get(&id).map(|s| s.iter().filter(|p| **p != id).cloned().collect()).unwrap_or_default();
    Pack {
        parent: id.parent(),
        id,
        provenance,
        description: w.description,
        activation,
        norms,
        code,
        settings: settings.map(|s| Shape::new(s.clone())),
        tool_off,
        children: Vec::new(),
        composes,
    }
}

/// A user-level pack has no when (02.18) and holds none of what 02.19 lists, one issue per kind: a field at its
/// pointer, a directory or file at the pack.
fn user_level(dir: &PackDir, w: &PackFile, issues: &mut Issues) -> Activation {
    let file = &dir.pack.file;
    if w.when.is_some() {
        issues.error(file, "/when", "a user-level pack has no when (02.18)");
    }
    let held = [
        ("", "rules/", dir.items.get(&ItemKind::Rule).is_some_and(|m| !m.is_empty())),
        ("", "setups/", !dir.setups.is_empty()),
        ("", "roles/", dir.items.get(&ItemKind::Role).is_some_and(|m| !m.is_empty())),
        ("", "ecosystem.yaml", dir.ecosystem.is_some()),
        ("/norms", "norms", w.norms.is_some()),
    ];
    for (pointer, what, _) in held.into_iter().filter(|(_, _, holds)| *holds) {
        issues.error(file, pointer, format!("a user-level pack holds no {what} (02.19)"));
    }
    Activation::User
}

/// 02.14: a pack's when names no pack of its own subtree, and the packs' whens form no cycle.
fn check_whens(layout: &Layout, wire: &BTreeMap<PackId, PackFile>, issues: &mut Issues) {
    let edges: BTreeMap<PackId, Vec<PackId>> = wire
        .iter()
        .filter_map(|(id, w)| {
            let named = w.when.as_ref()?.packs_named(false).into_iter().filter_map(|p| PackId::parse(p).ok());
            Some((id.clone(), named.collect()))
        })
        .collect();
    let file = |id: &PackId| layout.packs.get(id).map(|d| &d.pack.file);
    for (id, p) in edges.iter().flat_map(|(id, named)| named.iter().filter(|p| p.is_within(id)).map(move |p| (id, p))) {
        if let Some(f) = file(id) {
            let m = format!("a pack's when cannot name itself or a pack of its own subtree ({p}) (02.14)");
            issues.error(f, "/when", m);
        }
    }
    let mut state = BTreeMap::new();
    for id in edges.keys() {
        if let Some(cycle) = find_cycle(id, &edges, &mut state, &mut Vec::new())
            && let Some(f) = file(id)
        {
            let path: Vec<String> = cycle.iter().map(ToString::to_string).collect();
            issues.error(f, "/when", format!("the packs' whens form a cycle: {} (02.14)", path.join(" → ")));
        }
    }
}
