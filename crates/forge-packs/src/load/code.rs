//! Code entries (02.40–02.47) and the settings Shape (02.56).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::Ctx;
use super::layout::Layout;
use crate::ids::{CodeName, PackId, RoleName, ToolId};
use crate::issues::{FileRef, Issues, Origin, ptr};
use crate::model::code::{CodeEntry, CodeKind};
use crate::wire;

/// A code entry's file, pointer and raw `data`, `roles` and `tools`, checked once every name is known (02.45).
pub(super) type PendingCode = (FileRef, String, Vec<String>, Vec<String>, Vec<String>);

/// 02.42: a form entry gives its shape, and only a form entry has one; only a check entry has `runs`.
fn shape_error(e: &wire::pack::CodeEntry) -> Option<&'static str> {
    if e.runs.is_some() && e.kind != CodeKind::Check {
        return Some("only a check entry has runs");
    }
    match (e.kind, e.shape) {
        (CodeKind::Form, None) => Some("a form entry gives its shape"),
        (CodeKind::Form, Some(_)) | (_, None) => None,
        (_, Some(_)) => Some("only a form entry has a shape"),
    }
}

/// Code entries: 02.40–02.42 and 02.47 (02.45 once every name is known).
pub(super) fn code_entries(layout: &Layout, packs: &BTreeMap<PackId, wire::pack::PackFile>, ctx: &mut Ctx<'_>) {
    for (id, w) in packs {
        let (Some(dir), Some(list)) = (layout.packs.get(id), &w.code) else {
            continue;
        };
        let file = &dir.pack.file;
        if dir.origin == Origin::Project {
            ctx.issues.error(file, "/code", "a project pack declares no code: it references bundled code (02.42)");
            continue;
        }
        for (i, e) in list.iter().enumerate() {
            declare(id, file, ptr("/code", i), e, ctx);
        }
    }
    check_compiled(ctx);
}

/// One code entry of `pack`, at `pointer`: well shaped (02.42), its name its own (02.41).
fn declare(pack: &PackId, file: &FileRef, pointer: String, e: &wire::pack::CodeEntry, ctx: &mut Ctx<'_>) {
    if let Some(m) = shape_error(e) {
        return ctx.issues.error(file, pointer, m);
    }
    let Ok(name) = CodeName::parse(&e.name) else { return };
    let key = (e.kind, name.clone());
    if let Some(prev) = ctx.code.get(&key) {
        let m = format!("the {} code {name} is already declared by {} (02.41)", key.0, prev.pack);
        return ctx.issues.error(file, ptr(&pointer, "name"), m);
    }
    if e.kind == CodeKind::Check && ctx.builtin(&e.name, true).is_some() {
        let m = format!("forge/{name} is a function of the engine: a check takes another name (02.41)");
        return ctx.issues.error(file, ptr(&pointer, "name"), m);
    }
    let (data, roles, tools) = (e.data.clone(), e.roles.clone(), e.tools.clone());
    let raw = (file.clone(), pointer, data.unwrap_or_default(), roles.unwrap_or_default(), tools.unwrap_or_default());
    ctx.pending_code.insert(key.clone(), raw);
    let (kind, shape, runs, description) = (e.kind, e.shape, e.runs.clone(), e.description.clone());
    let entry = CodeEntry {
        pack: pack.clone(),
        name,
        kind,
        shape,
        runs,
        description,
        data: vec![],
        roles: vec![],
        tools: vec![],
    };
    ctx.code.insert(key, entry);
}

/// 02.40: every declared entry is compiled into Forge; 02.47: every compiled extension is declared.
fn check_compiled(ctx: &mut Ctx<'_>) {
    let compiled: BTreeSet<(CodeKind, String)> = ctx.inventory.code().into_iter().collect();
    for ((kind, name), (file, pointer, ..)) in &ctx.pending_code {
        if !compiled.contains(&(*kind, name.as_str().to_owned())) {
            let m = format!("this Forge has no {kind} extension named {name} (02.40)");
            ctx.issues.error(file, ptr(pointer, "name"), m);
        }
    }
    let packs_root = FileRef::new(Origin::Bundled, "packs");
    for (kind, name) in compiled {
        if !CodeName::parse(&name).is_ok_and(|n| ctx.code.contains_key(&(kind, n))) {
            let m =
                format!("the {kind} extension {name} is compiled into Forge but no bundled pack declares it (02.47)");
            ctx.issues.error(&packs_root, "", m);
        }
    }
}

/// The kinds whose code runs declared tools (02.45): the others are called where no tool is resolved.
const RUN_TOOLS: [CodeKind; 2] = [CodeKind::Check, CodeKind::SetupAction];

/// 02.45: a code entry's data, roles and tools exist, `tools` on a kind that runs some; resolved onto the entry. Then
/// what is wrong with the compiled code against the entries (02.47).
pub(super) fn check_code_entries(ctx: &mut Ctx<'_>) {
    for (key, (file, pointer, data, roles, tools)) in std::mem::take(&mut ctx.pending_code) {
        let at = |field: &str, i: usize| ptr(&ptr(&pointer, field), i);
        if !tools.is_empty() && !RUN_TOOLS.contains(&key.0) {
            let m = format!("a {} runs no tool: only a check and a setup action do (02.45)", key.0);
            ctx.issues.error(&file, ptr(&pointer, "tools"), m);
        }
        let data = data.iter().enumerate().filter_map(|(i, s)| ctx.data_name(s, &file, at("data", i))).collect();
        let roles: Vec<RoleName> =
            roles.iter().enumerate().filter_map(|(i, s)| ctx.resolve(s, &file, at("roles", i))).collect();
        let tools: Vec<ToolId> =
            tools.iter().enumerate().filter_map(|(i, s)| ctx.resolve(s, &file, at("tools", i))).collect();
        if let Some(entry) = ctx.code.get_mut(&key) {
            (entry.data, entry.roles, entry.tools) = (data, roles, tools);
        }
    }
    let issues = ctx.inventory.code_issues(&ctx.code.values().collect::<Vec<_>>());
    let packs_root = FileRef::new(Origin::Bundled, "packs");
    issues.into_iter().for_each(|m| ctx.issues.error(&packs_root, "", format!("{m} (02.47)")));
}

/// 02.56: a settings Shape uses only the subset of spec 02.
pub(super) fn check_shape(s: &Value, pointer: &str, file: &FileRef, issues: &mut Issues) -> bool {
    let Some(map) = s.as_object() else {
        issues.error(file, pointer, "a Shape is a mapping");
        return false;
    };
    let keys_ok = map.iter().fold(true, |ok, (k, v)| check_key(k, v, ptr(pointer, k), file, issues) & ok);
    keys_ok & properties_alone(map, pointer, file, issues)
}

/// One key of a Shape, at `p`: in the subset, and its value well formed.
fn check_key(k: &str, v: &Value, p: String, file: &FileRef, issues: &mut Issues) -> bool {
    const KEYS: &[&str] = &["type", "description", "enum", "properties", "items", "minLength"];
    const TYPES: &[&str] = &["object", "array", "string", "boolean", "integer"];
    let message = match (k, v.as_object()) {
        ("items", _) => return check_shape(v, &p, file, issues),
        ("properties", Some(props)) => {
            return props.iter().fold(true, |ok, (name, sub)| check_shape(sub, &ptr(&p, name), file, issues) & ok);
        }
        ("properties", None) => "properties is a mapping".to_owned(),
        ("type", _) if !v.as_str().is_some_and(|t| TYPES.contains(&t)) => {
            "type is object, array, string, boolean or integer (02.56)".to_owned()
        }
        _ if !KEYS.contains(&k) => format!("{k} is outside the Shape subset (02.56)"),
        _ => return true,
    };
    issues.error(file, p, message);
    false
}

/// `type` is implied: an object with properties may say `type: object`, and a description.
fn properties_alone(map: &Map<String, Value>, pointer: &str, file: &FileRef, issues: &mut Issues) -> bool {
    let other = |(k, v): (&String, &Value)| match k.as_str() {
        "properties" | "description" => false,
        "type" => v.as_str() != Some("object"),
        _ => true,
    };
    if !map.contains_key("properties") || !map.iter().any(other) {
        return true;
    }
    let m = "an object with properties takes no other key than type: object and description (02.56)";
    issues.error(file, pointer, m);
    false
}
