//! A tool operation run for an action (04.67): bound for the unit, run once per group of the files its reader asks
//! for, the runs' readings added up.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use forge_core::glob::Glob;
use forge_core::ids::ToolId;
use forge_core::output::{Finding, Note, NoteKind};
use forge_tools::OpCall;
use forge_tools::read::{Diagnostics, Each, FilesFrom, Reader, ReportFile, WrittenFrom};

use super::once::One;
use super::{Budget, Ended, Keyed, Performed, data_entry};
use crate::exec::{Codes, Exec, Job};
use crate::outcome::Skip;

/// The files of one run of an operation, and the placeholder naming its file or directory (`each`).
type Group = (Vec<String>, Option<(&'static str, String)>);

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
    let report = work.join("report");
    let mut placeholders = BTreeMap::from([
        ("scratch".to_owned(), work.to_string_lossy().into_owned()),
        ("dir".to_owned(), unit.to_string_lossy().into_owned()),
        ("report".to_owned(), report.to_string_lossy().into_owned()),
    ]);
    if bound.names("state_dir") {
        match super::super::shell::state_dir(exec, job) {
            Ok(dir) => placeholders.insert("state_dir".to_owned(), dir.to_string_lossy().into_owned()),
            Err(skip) => return Performed::ended(Ended::Skipped(skip)),
        };
    }
    if let Some(r) = reader
        && let Err(why) = write_files(exec, (r, &unit), &rule_codes(job, &call.tool), &work, &mut placeholders)
    {
        return Performed::ended(Ended::Skipped(Skip::ByAction(why)));
    }
    let report = match reader.map(|r| &r.report) {
        Some(ReportFile::Named(name)) => work.join(name),
        _ => report,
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
        .map(|(group, extra)| {
            // `each: dir` runs from each directory, with its files named from there (06 Formats, "Runs")
            let sub = extra.as_ref().filter(|(k, d)| *k == "dir" && !d.is_empty()).map(|(_, d)| d.clone());
            let mut placeholders = placeholders.clone();
            placeholders.extend(extra.map(|(k, v)| (k.to_owned(), v)));
            let one = One { exec, job, bound: &bound, reader, report: &report, timeout, own, sub: sub.as_deref() };
            one.run(&group, placeholders)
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
    notes.shrink_to_fit();
    Performed { ended, command, notes }
}

/// The directory of a call's files: the rule's, or for a shared reader the run's, not the rule's (06.72): its files
/// go where every reader finds them.
fn call_dir(exec: &Exec<'_>, job: &Job<'_>, call: &OpCall, shared: bool) -> Result<PathBuf, Skip> {
    let owner = if shared { "shared".to_owned() } else { job.rule.id.as_str().replace('/', "-") };
    let name = format!("{owner}-{}-{}-{}", job.unit.dir.replace('/', "-"), call.tool, call.op);
    let work = exec.scratch.join("calls").join(name);
    std::fs::create_dir_all(&work).map_err(|e| Skip::CouldNotStart(format!("{}: {e}", work.display())))?;
    Ok(work)
}

/// The groups an operation runs on (`each`): each file, each directory's files, or all of them in one run.
fn groups(job: &Job<'_>, each: Option<Each>, files: &[String]) -> Vec<Group> {
    match each {
        Some(Each::File) => files.iter().map(|f| (vec![f.clone()], Some(("file", job.unit.relative(f))))).collect(),
        Some(Each::Dir) => {
            let mut dirs: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for f in files {
                let rel = job.unit.relative(f);
                let dir = rel.rsplit_once('/').map_or(String::new(), |(d, _)| d.to_owned());
                dirs.entry(dir).or_default().push(f.clone());
            }
            dirs.into_iter().map(|(d, fs)| (fs, Some(("dir", d)))).collect()
        }
        Some(Each::Run) | None => vec![(files.to_vec(), None)],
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
            let text = forge_core::template::fill(says, &[("file", &job.unit.relative(f))]);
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

/// The reader's `writes` (06 Formats, "Runs"), each under `work` and named by its placeholder.
fn write_files(
    exec: &Exec<'_>,
    (r, unit): (&Reader, &Path),
    codes: &[String],
    work: &Path,
    placeholders: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    for (name, w) in &r.writes {
        let text = match &w.from {
            WrittenFrom::Text(t) => forge_core::template::per_value(t, "code", codes),
            WrittenFrom::Empty => String::new(),
            WrittenFrom::Data(entry) => match data_entry(exec, entry) {
                serde_json::Value::String(s) => s,
                other => other.to_string(),
            },
            WrittenFrom::Blocks { files, keep } => files
                .iter()
                .find_map(|f| std::fs::read_to_string(unit.join(f)).ok())
                .map(|text| kept_blocks(&text, keep))
                .unwrap_or_default(),
        };
        let path = work.join(&w.file);
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        placeholders.insert(name.clone(), path.to_string_lossy().into_owned());
    }
    Ok(())
}

/// The top-level blocks of a YAML file whose key is one of `keep`, as written (a block: its key's line and the
/// indented, blank or comment lines after it).
fn kept_blocks(text: &str, keep: &[String]) -> String {
    let mut out = String::new();
    let mut kept = false;
    for line in text.split_inclusive('\n') {
        let top = !line.starts_with([' ', '\t', '#', '\n', '\r']) && !line.trim().is_empty();
        if top {
            let key = line.split_once(':').map_or("", |(k, _)| k.trim().trim_matches(['"', '\'']));
            kept = keep.iter().any(|k| k == key);
        }
        if kept {
            out.push_str(line);
        }
    }
    out
}
