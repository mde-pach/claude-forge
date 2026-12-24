//! A tool operation run for an action (04.67): bound for the unit, run once per group of the files its reader asks
//! for, the runs' readings added up.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use forge_core::glob::Glob;
use forge_core::ids::ToolId;
use forge_core::output::{Finding, Note, NoteKind};
use forge_core::relpath::dir_of;
use forge_packs::model::items::ToolCheck;
use forge_packs::model::values::DataEntry;
use forge_tools::config::says::{LayerSays, unstated_text};
use forge_tools::config::{self, LayerEntry, LayerFiles};
use forge_tools::ops::code_on_release;
use forge_tools::read::{CannotHole, Diagnostics, Each, FilesFrom, Reader};
use forge_tools::run_files::RunFiles;
use forge_tools::{BoundOp, OpCall};

use super::once::One;
use super::{Budget, Ended, Keyed, Performed};
use crate::exec::{Codes, Exec, Job};
use crate::outcome::Skip;

/// The files of one run of an operation, and the directory it runs from, unit-relative (`""`: the unit's).
type Group = (Vec<String>, String);

pub(super) fn tool_op(exec: &Exec<'_>, job: &Job<'_>, call: &OpCall, budget: Budget<'_>) -> Performed {
    let Budget { files, timeout, own } = budget;
    let bound = match exec.tools.bind(&job.unit.dir, call) {
        Ok(b) => b,
        Err(refusal) => return Performed::ended(Ended::Skipped(Skip::Unavailable(refusal.note()))),
    };
    let spec = bound.spec();
    let reader = spec.readers.get(&call.op);
    let work = match call_dir(exec, job, call, reader.is_some_and(|r| r.shared)) {
        Ok(w) => w,
        Err(skip) => return Performed::ended(Ended::Skipped(skip)),
    };
    let unit = exec.unit_dir(&job.unit.dir);
    let state_dir = match bound.keeps_state().then(|| super::super::shell::state_dir(exec, job)).transpose() {
        Ok(dir) => dir,
        Err(skip) => return Performed::ended(Ended::Skipped(skip)),
    };
    if bound.reads_base()
        && let Err(skip) = exec.base_copies()
    {
        return Performed::ended(Ended::Skipped(skip));
    }
    let data = |entry: &DataEntry| Ok(exec.catalog.entry(entry).clone());
    let run_files = match RunFiles::write(&work, reader, &rule_codes(job, &call.tool), &unit, data) {
        Ok(files) => files,
        Err(why) => return Performed::ended(Ended::Skipped(Skip::ByAction(why.to_string()))),
    };
    let config = match scratch_config(exec, &bound, &work) {
        Ok(config) => config,
        Err(why) => return Performed::ended(Ended::Skipped(Skip::ByAction(why))),
    };
    let (files, mut notes) = reader_files(job, reader, files);
    // what the resolution says of the tool in the unit: a declared tool not installed, a provider that gave nothing
    // (06.20, 06.151)
    let about = |t: &String| Note::new(NoteKind::Machine, t.clone()).about(&job.rule.id);
    notes.extend(bound.resolved().notes.iter().map(about));
    let groups = groups(job, reader.map(|r| r.each), &files);
    // 06.161: a reader taking the rule's files with none of them has nothing to read; run with none, the tool would
    // read the whole tree itself or refuse the command
    let no_files = files.is_empty() && reader.is_some_and(|r| r.each != Each::Run || r.files == FilesFrom::Scope);
    if groups.is_empty() || no_files {
        return Performed { ended: Ended::NothingToRead, command: String::new(), notes };
    }
    let runs: Vec<(Ended, String)> = groups
        .into_iter()
        .map(|(group, sub)| {
            let one = One {
                exec,
                job,
                bound: &bound,
                reader,
                run_files: &run_files,
                state_dir: state_dir.as_deref(),
                config: config.as_deref(),
                timeout,
                own,
                sub: &sub,
            };
            one.run(&group)
        })
        .collect();
    let command = runs.iter().map(|(_, line)| line).find(|line| !line.is_empty()).cloned().unwrap_or_default();
    let mut ended = runs.into_iter().map(|(e, _)| e).reduce(Ended::then).unwrap_or(Ended::NothingToRead);
    // Only a tool whose diagnostics declare `unresolved` (a type checker, 06.82) drops any.
    if let Ended::Read(r) = &mut ended {
        let machine = drop_uninstalled(exec, job, &spec.diagnostics, &mut r.findings, r.keyed.as_mut());
        // Every finding was the machine's: the tool's failing exit was theirs too, so the run passes (08.45).
        if machine.is_some() && r.findings.is_empty() {
            r.status = 0;
        }
        notes.extend(machine);
    }
    if let Ended::Read(r) = &ended {
        let (texts, alone) = unstated(job, &call.tool, &r.layer);
        if alone {
            ended = Ended::Skipped(Skip::ByAction(texts.join("; ")));
        } else {
            notes.extend(texts.into_iter().map(|text| Note::new(NoteKind::NotEnforced, text).about(&job.rule.id)));
        }
    }
    notes.shrink_to_fit();
    Performed { ended, command, notes }
}

/// What is said of the codes the project's config leaves without their plugin (06.60), and whether the rule runs no
/// other: it then did not run.
fn unstated(job: &Job<'_>, tool: &ToolId, layer: &LayerSays) -> (Vec<String>, bool) {
    let unstated = layer.unstated(|code| job.codes.keeps(Some(code)));
    let texts = unstated.iter().map(|(lack, codes)| unstated_text(tool.as_str(), lack, codes)).collect();
    let count: usize = unstated.values().map(Vec::len).sum();
    (texts, matches!(&job.codes, Codes::Only(codes) if count > 0 && codes.len() == count))
}

/// The directory of a call's files: the rule's, or for a shared reader the run's, not the rule's (06.72): its files
/// go where every reader finds them.
fn call_dir(exec: &Exec<'_>, job: &Job<'_>, call: &OpCall, shared: bool) -> Result<PathBuf, Skip> {
    let owner = if shared { "shared" } else { job.rule.id.as_str() };
    let work = exec.scratch_dir(&format!("{owner}/{}/{}", call.tool, call.op), &job.unit.dir);
    std::fs::create_dir_all(&work).map_err(|e| Skip::CouldNotStart(format!("{}: {e}", work.display())))?;
    Ok(work)
}

/// 08.26: in a scratch run, the configuration a tool the scratch rules ask is given, written in `work`: Forge's layer of
/// those rules alone, whatever the project's holds. `None` outside one, and for a tool no run can be given a
/// configuration.
fn scratch_config(exec: &Exec<'_>, bound: &BoundOp, work: &Path) -> Result<Option<PathBuf>, String> {
    let spec = bound.spec();
    let Some(checks) = exec.scratch_checks.get(&spec.id).filter(|_| config::forge_runs_layer(spec)) else {
        return Ok(None);
    };
    let rename = |code: &str| code_on_release(spec, code, bound.version()).ok();
    let entry = |c: &&ToolCheck| LayerEntry::of(c, LayerFiles::default(), c.codes.iter().map(String::as_str), &rename);
    let entries: Vec<LayerEntry> = checks.iter().filter_map(entry).collect();
    let text = config::render_own_layer(spec, &entries).map_err(|e| e.to_string())?;
    let layer = config::own_layer(spec).unwrap_or_default();
    let path = work.join(layer.rsplit('/').next().unwrap_or(&layer));
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(path))
}

/// The groups an operation runs on (`each`): each file, each directory's files, or all of them in one run.
fn groups(job: &Job<'_>, each: Option<Each>, files: &[String]) -> Vec<Group> {
    match each {
        Some(Each::File) => files.iter().map(|f| (vec![f.clone()], String::new())).collect(),
        Some(Each::Dir) => {
            let mut dirs: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for f in files {
                let rel = job.unit.relative(f);
                let dir = dir_of(&rel).to_owned();
                dirs.entry(dir).or_default().push(f.clone());
            }
            dirs.into_iter().map(|(dir, files)| (files, dir)).collect()
        }
        Some(Each::Run) | None => vec![(files.to_vec(), String::new())],
    }
}

/// 08.45: a type check's unresolved import (06.82) of a module a declared dependency of its ecosystem provides is
/// the machine's state: it is dropped, and one `machine` note names them.
fn drop_uninstalled(
    exec: &Exec<'_>,
    job: &Job<'_>,
    diagnostics: &Diagnostics,
    findings: &mut Vec<Finding>,
    keyed: Option<&mut Keyed>,
) -> Option<Note> {
    let unresolved = diagnostics.unresolved.as_ref()?;
    let eco = unresolved.ecosystem.as_str();
    let mut dropped: Vec<(String, String)> = Vec::new();
    let keep: Vec<bool> = findings
        .iter()
        .map(|f| {
            let Some(module) = unresolved.module(f.code.as_deref(), &f.message) else {
                return true;
            };
            let Some(names) = job.unit.dependencies.get(eco) else {
                return true;
            };
            let root = module.split('.').next().unwrap_or(&module);
            let own = exec.engine.manifests().normalise(eco, root);
            let modules = exec.catalog.ecosystems().ecosystems.get(eco).map(|e| &e.import_names);
            let provides = |dist: &&String| match modules.and_then(|m| m.get(*dist)) {
                Some(modules) => modules.iter().any(|m| m == root),
                None => **dist == own,
            };
            let Some(dist) = names.keys().find(provides) else {
                return true;
            };
            dropped.push((dist.clone(), module.clone()));
            false
        })
        .collect();
    let mut kept = keep.iter();
    findings.retain(|_| kept.next().copied().unwrap_or(true));
    if let Some(k) = keyed {
        let mut kept = keep.iter();
        k.keys.retain(|_| kept.next().copied().unwrap_or(true));
    }
    dropped.sort();
    dropped.dedup();
    (!dropped.is_empty()).then(|| {
        let list = dropped.iter().map(|(d, m)| format!("{d} ({m})")).collect::<Vec<_>>().join(", ");
        Note::new(
            NoteKind::Machine,
            format!(
                "dependencies are not installed in the environment Forge type-checks with: {list}; their imports are not checked until they are"
            ),
        )
        .about(&job.rule.id)
    })
}

/// The files a reader's operation gets: the given ones, or its `files` source, narrowed by `names`, without those
/// `cannot` names (each with its note).
fn reader_files(job: &Job<'_>, reader: Option<&Reader>, given: &[String]) -> (Vec<String>, Vec<Note>) {
    let Some(r) = reader else {
        return (given.to_vec(), Vec::new());
    };
    let pool: Vec<String> = match r.files {
        FilesFrom::Given => given.to_vec(),
        FilesFrom::None => Vec::new(),
        FilesFrom::Scope | FilesFrom::Change | FilesFrom::Top => {
            if given.is_empty() {
                job.files.clone()
            } else {
                given.to_vec()
            }
        }
    };
    let name = |f: &str| f.rsplit('/').next().unwrap_or(f).to_owned();
    let any = |globs: &[Glob], f: &str| globs.iter().any(|g| g.is_match(&name(f)));
    let mut notes = Vec::new();
    let files = pool
        .into_iter()
        .filter(|f| r.names.is_empty() || any(&r.names, f))
        .filter(|f| {
            let Some(says) = r.cannot.iter().find(|c| any(&c.names, f)).map(|c| &c.says) else {
                return true;
            };
            let text = says.fill(|CannotHole::File| job.unit.relative(f).into());
            notes.push(Note::new(NoteKind::NotEnforced, text).about(&job.rule.id));
            false
        })
        .collect();
    (files, notes)
}

/// The codes the rule's `tool` enforcements of `tool` switch on; in a scratch run, the scratch rules' (08.26).
fn rule_codes(job: &Job<'_>, tool: &ToolId) -> Vec<String> {
    if let Codes::Only(codes) = &job.codes {
        return codes.iter().cloned().collect();
    }
    job.rule
        .enforce
        .iter()
        .filter_map(|e| e.tool_check().filter(|t| &t.tool == tool).map(|t| t.codes.clone()))
        .flatten()
        .collect()
}
