//! The managers `ecosystem.yaml`s declare (03.75), each with its locks and its environment.

use std::collections::BTreeMap;

use super::reads::{package_reads, read_format};
use super::{EcoFile, check_way, each};
use crate::ids::{CommandId, EcosystemId, ToolId};
use crate::issues::{FileRef, Origin, ptr};
use crate::load::Ctx;
use crate::model::command::{Command, Does, OptionKind};
use crate::model::condition::Site;
use crate::model::ecosystem::{EcosystemIndex, EnvEntry, Lock, Manager};
use crate::model::support::CommandModel;
use crate::wire::ecosystem as w;

/// A manager with what it declares of a project: its locks and its environment.
pub(super) struct ReadManager {
    origin: Origin,
    file: FileRef,
    pub(super) manager: Manager,
    pub(super) locks: Vec<Lock>,
    pub(super) environment: Option<EnvEntry>,
}

/// The managers the files declare, by name: a project pack's replaces a bundled one whole, its locks and its
/// environment with it; two of one origin are refused.
pub(super) fn managers(
    files: &[EcoFile],
    commands: &BTreeMap<CommandId, CommandModel>,
    ctx: &mut Ctx<'_>,
) -> BTreeMap<String, ReadManager> {
    let mut out: BTreeMap<String, ReadManager> = BTreeMap::new();
    for (f, (name, m)) in files.iter().flat_map(|f| f.wire.managers.iter().flatten().map(move |m| (f, m))) {
        let at = ptr("/managers", name);
        let command = commands.iter().find(|(id, _)| id.as_str() == name).map(|(_, command)| &*command.model);
        let Some(read) = manager((name, m), command, f, &at, ctx) else { continue };
        match out.get(name) {
            Some(first) if first.origin == f.origin => {
                let why = format!("the manager {name} is already declared in {} (03.75)", first.file);
                ctx.issues.error(&f.file, at, why);
            }
            Some(ReadManager { origin: Origin::Project, .. }) => {}
            _ => {
                out.insert(name.clone(), read);
            }
        }
    }
    out
}

/// One manager (03.75): what its `command` adds and installs with, its locks (03.55) and its environment (03.66).
fn manager(
    (name, m): (&str, &w::Manager),
    command: Option<&Command>,
    f: &EcoFile,
    at: &str,
    ctx: &mut Ctx<'_>,
) -> Option<ReadManager> {
    let ecosystem = ctx.resolve::<EcosystemId>(&m.ecosystem, &f.file, ptr(at, "ecosystem"))?;
    let that = |does: Does| command.and_then(|c| c.that(name, does));
    let (add, sync) = (that(Does::Add), that(Does::Sync));
    if m.declare.is_some() && add.is_some() {
        let says = "packages are declared by hand only where no command adds them (03.75)";
        ctx.issues.error(&f.file, ptr(at, "declare"), says);
    }
    if m.locks.is_some() && m.manifest.is_none() {
        ctx.issues.error(&f.file, ptr(at, "locks"), "a lock derives from a manifest: name it, `manifest` (03.55)");
    }
    let locks = each(m.locks.as_ref(), &ptr(at, "locks"), |l, p| {
        let holds = l.ecosystem.as_deref().map(|e| ctx.resolve::<EcosystemId>(e, &f.file, ptr(&p, "ecosystem")));
        Some(Lock {
            ecosystem: holds.unwrap_or_else(|| Some(ecosystem.clone()))?,
            manager: name.to_owned(),
            files: l.file.clone().into_vec(),
            made_by: l.made_by.clone(),
            manifest: m.manifest.clone()?.into_vec(),
            format: read_format(l.read.as_ref(), l.file.as_slice(), &f.file, (&p, "file"), ctx)?,
            read: package_reads(l.read.as_ref(), f, &p, ctx),
        })
    });
    let environment = m.environment.as_ref().map(|e| {
        let at = ptr(at, "environment");
        for (i, way) in e.find.iter().enumerate() {
            check_way(way, &f.file, format!("{at}/find/{i}"), ctx);
        }
        if let Some(tool) = &e.runs_on {
            let at = ptr(&at, "runs_on");
            ctx.resolve::<ToolId>(tool.as_str(), &f.file, at.clone());
            if e.launch.is_none() {
                ctx.issues.error(&f.file, at, "it is what `launch` runs on, and there is none (06.21)");
            }
        }
        EnvEntry {
            ecosystem: ecosystem.clone(),
            manager: name.to_owned(),
            when: ctx.run(e.when.as_ref(), &f.file, ptr(&at, "when"), Site::Environment),
            find: e.find.clone(),
            launch: e.launch.clone(),
            runs_on: e.runs_on.clone(),
        }
    });
    let manager = Manager {
        ecosystem,
        says: m.says.clone(),
        requirements: add.as_ref().and_then(|(_, o)| o.of(OptionKind::Requirements).first().cloned()),
        add: add.map(|(line, _)| line),
        sync: sync.map(|(line, _)| line),
        exec: m.exec.clone(),
        declare: m.declare.clone(),
    };
    Some(ReadManager { origin: f.origin, file: f.file.clone(), manager, locks, environment })
}

/// 03.8: a manager's name is a value of its ecosystem's manager fact.
pub(super) fn check_manager(index: &EcosystemIndex, name: &str, m: &ReadManager, ctx: &mut Ctx<'_>) {
    let ecosystem = &m.manager.ecosystem;
    let fact = index.ecosystems.get(ecosystem).and_then(|e| e.manager.clone());
    let why = match fact.and_then(|f| index.facts.get(&f)) {
        Some(f) if f.values().contains(&name) => return,
        Some(f) => format!("the fact {} cannot take {name} (03.8)", f.name),
        None => format!("the ecosystem {ecosystem} names no manager fact"),
    };
    ctx.issues.error(&m.file, ptr("/managers", name), why);
}
