//! Actions (04.67–04.81): a tool operation, an engine function, a pack extension or a shell command, run for a `run`
//! enforcement or a fix; their output read into candidates (08.41–08.49), their rewrites kept or restored as the run
//! policy says (08.34, 08.35), their timeouts against the run's budget (08.31, 08.54).

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use forge_core::ids::ToolId;
use forge_core::output::{Finding, Location, Note, NoteKind, NoteSubject, Severity};
use forge_packs::model::code::kind;
use forge_packs::model::items::{Action, Fix, RunCheck};
use forge_sdk::action::{
    ActionRequest, ActionResponse, Attribution, Change as ReqChange, Coverage as ReqCoverage, LineRange,
    Location as ReqLocation, Outcome, ResolvedTool, RuleRef, ToolSlot,
};
use forge_sdk::data::DataSet;
use forge_tools::read::diagnostics::read_plain;
use forge_tools::read::{Each, FilesFrom, Hit, Once, ReadContext, ReadOutcome, ReportFile, Sharing};
use forge_tools::runner::RunFailure;
use forge_tools::{OpCall, OpInputs, OpOutcome};
use serde::Deserialize;

use super::{ActionMode, Done, Exec, Job, Reads, Voice, shell};
use crate::change::Coverage;
use crate::outcome::{Candidate, Origin, Ran, RuleRun, Skip};
use crate::policy::{ByFile, Fixes, PhaseMode, Rewrites, traits};

/// How an action ended, before the run decides what its output means.
#[derive(Debug)]
pub(crate) enum Ended {
    /// It ran: findings read from its output (or answered), and its exit status.
    Read {
        /// The findings, repository-relative.
        findings: Vec<Finding>,
        /// Its exit status (`0` for an answered response).
        status: i32,
        /// Its output, for an excerpt.
        output: String,
        /// Whether its findings are taken as they are.
        attribution: Attribution,
        /// Whether a reader decided (its `ok` statuses read as a pass).
        read: Reading,
        /// Each finding's attribution key, when its reader compares with a run on the base (06.83).
        keyed: Option<Keyed>,
    },
    /// It had no file to read: nothing applies, so it passes (06.71).
    NothingToRead,
    /// It did not judge.
    Skipped(Skip),
    /// Forge's own failure: a note, never a finding (08.33).
    Failed(Note),
    /// It ran past its own timeout (08.31).
    TimedOut {
        /// Its timeout.
        after: Duration,
        /// What it printed until then.
        output: String,
    },
}

/// The attribution keys of a reader's findings (`attribute.key`, 06.83), in the findings' order.
#[derive(Debug, Clone)]
pub(crate) struct Keyed {
    pub(crate) keys: Vec<String>,
    pub(crate) no_base: forge_tools::read::NoBase,
}

/// Who read an action's output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reading {
    /// The tool's reader, or the function's response: its findings are the result.
    Decided,
    /// The diagnostics forms (06.80): the exit status says whether it failed.
    Plain,
}

/// One performed action: how it ended, the command line it ran (for messages) and its notes.
#[derive(Debug)]
pub(crate) struct Performed {
    pub(crate) ended: Ended,
    pub(crate) command: String,
    pub(crate) notes: Vec<Note>,
}

impl Performed {
    fn ended(ended: Ended) -> Performed {
        Performed { ended, command: String::new(), notes: Vec::new() }
    }
}

/// Runs `action` for `job`, given `files` (repository-relative) when it takes some.
pub(crate) fn perform(exec: &Exec<'_>, job: &Job<'_>, action: &Action, files: &[String], own: Duration) -> Performed {
    let timeout = match exec.timeout(own) {
        Ok(t) => t,
        Err(skip) => return Performed::ended(Ended::Skipped(skip)),
    };
    match action {
        Action::Tool { tool, op, args } => {
            let call = OpCall { tool: tool.clone(), op: op.clone(), args: args.clone() };
            tool_op(exec, job, &call, Budget { files, timeout, own })
        }
        Action::Shell { script, tools, read } => shell::run(
            exec,
            job,
            shell::Script { text: script, tools, read: read.as_ref() },
            Budget { files, timeout, own },
        ),
        Action::Function { function, with } => {
            let request = request(exec, job, files, with, None);
            let sdk = pack_tools(exec, job, &request);
            let ports = forge_sdk::Ports::of(exec.world, &sdk);
            response(exec, job, exec.functions.call(function.as_str(), &request, &ports))
        }
        Action::Extension { code, with } => {
            let entry = exec.catalog.code_entry(forge_packs::CodeKind::Check, code.name());
            let request = request(exec, job, files, with, Some(entry));
            match exec.registry.get::<kind::Check>(code) {
                Ok(f) => {
                    let sdk = pack_tools(exec, job, &request);
                    let ports = forge_sdk::Ports::of(exec.world, &sdk);
                    let answer = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&request, &ports)));
                    match answer {
                        Ok(r) => response(exec, job, r),
                        Err(_) => Performed::ended(Ended::Failed(failure(
                            job,
                            format!("the extension {} broke", code.name()),
                        ))),
                    }
                }
                Err(issue) => Performed::ended(Ended::Failed(failure(job, issue.to_string()))),
            }
        }
    }
}

/// The SDK's tool port for one call: the run's resolutions of the tools the request declares.
fn pack_tools<'e>(exec: &Exec<'e>, job: &Job<'_>, request: &ActionRequest) -> forge_tools::sdk::PackTools<'e> {
    let resolved = request
        .tools
        .keys()
        .filter_map(|t| ToolId::parse(t).ok())
        .filter_map(|t| exec.tools.resolve(&job.unit.dir, &t).ok());
    forge_tools::sdk::PackTools::new(exec.tools.specs(), exec.tools.runner(), resolved)
}

fn failure(job: &Job<'_>, text: String) -> Note {
    Note::new(NoteKind::ForgeFailure, text).about(NoteSubject::Rule(job.rule.id.clone()))
}

/// A path a tool printed, as the repository's: absolute ones under the tree made relative, relative ones joined to
/// the unit (08.25).
fn repo_path(exec: &Exec<'_>, job: &Job<'_>, path: &str) -> String {
    let p = Path::new(path);
    if p.is_absolute() {
        for root in [exec.root, exec.repo] {
            if let Ok(rel) = p.strip_prefix(root) {
                return rel.to_string_lossy().into_owned();
            }
        }
        return path.to_owned();
    }
    job.unit.repo_path(path.trim_start_matches("./"))
}

/// Copies of `files` (relative to `run_dir`) with each text of `texts` replaced, at the same paths under `mirror`;
/// the copies' paths.
fn neutralised(
    files: &[String],
    run_dir: &Path,
    mirror: &Path,
    texts: &BTreeMap<String, String>,
) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for f in files {
        let src = run_dir.join(f);
        let dst = mirror.join(f);
        let mut text = std::fs::read_to_string(&src).map_err(|e| format!("{}: {e}", src.display()))?;
        for (from, to) in texts {
            text = text.replace(from, to);
        }
        if let Some(d) = dst.parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        std::fs::write(&dst, text).map_err(|e| format!("{}: {e}", dst.display()))?;
        out.push(dst.display().to_string());
    }
    Ok(out)
}

/// What an action is given and how long it may take.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Budget<'a> {
    /// Its files, repository-relative.
    pub(crate) files: &'a [String],
    /// Its timeout, cut to the run's budget.
    pub(crate) timeout: Duration,
    /// Its own timeout.
    pub(crate) own: Duration,
}

fn tool_op(exec: &Exec<'_>, job: &Job<'_>, call: &OpCall, budget: Budget<'_>) -> Performed {
    let Budget { files, timeout, own } = budget;
    let bound = match exec.tools.bind(&job.unit.dir, call) {
        Ok(b) => b,
        Err(refusal) => return Performed::ended(Ended::Skipped(Skip::Unavailable(refusal.note()))),
    };
    let spec = bound.spec();
    let reader = spec.readers.get(&call.op);
    // A shared reader's run is the run's, not the rule's (06.72): its files go where every reader finds them.
    let shared = reader.is_some_and(|r| r.sharing == Sharing::Shared);
    let owner = if shared { "shared".to_owned() } else { job.rule.id.as_str().replace('/', "-") };
    let work = exec.scratch.join("calls").join(format!(
        "{owner}-{}-{}-{}",
        job.unit.dir.replace('/', "-"),
        call.tool,
        call.op
    ));
    if let Err(e) = std::fs::create_dir_all(&work) {
        return Performed::ended(Ended::Skipped(Skip::CouldNotStart(format!("{}: {e}", work.display()))));
    }
    let report = work.join("report");
    let mut placeholders = BTreeMap::new();
    placeholders.insert("scratch".to_owned(), work.to_string_lossy().into_owned());
    placeholders.insert("dir".to_owned(), exec.unit_dir(&job.unit.dir).to_string_lossy().into_owned());
    placeholders.insert("report".to_owned(), report.to_string_lossy().into_owned());
    let codes = rule_codes(job, &call.tool);
    if let Some(r) = reader
        && let Err(why) = write_files(exec, (r, &exec.unit_dir(&job.unit.dir)), &codes, &work, &mut placeholders)
    {
        return Performed::ended(Ended::Skipped(Skip::ByAction(why)));
    }
    let report = match reader.map(|r| &r.report) {
        Some(ReportFile::Named(name)) => work.join(name),
        _ => report,
    };
    let (files, mut notes) = reader_files(exec, job, reader, files);
    let groups: Vec<Group<'_>> = match reader.map(|r| r.each) {
        Some(Each::File) => files.iter().map(|f| (vec![f.clone()], Some(("file", job.unit.relative(f))))).collect(),
        Some(Each::Dir) => {
            let mut dirs: BTreeMap<String, Vec<String>> = BTreeMap::new();
            for f in &files {
                let rel = job.unit.relative(f);
                let dir = rel.rsplit_once('/').map_or(String::new(), |(d, _)| d.to_owned());
                dirs.entry(dir).or_default().push(f.clone());
            }
            dirs.into_iter().map(|(d, fs)| (fs, Some(("dir", d)))).collect()
        }
        Some(Each::Run) | None => vec![(files.clone(), None)],
    };
    if groups.is_empty() || (files.is_empty() && reader.is_some_and(|r| r.each != Each::Run)) {
        return Performed { ended: Ended::NothingToRead, command: String::new(), notes };
    }
    let mut command = String::new();
    let mut merged: Option<Ended> = None;
    for (group, extra) in groups {
        let mut placeholders = placeholders.clone();
        // `each: dir` runs from each directory, with its files named from there (06 Formats, "Runs")
        let sub = extra.as_ref().filter(|(k, d)| *k == "dir" && !d.is_empty()).map(|(_, d)| d.clone());
        if let Some((k, v)) = extra {
            placeholders.insert(k.to_owned(), v);
        }
        let one = One { bound: &bound, reader, report: &report, timeout, own, sub: sub.as_deref() };
        let (ended, line) = run_once(exec, job, &one, &group, placeholders);
        if command.is_empty() {
            command = line;
        }
        merged = Some(match (merged, ended) {
            (None, e) => e,
            (
                Some(Ended::Read { mut findings, status, mut output, attribution, read, mut keyed }),
                Ended::Read { findings: more, status: s2, output: o2, keyed: k2, .. },
            ) => {
                findings.extend(more);
                output.push_str(&o2);
                if let (Some(k), Some(k2)) = (keyed.as_mut(), k2) {
                    k.keys.extend(k2.keys);
                }
                Ended::Read {
                    findings,
                    status: if status != 0 { status } else { s2 },
                    output,
                    attribution,
                    read,
                    keyed,
                }
            }
            (Some(Ended::Read { .. }), other) => other,
            (Some(first), _) => first,
        });
    }
    let mut ended = merged.unwrap_or(Ended::NothingToRead);
    if job.step == crate::policy::Step::Phase(forge_packs::model::items::Phase::Typecheck)
        && let Ended::Read { findings, keyed, status, .. } = &mut ended
    {
        let machine = drop_uninstalled(exec, job, &spec.diagnostics, findings, keyed.as_mut());
        // Every finding was the machine's: the tool's failing exit was theirs too, so the run passes (08.45).
        if machine.is_some() && findings.is_empty() {
            *status = 0;
        }
        notes.extend(machine);
    }
    notes.shrink_to_fit();
    Performed { ended, command, notes }
}

/// 08.45: a type check's unresolved import (06.82) of a module a declared dependency of its ecosystem provides is
/// the machine's state: it is dropped, and one `machine` note names them.
fn drop_uninstalled(
    exec: &Exec<'_>,
    job: &Job<'_>,
    diagnostics: &forge_tools::read::diagnostics::DiagnosticsSpec,
    findings: &mut Vec<Finding>,
    keyed: Option<&mut Keyed>,
) -> Option<Note> {
    let unresolved = |f: &Finding| {
        diagnostics
            .unresolved(&f.message)
            .or_else(|| f.code.as_ref().and_then(|c| diagnostics.unresolved(&format!("[{c}] {}", f.message))))
    };
    let mut dropped: Vec<(String, String)> = Vec::new();
    let mut declared: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let keep: Vec<bool> = findings
        .iter()
        .map(|f| {
            let Some((module, eco)) = unresolved(f) else {
                return true;
            };
            let names = declared.entry(eco.to_owned()).or_insert_with(|| declared_names(exec, job, eco));
            let root = module.split('.').next().unwrap_or(&module);
            let Some(dist) = names.get(&normalised(exec, eco, root)) else {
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
        .about(NoteSubject::Rule(job.rule.id.clone()))
    })
}

/// A name as `eco`'s `names` code normalises it.
fn normalised(exec: &Exec<'_>, eco: &str, name: &str) -> String {
    let ecosystems = exec.catalog.ecosystems();
    match ecosystems.ecosystems.iter().find(|(id, _)| id.as_str() == eco).and_then(|(_, e)| e.names.as_ref()) {
        Some(names) => exec.manifests.code.normalise(names, name),
        None => name.to_owned(),
    }
}

/// The dependencies of `eco` the job's unit declares, by normalised name, each as written.
fn declared_names(exec: &Exec<'_>, job: &Job<'_>, eco: &str) -> BTreeMap<String, String> {
    let dir = exec.unit_dir(&job.unit.dir);
    let mut out = BTreeMap::new();
    for source in exec.catalog.ecosystems().dependencies.iter().filter(|s| s.ecosystem.as_str() == eco) {
        for file in source.files.iter().filter(|f| !f.contains(['*', '?', '[', '{'])) {
            let Ok(text) = std::fs::read_to_string(dir.join(file)) else {
                continue;
            };
            for ((_, name), _) in exec.manifests.declared(file, &text).unwrap_or_default() {
                out.insert(name.clone(), name);
            }
        }
    }
    out
}

/// The files of one run of an operation, and the placeholder naming its file or directory (`each`).
type Group<'a> = (Vec<String>, Option<(&'a str, String)>);

/// One run of a bound operation.
struct One<'b> {
    bound: &'b forge_tools::BoundOp,
    reader: Option<&'b forge_tools::read::ReaderSpec>,
    report: &'b Path,
    timeout: Duration,
    own: Duration,
    /// The `each: dir` directory it runs from, unit-relative (`None`: the unit's).
    sub: Option<&'b str>,
}

/// The files a reader's operation gets: the given ones, or its `files` source, narrowed by `names`, without those
/// `cannot` names (each with its note).
fn reader_files(
    exec: &Exec<'_>,
    job: &Job<'_>,
    reader: Option<&forge_tools::read::ReaderSpec>,
    given: &[String],
) -> (Vec<String>, Vec<Note>) {
    use forge_core::glob::{Dialect, Glob};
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
    let globs = |pats: &[String]| pats.iter().filter_map(|p| Glob::new(p, Dialect::FILES).ok()).collect::<Vec<_>>();
    let names = globs(&r.names);
    let mut notes = Vec::new();
    let files = pool
        .into_iter()
        .filter(|f| names.is_empty() || names.iter().any(|g| g.is_match(&name(f))))
        .filter(|f| {
            for (pats, says) in &r.cannot {
                if globs(pats).iter().any(|g| g.is_match(&name(f))) {
                    let text = says.replace("{file}", &job.unit.relative(f));
                    notes.push(Note::new(NoteKind::NotEnforced, text).about(NoteSubject::Rule(job.rule.id.clone())));
                    return false;
                }
            }
            true
        })
        .collect();
    let _ = exec;
    (files, notes)
}

/// Runs the operation once on `files` and reads its output.
fn run_once(
    exec: &Exec<'_>,
    job: &Job<'_>,
    one: &One<'_>,
    files: &[String],
    placeholders: BTreeMap<String, String>,
) -> (Ended, String) {
    let One { bound, reader, report, timeout, own, sub } = *one;
    let spec = bound.spec();
    let in_sub = |f: String| match sub {
        Some(d) => f.strip_prefix(&format!("{d}/")).map_or_else(|| f.clone(), str::to_owned),
        None => f,
    };
    // the run's directory, repository-relative: the unit's, or its `each: dir` directory
    let run_dir = match sub {
        Some(d) if job.unit.dir.is_empty() => d.to_owned(),
        Some(d) => format!("{}/{d}", job.unit.dir),
        None => job.unit.dir.clone(),
    };
    let given: Vec<String> = files.iter().map(|f| in_sub(job.unit.relative(f))).collect();
    // `copies`: the tool runs from a directory holding only Forge's copies of the files, at their paths, with
    // `neutralise`'s texts replaced (06 Formats, "Runs")
    let mirror = report.parent().map(|w| w.join("copies")).filter(|_| reader.is_some_and(|r| r.copied));
    let mut cwd = exec.unit_dir(&run_dir);
    if let (Some(r), Some(m)) = (reader, &mirror) {
        let at = m.join(sub.unwrap_or_default());
        let _ = std::fs::remove_dir_all(&at);
        // the tool runs from it even when no file is copied: a missing directory fails its start as "No such file"
        if let Err(e) = std::fs::create_dir_all(&at) {
            return (Ended::Skipped(Skip::CouldNotStart(format!("{}: {e}", at.display()))), String::new());
        }
        if let Err(why) = neutralised(&given, &cwd, &at, &r.neutralise) {
            return (Ended::Skipped(Skip::CouldNotStart(why)), String::new());
        }
        cwd = at;
    }
    let inputs = OpInputs {
        files: given,
        base: exec.coverage.change().map(|c| c.base_copies.to_string_lossy().into_owned()),
        reader: placeholders,
        stdin: None,
        cwd: Some(cwd),
        timeout: Some(timeout),
    };
    let runner = exec.tools.runner();
    let command = command_line(&job.unit.dir, &bound.invocation(&runner, &inputs).display());
    let outcome = match reader.map(|r| r.sharing) {
        Some(Sharing::Shared) => {
            let key = format!("{}\0{}\0{command}\0{}", exec.root.display(), job.unit.dir, inputs.files.join("\0"));
            exec.shared.outcome(key, || bound.run(&runner, &inputs))
        }
        Some(Sharing::PerEnforcement) | None => bound.run(&runner, &inputs),
    };
    let ended = match outcome {
        OpOutcome::Ran(out) => {
            let status = out.code().unwrap_or(-1);
            let output = out.both();
            match reader {
                Some(r) => {
                    let report_text = match &r.report {
                        ReportFile::Output => None,
                        ReportFile::Forge | ReportFile::Named(_) => std::fs::read_to_string(report).ok(),
                    };
                    let kept = r.keep.as_deref().map(|entry| data_list(exec, entry));
                    // the copies stand at their unit-relative paths
                    let copies: Vec<std::path::PathBuf> =
                        std::iter::once(exec.root.to_path_buf()).chain(mirror.clone()).collect();
                    let file = files.first().filter(|_| r.each == Each::File);
                    let ctx = ReadContext {
                        tool: &bound.resolved().tool,
                        root: exec.repo,
                        copies: &copies,
                        scratch: Some(exec.scratch),
                        dir: Some(&run_dir),
                        file: file.map(String::as_str),
                        report: report_text.as_deref(),
                        diagnostics: Some(&spec.diagnostics),
                    };
                    match r.read(&out, &ctx) {
                        ReadOutcome::Hits(hits) => {
                            let hits: Vec<&Hit> = hits
                                .iter()
                                .filter(|h| {
                                    kept.as_ref().is_none_or(|k| h.code.as_ref().is_some_and(|c| k.contains(c)))
                                })
                                .filter(|h| job.codes.keeps(h.code.as_deref()) && bound.keeps(h.code.as_deref()))
                                .filter(|h| h.once == Once::Each || job.reads == Reads::First)
                                .collect();
                            let keyed =
                                r.attribute.as_ref().filter(|a| a.rerun == forge_tools::read::Rerun::OnBase).map(|a| {
                                    Keyed {
                                        keys: hits.iter().map(|h| attribution_key(&a.key, h)).collect(),
                                        no_base: a.no_base,
                                    }
                                });
                            Ended::Read {
                                findings: hits
                                    .iter()
                                    .map(|h| hit_finding(exec, job, h, &bound.resolved().tool))
                                    .collect(),
                                status,
                                output,
                                attribution: Attribution::ByFile,
                                read: Reading::Decided,
                                keyed,
                            }
                        }
                        ReadOutcome::Skipped(note) => Ended::Skipped(Skip::Unavailable(note)),
                    }
                }
                None => {
                    let hits = read_plain(&[&spec.diagnostics], &output);
                    Ended::Read {
                        findings: hits
                            .iter()
                            .filter(|h| job.codes.keeps(h.code.as_deref()) && bound.keeps(h.code.as_deref()))
                            .map(|h| hit_finding(exec, job, h, &bound.resolved().tool))
                            .collect(),
                        status,
                        output,
                        attribution: Attribution::ByFile,
                        read: Reading::Plain,
                        keyed: None,
                    }
                }
            }
        }
        OpOutcome::Usage(u) => Ended::Skipped(Skip::Unavailable(u.note())),
        OpOutcome::Failed(RunFailure::TimedOut { .. }) if timeout < own => {
            Ended::Skipped(Skip::BudgetSpent(exec.policy.budget))
        }
        OpOutcome::Failed(RunFailure::TimedOut { .. }) => Ended::TimedOut { after: own, output: String::new() },
        OpOutcome::Failed(f @ RunFailure::CouldNotStart { .. }) => Ended::Skipped(Skip::CouldNotStart(f.to_string())),
        OpOutcome::Failed(f) => Ended::Failed(f.note()),
    };
    (ended, command)
}

/// A finding's attribution key: the reader's template over its fields, never its line (06.83).
fn attribution_key(template: &str, hit: &Hit) -> String {
    forge_tools::read::render(template, &|n| {
        hit.fields.get(n).cloned().or_else(|| match n {
            "path" | "file" => Some(hit.path.clone().unwrap_or_default()),
            "code" => Some(hit.code.clone().unwrap_or_default()),
            "message" => Some(hit.message.clone()),
            _ => Some(String::new()),
        })
    })
}

/// The codes the rule's `tool` enforcements of `tool` switch on; in a scratch run, the scratch rules' (08.26).
fn rule_codes(job: &Job<'_>, tool: &ToolId) -> Vec<String> {
    if let super::Codes::Only(codes) = &job.codes {
        return codes.iter().cloned().collect();
    }
    job.rule
        .enforce
        .iter()
        .filter_map(|e| match e {
            forge_packs::model::items::Enforcement::Tool(t) if &t.tool == tool => Some(t.codes.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

/// The data entry `<data>.<key>`.
fn data_entry(exec: &Exec<'_>, entry: &str) -> serde_json::Value {
    let (name, key) = entry.split_once('.').unwrap_or((entry, ""));
    exec.catalog
        .all_data()
        .find(|d| d.name.as_str() == name)
        .and_then(|d| d.entries.get(key).cloned())
        .unwrap_or(serde_json::Value::Null)
}

/// The data entry `<data>.<key>` as a list of strings.
fn data_list(exec: &Exec<'_>, entry: &str) -> Vec<String> {
    data_entry(exec, entry).as_array().into_iter().flatten().filter_map(|c| c.as_str().map(str::to_owned)).collect()
}

/// The reader's `writes` (06 Formats, "Runs"), each under `work` and named by its placeholder.
fn write_files(
    exec: &Exec<'_>,
    (r, unit): (&forge_tools::read::ReaderSpec, &Path),
    codes: &[String],
    work: &Path,
    placeholders: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    use forge_tools::read::WrittenFrom;
    for (name, w) in &r.writes {
        let text = match &w.from {
            WrittenFrom::Text(t) => per_code(t, codes),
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

/// `text` with each line naming `{code}` written once per code.
fn per_code(text: &str, codes: &[String]) -> String {
    let mut out = String::new();
    for line in text.split_inclusive('\n') {
        if line.contains("{code}") {
            for c in codes {
                out.push_str(&line.replace("{code}", c));
            }
        } else {
            out.push_str(line);
        }
    }
    out
}

/// The command line as the person runs it: from the unit's directory when it is not the root (08.35).
pub(crate) fn command_line(unit: &str, line: &str) -> String {
    if unit.is_empty() { line.to_owned() } else { format!("(cd {unit} && {line})") }
}

fn hit_finding(exec: &Exec<'_>, job: &Job<'_>, hit: &Hit, tool: &ToolId) -> Finding {
    let mut f = hit.finding(job.rule.id.clone());
    if let Some(loc) = &mut f.location {
        loc.path = repo_path(exec, job, &loc.path);
    }
    if let (Some(code), Some(spec)) = (&f.code, exec.tools.spec(tool))
        && let Ok(Some(version)) = exec.tools.resolve(&job.unit.dir, tool).map(|r| r.version)
    {
        f.code = Some(forge_tools::ops::canonical_code(spec, code, &version));
    }
    f
}

/// The action request of an engine function or pack extension (spec 08 Formats): only what it declared (08.57),
/// never an accept entry (08.61).
///
/// `entry` is the extension's code entry (`Some(None)`: an extension whose entry is not loaded, which declared
/// nothing); an engine function (`None`) reads every data name and the roles its rule's unit was given.
fn request(
    exec: &Exec<'_>,
    job: &Job<'_>,
    files: &[String],
    with: &serde_json::Map<String, serde_json::Value>,
    entry: Option<Option<&forge_packs::model::code::CodeEntry>>,
) -> ActionRequest {
    let unit = &job.unit;
    let declared = match entry {
        Some(None) => Declared { data: Vec::new(), roles: Vec::new(), tools: Vec::new() },
        Some(Some(entry)) => Declared {
            data: entry.data.iter().map(|d| d.as_str().to_owned()).collect(),
            roles: entry.roles.iter().map(|r| r.as_str().to_owned()).collect(),
            tools: entry.tools.clone(),
        },
        // An engine function reads every data name and role; the tool its `with: {tool}` names is its declared tool.
        None => Declared {
            data: exec.catalog.all_data().map(|d| d.name.as_str().to_owned()).collect(),
            roles: unit.roles.keys().cloned().collect(),
            tools: with
                .get("tool")
                .and_then(serde_json::Value::as_str)
                .and_then(|t| ToolId::parse(t).ok())
                .into_iter()
                .collect(),
        },
    };
    let mut data = BTreeMap::new();
    for name in &declared.data {
        if let Some(d) = exec.catalog.all_data().find(|d| d.name.as_str() == name) {
            data.insert(name.clone(), serde_json::Value::Object(d.entries.clone().into_iter().collect()));
        }
    }
    let roles = declared
        .roles
        .iter()
        .filter_map(|r| unit.roles.get(r).map(|fs| (r.clone(), fs.iter().map(|f| unit.relative(f)).collect())))
        .collect();
    let tools = declared
        .tools
        .iter()
        .map(|t| {
            let slot = match exec.tools.resolve(&unit.dir, t) {
                Ok(r) => {
                    let (program, args) =
                        r.argv.split_first().map_or((String::new(), Vec::new()), |(p, a)| (p.clone(), a.to_vec()));
                    ToolSlot::Resolved(ResolvedTool {
                        program: program.into(),
                        args,
                        version: r.version.as_ref().map(ToString::to_string),
                    })
                }
                Err(u) => ToolSlot::Unavailable { why: u.to_string() },
            };
            (t.as_str().to_owned(), slot)
        })
        .collect();
    let change = match exec.coverage {
        Coverage::Whole(_) => ReqCoverage::Whole,
        Coverage::Change(c) => {
            let rel = |set: &mut dyn Iterator<Item = &String>| set.map(|p| unit.relative(p)).collect::<Vec<_>>();
            ReqCoverage::Change(ReqChange {
                base: c.base.to_request(),
                changed: rel(&mut c.changed.iter()),
                existing: rel(&mut c.existing.iter()),
                deleted: rel(&mut c.deleted.iter()),
                in_base: rel(&mut c.in_base.iter()),
                added: c
                    .added
                    .iter()
                    .map(|(p, r)| (unit.relative(p), r.iter().map(|(a, b)| LineRange(*a, *b)).collect()))
                    .collect(),
                base_copies: c.base_copies.join(&unit.dir),
            })
        }
    };
    let tmp = exec.scratch.join("calls").join(format!(
        "{}-{}",
        job.rule.id.as_str().replace('/', "-"),
        unit.dir.replace('/', "-")
    ));
    // A call without its own directory still runs; its code reports what it could not write.
    let _ = std::fs::create_dir_all(&tmp);
    ActionRequest {
        rule: RuleRef {
            id: job.rule.id.clone(),
            description: job.rule.description.clone(),
            severity: match super::rule_severity(job.rule) {
                Severity::Error => forge_sdk::action::Severity::Error,
                Severity::Advice => forge_sdk::action::Severity::Advice,
            },
        },
        trigger: exec.trigger,
        root: exec.root.to_path_buf(),
        unit: unit.dir.clone(),
        files: files.iter().map(|f| unit.relative(f)).collect(),
        change,
        roles,
        facts: unit.facts.clone(),
        data: DataSet::new(data),
        tools,
        active_rules: unit.active_rules.clone(),
        with: with.clone(),
        downloads: exec.policy.downloads,
        tmp,
        listing: unit.listing.clone(),
        settings: unit.settings.clone().unwrap_or(serde_json::Value::Null),
    }
}

/// What an action's code entry declared.
struct Declared {
    data: Vec<String>,
    roles: Vec<String>,
    tools: Vec<ToolId>,
}

/// The response of a function or extension, as the run reads it (08.58–08.60).
fn response(exec: &Exec<'_>, job: &Job<'_>, r: ActionResponse) -> Performed {
    let notes = r
        .notes
        .iter()
        .map(|n| Note::new(n.kind.into(), n.text.clone()).about(NoteSubject::Rule(job.rule.id.clone())))
        .collect();
    let ended = match r.outcome {
        Outcome::Skipped(why) => Ended::Skipped(Skip::ByAction(why)),
        Outcome::Ran => Ended::Read {
            findings: r
                .candidates
                .into_iter()
                .map(|c| {
                    let f = Finding::new(job.rule.id.clone(), c.severity.into(), c.message);
                    let f = match c.code {
                        Some(code) => f.with_code(code),
                        None => f,
                    };
                    let at = |p: &str| repo_path(exec, job, p);
                    match c.location {
                        ReqLocation::Line { file, line } => f.at(Location::line(at(&file), line)),
                        ReqLocation::File { file } => f.at(Location::file(at(&file))),
                        ReqLocation::Files { files } => {
                            let mut paths = files.iter().map(|p| Location::file(at(p)));
                            match paths.next() {
                                Some(first) => paths.fold(f.at(first), Finding::also),
                                None => f,
                            }
                        }
                        ReqLocation::Nowhere(_) => f,
                    }
                })
                .collect(),
            status: 0,
            output: String::new(),
            attribution: r.attribution,
            read: Reading::Decided,
            keyed: None,
        },
    };
    Performed { ended, command: String::new(), notes }
}

/// The `fail_on_warnings` option of a `run` enforcement.
#[derive(Deserialize, Default)]
struct RunOptions {
    fail_on_warnings: Option<bool>,
}

/// The excerpt of an output: its first non-empty lines, at most `lines` (08.47).
pub(crate) fn excerpt(output: &str, lines: usize) -> String {
    let kept: Vec<&str> = output.lines().filter(|l| !l.trim().is_empty()).take(lines).collect();
    if kept.is_empty() { "(it printed nothing)".to_owned() } else { kept.join("\n") }
}

/// Runs one action of a `run` enforcement and reads what it means (08.41–08.47).
pub(crate) fn run_check(exec: &Exec<'_>, job: &Job<'_>, check: &RunCheck, mode: ActionMode, voice: Voice) -> Done {
    let action = match mode {
        ActionMode::Whole => &check.whole,
        ActionMode::Files => check.files.as_ref().unwrap_or(&check.whole),
    };
    // A whole tool operation or shell judges the unit itself; a function or extension is given the run's files
    // either way (08 Formats, action request `files`).
    let files: &[String] = match (mode, action) {
        (ActionMode::Whole, Action::Tool { .. } | Action::Shell { .. }) => &[],
        (ActionMode::Whole | ActionMode::Files, _) => &job.files,
    };
    let restores = exec.policy.rewrites == Rewrites::Restored && mode == ActionMode::Files;
    let before = if restores { snapshot(exec.root, files) } else { Vec::new() };
    let performed = perform(exec, job, action, files, check.timeout);
    let mut done = Done::of(RuleRun::Ran(Ran::Clean));
    done.notes = performed.notes;
    let traits = traits(check.phase);
    let restored = if restores { restore(exec.root, &before) } else { Vec::new() };
    let mut candidates: Vec<Candidate> = restored
        .iter()
        .map(|p| Candidate {
            finding: super::finding_at(
                &job.rule.id,
                Severity::Error,
                p,
                None,
                format!(
                    "This file is not as its formatter or fixer writes it: run `{}`, then add it and commit again.",
                    performed.command
                ),
            ),
            origin: exec.origin_by_file(Some(p)),
        })
        .collect();
    match performed.ended {
        Ended::NothingToRead => {
            done.run =
                if candidates.is_empty() { RuleRun::Ran(Ran::Clean) } else { RuleRun::Ran(Ran::Found(candidates)) }
        }
        Ended::Skipped(skip) => done.run = RuleRun::Skipped(skip),
        Ended::Failed(note) => {
            done.notes.push(note);
            done.run = RuleRun::Ran(Ran::Clean);
        }
        Ended::TimedOut { after, output } => {
            let message = format!(
                "timed out after {}s and was stopped (a hung test, or a service that never answers?); its output until then:\n{}",
                after.as_secs(),
                excerpt(&output, traits.excerpt_lines)
            );
            candidates.push(Candidate {
                finding: forge_core::output::Finding::new(job.rule.id.clone(), Severity::Error, message),
                origin: if exec.whole() { Origin::WholeProject } else { Origin::Unlocated },
            });
            done.run = RuleRun::Ran(Ran::Found(candidates));
        }
        Ended::Read { .. } if voice == Voice::Silent => done.run = RuleRun::Ran(Ran::Clean),
        Ended::Read { findings, status, output, attribution, read, keyed } => {
            let options: RunOptions = serde_json::from_value(check.options.value().clone()).unwrap_or_default();
            // `fail_on_warnings`: what it printed fails the run even at exit 0; a run that printed nothing is clean
            let failed = status != 0 || (options.fail_on_warnings == Some(true) && !findings.is_empty());
            let by_file = match traits.by_file {
                ByFile::Yes => true,
                ByFile::WhenWholeRan => mode == ActionMode::Whole || !exec.whole(),
                ByFile::No => false,
            };
            let origin = |f: &Finding| match attribution {
                Attribution::SelfAttributed => exec.self_origin(),
                Attribution::ByFile if exec.whole() => Origin::WholeProject,
                Attribution::ByFile if by_file => exec.origin_by_file(f.location.as_ref().map(|l| l.path.as_str())),
                Attribution::ByFile => Origin::Unlocated,
            };
            // 08.47: the unread failure of a phase not judged by file is one candidate, its header and excerpt,
            // unless its output starts with a location.
            let unread_failure = read == Reading::Plain
                && failed
                && (findings.is_empty()
                    || (traits.by_file == ByFile::No && findings.first().is_some_and(|f| f.location.is_none())));
            let found = if unread_failure { Vec::new() } else { super::candidates(findings, origin) };
            if let Some(k) = keyed.filter(|_| !unread_failure && !exec.whole()) {
                let mut keys: Vec<Option<String>> = vec![None; candidates.len()];
                keys.extend(k.keys.into_iter().map(Some));
                done.rerun = Some(super::Rerun { keys, no_base: k.no_base });
            }
            candidates.extend(found);
            done.run = match (read, failed, candidates.is_empty()) {
                (_, _, true) if unread_failure => {
                    candidates.push(Candidate {
                        finding: Finding::new(
                            job.rule.id.clone(),
                            Severity::Error,
                            format!("{}\n{}", traits.header, excerpt(&output, traits.excerpt_lines)),
                        ),
                        origin: if exec.whole() { Origin::WholeProject } else { Origin::Unlocated },
                    });
                    RuleRun::Ran(Ran::Found(candidates))
                }
                (_, _, true) => RuleRun::Ran(Ran::Clean),
                (Reading::Plain, false, false) => {
                    done.notes.push(
                        Note::new(NoteKind::NotEnforced, "ok: only warnings")
                            .about(NoteSubject::Rule(job.rule.id.clone())),
                    );
                    RuleRun::Ran(Ran::OnlyWarnings)
                }
                (_, _, false) if candidates.iter().all(|c| forge_file(&c.finding)) => RuleRun::Ran(Ran::OnlyForgeFiles),
                (_, _, false) => RuleRun::Ran(Ran::Found(candidates)),
            };
        }
    }
    done
}

/// 06.83: the candidates of a keyed run lose those whose key the same run on the base also gave (each base finding
/// removes one, never by line); a candidate about a file the base did not have becomes advice when the reader says
/// `no_base: advice`. `before` is the base run's result, `None` when it gave nothing.
pub(crate) fn attribute_by_key(done: &mut Done, before: Option<&Done>, change: &crate::change::Change) {
    let Some(rerun) = done.rerun.take() else {
        return;
    };
    let RuleRun::Ran(Ran::Found(cands)) = &mut done.run else {
        return;
    };
    let mut was: BTreeMap<String, usize> = BTreeMap::new();
    for k in before.and_then(|b| b.rerun.as_ref()).into_iter().flat_map(|r| r.keys.iter().flatten()) {
        *was.entry(k.clone()).or_default() += 1;
    }
    let mut keys = rerun.keys.into_iter();
    cands.retain_mut(|c| {
        let key = keys.next().flatten();
        if let Some(n) = key.as_ref().and_then(|k| was.get_mut(k)).filter(|n| **n > 0) {
            *n -= 1;
            return false;
        }
        let no_base = c.finding.location.as_ref().is_some_and(|l| !change.in_base.contains(&l.path));
        if key.is_some() && no_base && rerun.no_base == forge_tools::read::NoBase::Advice {
            c.finding.severity = Severity::Advice;
        }
        // the base run did not give it: the change caused it, in whatever file it is (06.83, 08.43)
        if before.is_some_and(|b| matches!(b.run, RuleRun::Ran(_))) && c.origin == Origin::InUnchangedFile {
            c.origin = Origin::CausedElsewhere;
        }
        true
    });
    if cands.is_empty() {
        done.run = RuleRun::Ran(Ran::Clean);
    }
}

/// Whether a finding is about a file Forge owns (08.30).
fn forge_file(f: &Finding) -> bool {
    f.location.as_ref().is_some_and(|l| l.path.starts_with(".forge/") || l.path.starts_with(".claude/"))
}

/// The bytes of each file, to see what an action rewrote.
fn snapshot(root: &Path, files: &[String]) -> Vec<(String, Option<Vec<u8>>)> {
    files.iter().map(|f| (f.clone(), std::fs::read(root.join(f)).ok())).collect()
}

/// Puts back every file an action changed; the paths it put back (08.35).
fn restore(root: &Path, before: &[(String, Option<Vec<u8>>)]) -> Vec<String> {
    let mut out = Vec::new();
    for (path, bytes) in before {
        let now = std::fs::read(root.join(path)).ok();
        if now != *bytes {
            if let Some(b) = bytes {
                // A file that cannot be put back stays as the action wrote it; the finding still names it.
                let _ = std::fs::write(root.join(path), b);
            }
            out.push(path.clone());
        }
    }
    out
}

/// The options of a fix (04.78–04.81).
#[derive(Deserialize, Default)]
struct FixOptions {
    when_changed: Option<Vec<String>>,
    unless_new_dependency: Option<String>,
    requires: Option<Vec<String>>,
    applied: Option<String>,
    needed: Option<String>,
}

/// Applies, or names, a rule's fix (04.78–04.81, 08.39, 08.40).
pub(crate) fn fix(exec: &Exec<'_>, job: &Job<'_>, fix: &Fix) -> Done {
    let options: FixOptions = serde_json::from_value(fix.options.value().clone()).unwrap_or_default();
    let unit_dir = exec.unit_dir(&job.unit.dir);
    if options.requires.iter().flatten().any(|p| !unit_dir.join(p).exists()) {
        return Done::of(RuleRun::NotDue);
    }
    let unmatched = options
        .when_changed
        .as_ref()
        .is_some_and(|globs| exec.coverage.change().is_some() && changed_matching(exec, job, globs).is_empty());
    if unmatched {
        return Done::of(RuleRun::NotDue);
    }
    if let Some(manifest) = &options.unless_new_dependency
        && exec.policy.phase_mode == PhaseMode::AfterEdit
        && gives_new_dependency(exec, job, manifest)
    {
        return Done::of(RuleRun::NotDue);
    }
    let own = exec.policy.default_timeout;
    let check_fails = |exec: &Exec<'_>| -> Result<(bool, Vec<Note>), Skip> {
        let Some(check) = &fix.check else {
            return Ok((true, Vec::new()));
        };
        let p = perform(exec, job, check, &job.files, own);
        match p.ended {
            Ended::Read { findings, status, .. } => Ok((status != 0 || !findings.is_empty(), p.notes)),
            Ended::NothingToRead => Ok((false, p.notes)),
            Ended::TimedOut { .. } => Ok((true, p.notes)),
            Ended::Skipped(s) => Err(s),
            Ended::Failed(n) => Err(Skip::CouldNotStart(n.text)),
        }
    };
    match exec.policy.fixes {
        Fixes::NotApplied => Done::of(RuleRun::NotDue),
        Fixes::Needed => {
            if fix.check.is_none() {
                return Done::of(RuleRun::NotDue);
            }
            match check_fails(exec) {
                Err(skip) => Done::skipped(skip),
                Ok((false, notes)) => Done { notes, ..Done::of(RuleRun::Ran(Ran::Clean)) },
                Ok((true, notes)) => {
                    let command = apply_command(exec, job, &fix.apply);
                    let needed = options.needed.unwrap_or_else(|| job.rule.description.clone());
                    let message = format!("{needed}: run `{command}`, then add it and commit again.");
                    let c = Candidate {
                        finding: Finding::new(job.rule.id.clone(), Severity::Error, message),
                        origin: exec.self_origin(),
                    };
                    Done { notes, ..Done::of(RuleRun::Ran(Ran::Found(vec![c]))) }
                }
            }
        }
        Fixes::Applied => {
            let (fails, mut notes) = match check_fails(exec) {
                Err(skip) => return Done::skipped(skip),
                Ok(x) => x,
            };
            if !fails {
                return Done { notes, ..Done::of(RuleRun::Ran(Ran::Clean)) };
            }
            let mut watched: Vec<String> = job.files.clone();
            watched.extend(options.requires.iter().flatten().map(|p| job.unit.repo_path(p)));
            let before = snapshot(exec.root, &watched);
            let p = perform(exec, job, &fix.apply, &job.files, own);
            notes.extend(p.notes);
            let rewrote: Vec<super::Rewrite> = before
                .into_iter()
                .filter(|(path, bytes)| std::fs::read(exec.root.join(path)).ok() != *bytes)
                .map(|(path, before)| super::Rewrite { path, before })
                .collect();
            let changed: Vec<String> = rewrote.iter().map(|r| r.path.clone()).collect();
            let (findings, output) = match p.ended {
                Ended::Read { findings, output, .. } => (findings, output),
                Ended::NothingToRead => (Vec::new(), String::new()),
                Ended::Skipped(s) => {
                    return Done { notes, ..Done::skipped(s) };
                }
                Ended::Failed(n) => {
                    notes.push(n);
                    (Vec::new(), String::new())
                }
                Ended::TimedOut { output, .. } => (Vec::new(), output),
            };
            // What the fixer still reports is the rule's enforcements' to say.
            let _ = findings;
            let mut candidates: Vec<Candidate> = Vec::new();
            if !changed.is_empty() {
                let codes = fixed_codes(exec, &fix.apply, &output);
                let text = options.applied.as_deref().unwrap_or("Forge applied {codes} to {files}.");
                let message = text.replace("{files}", &changed.join(", ")).replace("{codes}", &codes);
                candidates.push(Candidate {
                    finding: Finding::new(job.rule.id.clone(), Severity::Advice, message),
                    origin: exec.self_origin(),
                });
            }
            let run = if candidates.is_empty() { Ran::Clean } else { Ran::Found(candidates) };
            Done { run: RuleRun::Ran(run), notes, rewrote, rerun: None }
        }
    }
}

/// The changed files of the job's unit (unit-relative) that match one of `globs`.
fn changed_matching(exec: &Exec<'_>, job: &Job<'_>, globs: &[String]) -> Vec<String> {
    use forge_core::glob::{Dialect, Glob};
    let Some(change) = exec.coverage.change() else {
        return Vec::new();
    };
    let globs: Vec<Glob> = globs.iter().filter_map(|g| Glob::new(g, Dialect::FILES).ok()).collect();
    change
        .changed
        .iter()
        .filter(|p| job.unit.dir.is_empty() || p.starts_with(&format!("{}/", job.unit.dir)))
        .map(|p| job.unit.relative(p))
        .filter(|rel| globs.iter().any(|g| g.is_match(rel)))
        .collect()
}

/// Whether the change gave a manifest matching `manifest` a dependency name its base copy (the turn-start copy, in
/// an after-edit run) lacked (04.79).
fn gives_new_dependency(exec: &Exec<'_>, job: &Job<'_>, manifest: &str) -> bool {
    let Some(change) = exec.coverage.change() else {
        return false;
    };
    changed_matching(exec, job, std::slice::from_ref(&manifest.to_owned())).iter().any(|rel| {
        let path = job.unit.repo_path(rel);
        let Ok(now) = std::fs::read_to_string(exec.root.join(&path)) else {
            return false;
        };
        let Some(now) = exec.manifests.declared(rel, &now) else {
            return false;
        };
        let before = change
            .base_copy(&path)
            .and_then(|c| std::fs::read_to_string(c).ok())
            .and_then(|t| exec.manifests.declared(rel, &t))
            .unwrap_or_default();
        now.keys().any(|k| !before.contains_key(k))
    })
}

/// The codes a fix run fixed, as its tool's fix summary says (06.81); `safe fixes` when it says none.
fn fixed_codes(exec: &Exec<'_>, apply: &Action, output: &str) -> String {
    let Action::Tool { tool, .. } = apply else {
        return "safe fixes".to_owned();
    };
    let mut codes: Vec<String> = exec
        .tools
        .spec(tool)
        .map(|s| s.diagnostics.fixed(output))
        .unwrap_or_default()
        .into_iter()
        .flat_map(|(_, c)| c)
        .collect();
    codes.sort();
    codes.dedup();
    if codes.is_empty() { "safe fixes".to_owned() } else { codes.join(", ") }
}

/// The command line of a fix's apply action, as the person runs it (04.80).
fn apply_command(exec: &Exec<'_>, job: &Job<'_>, action: &Action) -> String {
    match action {
        Action::Tool { tool, op, args } => {
            let call = OpCall { tool: tool.clone(), op: op.clone(), args: args.clone() };
            match exec.tools.bind(&job.unit.dir, &call) {
                Ok(b) => {
                    let inputs = OpInputs {
                        files: job.files.iter().map(|f| job.unit.relative(f)).collect(),
                        ..OpInputs::default()
                    };
                    let words: Vec<String> = b.resolved().argv.iter().cloned().chain(b.words(&inputs)).collect();
                    command_line(&job.unit.dir, &forge_core::shell::join(&words))
                }
                Err(_) => command_line(&job.unit.dir, &format!("{tool} {op}")),
            }
        }
        Action::Shell { script, .. } => {
            let line = shell::expand(exec, job, script, &job.files).unwrap_or_else(|_| (*script).clone());
            command_line(&job.unit.dir, &line)
        }
        Action::Function { function, .. } => format!("forge internal {}", function.as_str()),
        Action::Extension { code, .. } => format!("forge internal {}", code.name()),
    }
}
