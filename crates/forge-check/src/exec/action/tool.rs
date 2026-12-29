//! A tool operation run for an action (04.67): bound for the unit, run once per file, per directory or on all the files
//! it reads, the runs' readings added up.

use std::collections::BTreeSet;
use std::path::PathBuf;

use forge_core::ids::ToolId;
use forge_core::output::{Note, NoteKind};
use forge_core::relpath::name_of;
use forge_model::{EnforcementHere, UnitId};
use forge_packs::ids::EcosystemId;
use forge_packs::model::items::{Action, Enforcement, Rule, Takes};
use forge_packs::model::support::{InEach, Operation};
use forge_tools::config::says::{LayerSays, unstated_text};
use forge_tools::config::{self, LayerEntry, LayerFiles};
use forge_tools::ops::{Refusal, code_on_release};
use forge_tools::{BoundOp, OpCall};

use super::once::One;
use super::{Budget, Ended, Performed, Readout, groups};
use crate::exec::{Codes, Exec, Job, ScratchCheck, Work};
use crate::outcome::{Part, Skip};

pub(super) fn tool_op(
    exec: &Exec<'_>,
    job: &Job<'_>,
    (call, takes, in_each): (&OpCall, &Takes, Option<&InEach>),
    budget: Budget<'_>,
) -> Result<Performed, Skip> {
    let Budget { files, timeout, own } = budget;
    let unavailable = |refusal: Refusal| Skip::Unavailable(refusal.note());
    let bound = exec.tools.bind(&job.unit.dir, call).map_err(unavailable)?;
    let (taken, told) = codes_told(exec, job, (call, takes), bound.decl());
    let selects = !bound.decl().select.is_empty();
    // no code of the rule is on here: there is nothing to run for
    if taken.as_ref().is_some_and(BTreeSet::is_empty) && (selects || job.part == Part::Fix) {
        return Ok(Performed { ended: Ended::NothingToRead, command: String::new(), notes: Vec::new() });
    }
    let bound = if let Some(taken) = taken.as_ref().filter(|_| selects) {
        // a release that has none of them has nothing to check (06.52)
        let had = taken.iter().map(|code| code_on_release(bound.spec(), code, bound.version()));
        had.reduce(Result::or).transpose().map_err(unavailable)?;
        bound.selecting(&told)
    } else {
        bound
    };
    let taken = taken.unwrap_or_default();
    let work = exec.scratch_dir(&format!("{}/{}/{}", job.rule.id, call.tool, call.op), &job.unit.dir);
    let state_dir = bound.keeps_state().then(|| super::super::shell::state_dir(exec, job)).transpose()?;
    if bound.reads_base() {
        exec.base_copies()?;
    }
    let config = scratch_config(exec, &bound, &work).map_err(Skip::ByAction)?;
    // what the resolution says of the tool in the unit: a declared tool not installed, a provider that gave nothing
    // (06.20, 06.151)
    let about = |t: &String| Note::new(NoteKind::Machine, t.clone()).about(&job.rule.id);
    let mut notes: Vec<Note> = bound.resolved().notes.iter().map(about).collect();
    // 06.161: an operation that reads files, with none of them, has nothing to read; run with none, the tool would read
    // the whole tree itself or refuse the command
    // 06.177: nor has one whose files the project's configuration of the tool all leaves out
    let files = files_read(job, call, bound.decl(), files).and_then(|files| {
        let any = !files.is_empty();
        let given = forge_tools::config::given(bound.spec(), exec.root, &job.unit.dir, files);
        (!any || !given.is_empty()).then_some(given)
    });
    let Some(files) = files else {
        return Ok(Performed { ended: Ended::NothingToRead, command: String::new(), notes });
    };
    let runs: Vec<(Ended, String)> = groups(job, in_each, files)
        .into_iter()
        .map(|(group, sub)| {
            let one = One {
                exec,
                job,
                bound: &bound,
                takes,
                told: &told,
                own_codes: &taken,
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
        let machine = drop_uninstalled(exec, job, &bound, r);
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
    Ok(Performed { ended, command, notes })
}

/// The codes `job` takes of the operation `call` (`None`: every finding), a fix those of its rule that are on
/// (06.173); and those it is told: its own for a fix, else those of every rule of the
/// run that takes codes of the operation in the units of the job's files, so that they share one run (06.72, 06.173).
fn codes_told(
    exec: &Exec<'_>,
    job: &Job<'_>,
    (call, takes): (&OpCall, &Takes),
    op: &Operation,
) -> (Option<BTreeSet<String>>, Vec<String>) {
    let units = exec.plan.facts().units();
    let of_files: BTreeSet<UnitId> = job.files.iter().map(|f| units.of_path(f)).collect();
    let of_tool = |e: &Enforcement| e.tool_check().is_some_and(|check| check.tool == call.tool);
    // what a `tool` enforcement switches on, where the operation is told it on its command line
    let told_it = |here: &&EnforcementHere<'_>| !op.select.is_empty() && of_tool(here.enforcement);
    let own: Option<BTreeSet<String>> = match (&takes.codes, job.part, &job.codes) {
        (codes, Part::Fix, _) => {
            let named = match codes {
                Some(codes) => Some(codes.iter().collect()),
                None if op.is_told_codes() => codes_named(job.rule, &call.tool),
                None => None,
            };
            let activation = exec.plan.activation();
            let on = |code: &&String| {
                of_files.iter().any(|unit| !activation.is_off(exec.catalog, (&call.tool, *unit), code))
            };
            named.map(|named: Vec<&String>| named.into_iter().filter(on).cloned().collect())
        }
        (Some(codes), ..) => Some(codes.iter().cloned().collect()),
        (None, Part::Enforcement(i), Codes::Only(codes)) if !op.select.is_empty() => {
            job.rule.enforce.get(i).and_then(Enforcement::tool_check).map(|_| codes.clone())
        }
        _ => None,
    };
    let mut told = own.clone().unwrap_or_default();
    if !told.is_empty() && !matches!(job.work, Work::Fix(_)) {
        let rules = exec.plan.rules().filter(|r| exec.only.is_none_or(|only| only.contains(&r.rule.id)));
        let there = rules.flat_map(|r| &r.units).filter(|ru| of_files.contains(&ru.unit));
        for here in there.flat_map(|ru| &ru.enforcements).filter(|here| here.in_effect()) {
            told.extend(Some(here).filter(told_it).and_then(EnforcementHere::codes_on).into_iter().flatten());
            told.extend(here.enforcement.actions().filter_map(|a| codes_taken(a, call)).flatten().cloned());
        }
    }
    (own, told.into_iter().collect())
}

/// The codes of `tool` that the enforcements of `rule` name; `None` where none names any.
fn codes_named<'a>(rule: &'a Rule, tool: &ToolId) -> Option<Vec<&'a String>> {
    let checks = rule.enforce.iter().filter_map(Enforcement::tool_check).filter(|c| c.tool == *tool).map(|c| &c.codes);
    let taken = rule.enforce.iter().flat_map(Enforcement::actions).filter_map(|action| match action {
        Action::Tool { tool: runs, takes, .. } if runs == tool => takes.codes.as_ref(),
        _ => None,
    });
    let named: Vec<&String> = checks.chain(taken).flatten().collect();
    (!named.is_empty()).then_some(named)
}

/// The codes `action` takes of the operation `call`, if it runs it.
fn codes_taken<'a>(action: &'a Action, call: &OpCall) -> Option<&'a Vec<String>> {
    match action {
        Action::Tool { tool, op, takes, .. } if (tool, op) == (&call.tool, &call.op) => takes.codes.as_ref(),
        _ => None,
    }
}

/// What is said of the codes the project's config leaves without their plugin (06.60), and whether the rule runs no
/// other: it then did not run.
fn unstated(job: &Job<'_>, tool: &ToolId, layer: &LayerSays) -> (Vec<String>, bool) {
    let unstated = layer.unstated(|code| job.codes.keeps(Some(code)));
    let texts = unstated.iter().map(|(lack, codes)| unstated_text(tool.as_str(), lack, codes)).collect();
    let count: usize = unstated.values().map(Vec::len).sum();
    (texts, matches!(&job.codes, Codes::Only(codes) if count > 0 && codes.len() == count))
}

/// 08.26: in a scratch run, the configuration a tool the scratch rules ask is given, written in `work`: Forge's layer
/// of those rules alone, whatever the project's holds. `None` outside one, and for a tool no run can be given a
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
    let text = config::render_layer(spec, &entries).map_err(|e| e.to_string())?;
    let layer = config::own_layer(spec).unwrap_or_default();
    std::fs::create_dir_all(work).map_err(|e| format!("{}: {e}", work.display()))?;
    let path = work.join(name_of(&layer));
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(path))
}

/// The files `op` is given (06.71): those `given`, else the rule's, unless the call's own arguments say what to read
/// (`{args}`); of them, those `reads` names. `None`: it reads files and there is none.
fn files_read(job: &Job<'_>, call: &OpCall, op: &Operation, given: &[String]) -> Option<Vec<String>> {
    let pool = match given {
        [] if !op.reads_the_rules_files(&call.args) => return Some(Vec::new()),
        [] => job.files.as_slice(),
        given => given,
    };
    let read = |f: &&String| op.reads.is_empty() || op.reads.iter().any(|g| g.is_match(name_of(f)));
    let files: Vec<String> = pool.iter().filter(read).cloned().collect();
    (!files.is_empty()).then_some(files)
}

/// 08.45: a type check's import of a module (06.82) a declared dependency of its tool's ecosystem provides is
/// the machine's state: it is dropped, and one `machine` note names them.
fn drop_uninstalled(exec: &Exec<'_>, job: &Job<'_>, bound: &BoundOp, r: &mut Readout) -> Option<Note> {
    let uninstalled = bound.decl().findings.as_ref()?.uninstalled.as_ref()?;
    let mut dropped: Vec<(String, String)> = Vec::new();
    r.retain(|f| {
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
        let Some(dist) = bound.spec().packages.iter().find_map(|p| provider(&p.ecosystem)) else {
            return true;
        };
        dropped.push((dist, module.to_owned()));
        false
    });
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
