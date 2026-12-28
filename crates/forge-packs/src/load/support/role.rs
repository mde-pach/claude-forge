//! Roles (spec 03): where each says its files are, compiled.

use std::collections::BTreeMap;

use crate::ids::RoleName;
use crate::issues::{FileRef, RefusedEntry, ptr};
use crate::load::cond::At;
use crate::load::{Ctx, Found, file_test, find_cycle, globs};
use crate::model::ecosystem::Lock;
use crate::model::role_config::{From, NEAREST_DIR, Part, Source};
use crate::model::support::{Role, RoleMarker};
use crate::wire::{Kind, role as wr};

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
            written.extend(locks.iter().flat_map(|l| &l.files).map(|name| format!("**/{name}")));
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
        let parts = w.config.take().unwrap_or_default().into_iter().enumerate();
        let config = parts.filter_map(|(i, w)| part(w, &file, &format!("/config/{i}"), ctx)).collect();
        edges.insert(name.clone(), part_of.clone());
        out.insert(
            name.clone(),
            Role {
                name,
                provenance: f.provenance(),
                description: w.description,
                files,
                config,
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

/// The part written at `p`; `None` when some of it is refused.
fn part(w: wr::Part, file: &FileRef, p: &str, ctx: &mut Ctx<'_>) -> Option<Part> {
    let known = |n: &str| w.values.contains_key(n) || (w.nearest.is_some() && n == NEAREST_DIR);
    let mut ok = true;
    for (i, pattern) in w.patterns.iter().enumerate() {
        if let Some(unknown) = pattern.glob.holes().find(|h| !known(h.as_str())) {
            let why = format!("{{{}}} is no value this part reads (03.44)", unknown.as_str());
            ctx.issues.error(file, ptr(&ptr(p, "patterns"), i), why);
            ok = false;
        }
    }
    let by_key = w.values.values().any(|v| !v.keys.is_empty());
    let from = match (w.from, w.nearest) {
        (Some(_), Some(_)) => {
            ctx.issues.error(
                file,
                p.to_owned(),
                "a part reads its values `from` a file, or is about the `nearest` one",
            );
            return None;
        }
        (None, _) if !w.values.is_empty() => {
            ctx.issues.error(file, ptr(p, "values"), "values are read in a file: name it, `from: package.json`");
            return None;
        }
        (None, None) => From::Nothing,
        (None, Some(nearest)) => {
            let at = At { file, pointer: ptr(p, "nearest"), site: () };
            From::Nearest(file_test::nearest(&nearest, &at, &mut ctx.names, &mut ctx.issues)?)
        }
        (Some(from), None) => {
            let at = ptr(p, "from");
            let sources = match from {
                wr::From::One(source) => vec![source_of(source, by_key, file, &at, ctx)?],
                wr::From::First(wr::First { first }) => {
                    let each = first.into_iter().enumerate();
                    let at = ptr(&at, "first");
                    let each: Vec<_> = each.map(|(i, s)| source_of(s, by_key, file, &ptr(&at, i), ctx)).collect();
                    each.into_iter().collect::<Option<_>>()?
                }
            };
            From::First(sources, w.values)
        }
    };
    ok.then_some(Part { from, patterns: w.patterns })
}

/// The source written at `p`, read by its keys where it has one, or where a value of the part has (`by_key`).
fn source_of(w: wr::Source, by_key: bool, file: &FileRef, p: &str, ctx: &mut Ctx<'_>) -> Option<Source> {
    let (files, key, steps, listed) = match w {
        wr::Source::Whole(file) => (vec![file], None, Vec::new(), false),
        wr::Source::Part(w) => (w.files.into_vec(), w.key, w.steps, true),
    };
    let by_key = by_key || key.is_some();
    let named =
        if by_key { RefusedEntry::each(&files, |f| ctx.names.engine.read_by_key(f)).map(|_| ()) } else { Ok(()) };
    let globs = match named.and_then(|()| globs::role_files(&files)) {
        Ok(globs) => globs,
        Err(e) => {
            let at = if listed { ptr(&ptr(p, "files"), e.index) } else { p.to_owned() };
            ctx.issues.error(file, at, e.why);
            return None;
        }
    };
    let keys = match &key {
        Some(key) => {
            let at = At { file, pointer: ptr(p, "key"), site: () };
            file_test::key_paths(key, &at, &mut ctx.issues)?
        }
        None => Vec::new(),
    };
    Some(Source { files: globs, by_key, keys, steps })
}
