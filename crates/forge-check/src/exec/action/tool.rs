//! A tool operation run for an action (04.67): bound for the unit, run once per file, per directory or on all the files
//! it reads, the runs' readings added up.

use std::collections::BTreeMap;
use std::path::PathBuf;

use forge_core::ids::ToolId;
use forge_core::output::{Finding, Note, NoteKind};
use forge_core::relpath::dir_of;
use forge_packs::ids::EcosystemId;
use forge_packs::model::items::Takes;
use forge_packs::model::support::Operation;
use forge_tools::config::says::{LayerSays, unstated_text};
use forge_tools::config::{self, LayerEntry, LayerFiles};
use forge_tools::ops::code_on_release;
use forge_tools::{BoundOp, OpCall};

use super::once::One;
use super::{Budget, Ended, Keyed, Performed};
use crate::exec::{Codes, Exec, Job, ScratchCheck};
use crate::outcome::Skip;

/// The files of one run of an operation, and the directory it runs from, unit-relative (`""`: the unit's).
type Group = (Vec<String>, String);

pub(super) fn tool_op(exec: &Exec<'_>, job: &Job<'_>, call: &OpCall, takes: &Takes, budget: Budget<'_>) -> Performed {
    let Budget { files, timeout, own } = budget;
    let bound = match exec.tools.bind(&job.unit.dir, call) {
        Ok(b) => b,
        Err(refusal) => return Performed::ended(Ended::Skipped(Skip::Unavailable(refusal.note()))),
    };
    let work = exec.scratch_dir(&format!("{}/{}/{}", job.rule.id, call.tool, call.op), &job.unit.dir);
    let state_dir = match bound.keeps_state().then(|| super::super::shell::state_dir(exec, job)).transpose() {
        Ok(dir) => dir,
        Err(skip) => return Performed::ended(Ended::Skipped(skip)),
    };
    if bound.reads_base()
        && let Err(skip) = exec.base_copies()
    {
        return Performed::ended(Ended::Skipped(skip));
    }
    let config = match scratch_config(exec, &bound, &work) {
        Ok(config) => config,
        Err(why) => return Performed::ended(Ended::Skipped(Skip::ByAction(why))),
    };
    // what the resolution says of the tool in the unit: a declared tool not installed, a provider that gave nothing
    // (06.20, 06.151)
    let about = |t: &String| Note::new(NoteKind::Machine, t.clone()).about(&job.rule.id);
    let mut notes: Vec<Note> = bound.resolved().notes.iter().map(about).collect();
    // 06.161: an operation that reads files, with none of them, has nothing to read; run with none, the tool would read
    // the whole tree itself or refuse the command
    let Some(groups) = groups(job, call, bound.decl(), files) else {
        return Performed { ended: Ended::NothingToRead, command: String::new(), notes };
    };
    let runs: Vec<(Ended, String)> = groups
        .into_iter()
        .map(|(group, sub)| {
            let one = One {
                exec,
                job,
                bound: &bound,
                takes,
                work: &work,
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
    // Only an operation whose findings say `uninstalled` (a type checker's, 06.82) drops any.
    if let Ended::Read(r) = &mut ended {
        let machine = drop_uninstalled(exec, job, &bound, &mut r.findings, r.keyed.as_mut());
        // Every finding was the machine's: the tool's failing exit was theirs too, so the run passes (08.45).
        if machine.is_some() && r.findings.is_empty() {
            r.status = 0;
        }
        notes.append(&mut r.notes);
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

/// 08.26: in a scratch run, the configuration a tool the scratch rules ask is given, written in `work`: Forge's layer of
/// those rules alone, whatever the project's holds. `None` outside one, and for a tool no run can be given a
/// configuration.
fn scratch_config(exec: &Exec<'_>, bound: &BoundOp, work: &std::path::Path) -> Result<Option<PathBuf>, String> {
    let spec = bound.spec();
    let Some(checks) = exec.scratch_checks.get(&spec.id).filter(|_| config::forge_runs_layer(spec)) else {
        return Ok(None);
    };
    let rename = |code: &str| code_on_release(spec, code, bound.version()).ok();
    let entry = |c: &ScratchCheck<'_>| {
        LayerEntry::of(c.check, LayerFiles::default(), c.codes.iter().map(String::as_str), &rename)
    };
    let entries: Vec<LayerEntry> = checks.iter().filter_map(entry).collect();
    let text = config::render_own_layer(spec, &entries).map_err(|e| e.to_string())?;
    let layer = config::own_layer(spec).unwrap_or_default();
    std::fs::create_dir_all(work).map_err(|e| format!("{}: {e}", work.display()))?;
    let path = work.join(layer.rsplit('/').next().unwrap_or(&layer));
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(path))
}

/// The runs of `op` for the files it reads (06.71): one per file (`{file}`), one per directory (`in_each_directory`),
/// else one. Those files are the ones `given`, else the rule's, unless the call's own arguments say what to read
/// (`{args}`); of them, those `reads` names. `None`: it reads files and there is none.
fn groups(job: &Job<'_>, call: &OpCall, op: &Operation, given: &[String]) -> Option<Vec<Group>> {
    let pool = if !given.is_empty() {
        given
    } else if !op.reads_files() || call.args.len() > op.params() {
        return Some(vec![(Vec::new(), String::new())]);
    } else {
        &job.files
    };
    let name = |f: &str| f.rsplit('/').next().unwrap_or(f).to_owned();
    let read = |f: &&String| op.reads.is_empty() || op.reads.iter().any(|g| g.is_match(&name(f)));
    let files: Vec<String> = pool.iter().filter(read).cloned().collect();
    if files.is_empty() {
        return None;
    }
    if op.takes_a_file() {
        return Some(files.into_iter().map(|f| (vec![f], String::new())).collect());
    }
    if !op.in_each_directory {
        return Some(vec![(files, String::new())]);
    }
    let mut dirs: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for f in files {
        dirs.entry(dir_of(&job.unit.relative(&f)).to_owned()).or_default().push(f);
    }
    Some(dirs.into_iter().map(|(dir, files)| (files, dir)).collect())
}

/// 08.45: a type check's import of a module (06.82) a declared dependency of its tool's ecosystem provides is
/// the machine's state: it is dropped, and one `machine` note names them.
fn drop_uninstalled(
    exec: &Exec<'_>,
    job: &Job<'_>,
    bound: &BoundOp,
    findings: &mut Vec<Finding>,
    keyed: Option<&mut Keyed>,
) -> Option<Note> {
    let uninstalled = bound.decl().findings.as_ref()?.uninstalled.as_ref()?;
    let mut dropped: Vec<(String, String)> = Vec::new();
    let keep: Vec<bool> = findings
        .iter()
        .map(|f| {
            let Some(module) = uninstalled.named(&f.message, "module") else {
                return true;
            };
            let root = module.split('.').next().unwrap_or(module);
            let provider = |eco: &EcosystemId| {
                let eco = eco.as_str();
                let own = exec.engine.manifests().normalise(eco, root);
                let modules = exec.catalog.ecosystems().ecosystems.get(eco).map(|e| &e.import_names);
                let provides = |dist: &&String| match modules.and_then(|m| m.get(*dist)) {
                    Some(modules) => modules.iter().any(|m| m == root),
                    None => **dist == own,
                };
                job.unit.dependencies.get(eco)?.keys().find(provides).cloned()
            };
            let Some(dist) = bound.spec().package.as_ref().and_then(|p| provider(&p.ecosystem)) else {
                return true;
            };
            dropped.push((dist, module.to_owned()));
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
