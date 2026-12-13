//! One run of a bound tool operation (06 Formats, "Runs"): from the unit's directory, its `each: dir` directory or a
//! directory of Forge's copies; its output read by the operation's reader, or as plain diagnostics (06.80).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use forge_core::output::Finding;
use forge_packs::ids::OpName;
use forge_sdk::action::Attribution;
use forge_sdk::types::Asked;
use forge_tools::output::ToolOutput;
use forge_tools::read::diagnostics::read_plain;
use forge_tools::read::{Each, Hit, Once, ReadContext, ReadOutcome, Reader, ReportFile};
use forge_tools::runner::RunFailure;
use forge_tools::{BoundOp, OpCall, OpInputs, OpOutcome};

use super::{Ended, Keyed, Reading, Readout, command_line, data_list, repo_path};
use crate::exec::{Exec, Job, Reads};
use crate::outcome::Skip;

/// One run of a bound operation.
pub(super) struct One<'b> {
    pub(super) exec: &'b Exec<'b>,
    pub(super) job: &'b Job<'b>,
    pub(super) bound: &'b BoundOp,
    pub(super) reader: Option<&'b Reader>,
    pub(super) report: &'b Path,
    pub(super) timeout: Duration,
    pub(super) own: Duration,
    /// The `each: dir` directory it runs from, unit-relative (`None`: the unit's).
    pub(super) sub: Option<&'b str>,
}

impl One<'_> {
    /// Runs the operation once on `files` and reads its output; the command line it ran.
    pub(super) fn run(&self, files: &[String], placeholders: BTreeMap<String, String>) -> (Ended, String) {
        let (exec, job) = (self.exec, self.job);
        let in_sub = |f: String| match self.sub {
            Some(d) => f.strip_prefix(&format!("{d}/")).map_or_else(|| f.clone(), str::to_owned),
            None => f,
        };
        // the run's directory, repository-relative: the unit's, or its `each: dir` directory
        let run_dir = match self.sub {
            Some(d) if job.unit.dir.is_empty() => d.to_owned(),
            Some(d) => format!("{}/{d}", job.unit.dir),
            None => job.unit.dir.clone(),
        };
        let given: Vec<String> = files.iter().map(|f| in_sub(job.unit.relative(f))).collect();
        let (cwd, mirror) = match self.cwd(&run_dir, &given) {
            Ok(at) => at,
            Err(why) => return (Ended::Skipped(Skip::CouldNotStart(why)), String::new()),
        };
        let inputs = OpInputs {
            files: given,
            base: exec.coverage.change().map(|c| c.base_copies.to_string_lossy().into_owned()),
            reader: placeholders,
            stdin: None,
            cwd: Some(cwd.clone()),
            timeout: Some(self.timeout),
        };
        let runner = exec.tools.runner();
        let command = command_line(&job.unit.dir, &self.bound.invocation(&runner, &inputs).display());
        let outcome = if let Some(out) = self.served(&inputs, &cwd) {
            OpOutcome::Ran(out)
        } else if exec.overlay.is_some() {
            let why = "its server did not answer".to_owned();
            return (Ended::Skipped(Skip::Unserved(why)), command);
        } else if self.reader.is_some_and(|r| r.shared) {
            let key = format!("{}\0{}\0{command}\0{}", exec.root.display(), job.unit.dir, inputs.files.join("\0"));
            exec.shared.outcome(key, || self.bound.run(&runner, &inputs))
        } else {
            self.bound.run(&runner, &inputs)
        };
        let ended = match outcome {
            OpOutcome::Ran(out) => match self.reader {
                Some(r) => self.read(r, &out, files, (&run_dir, mirror)),
                None => self.plain(&out),
            },
            OpOutcome::Usage(u) => Ended::Skipped(Skip::Unavailable(u.note())),
            OpOutcome::Failed(f) => self.failed(f),
        };
        (ended, command)
    }

    /// What the operation's server answers in place of its command line (06.155): a run of an operation it serves,
    /// from the unit's directory, with no arguments, when the unit's type service runs that server. A whole-project
    /// ask serves a run given no files; a file-by-file ask, the files given, or those its `files` operation names.
    fn served(&self, inputs: &OpInputs, cwd: &Path) -> Option<ToolOutput> {
        let served = self.bound.decl().served.as_ref()?;
        let copies = self.reader.is_some_and(|r| r.copies.is_some());
        if self.sub.is_some() || copies || !self.bound.args().is_empty() {
            return None;
        }
        let spec = self.bound.spec();
        let types = spec.serve.as_ref()?.types.as_ref()?;
        let unit = &self.job.unit.dir;
        let in_unit = |f: &str| if unit.is_empty() { f.to_owned() } else { format!("{unit}/{f}") };
        let files: Vec<String> = match (served.ask.per_file(), inputs.files.is_empty()) {
            (false, true) => Vec::new(),
            (false, false) => return None,
            (true, false) => inputs.files.iter().map(|f| in_unit(f)).collect(),
            (true, true) => self.listed(served.files.as_deref()?, cwd)?,
        };
        let left = self.exec.deadline.saturating_duration_since(std::time::Instant::now());
        // the files of its language only: the others are not the server's to read
        let watched = |p: &str| {
            Path::new(p).extension().and_then(|e| e.to_str()).is_some_and(|e| types.watch.iter().any(|w| w == e))
        };
        let overlay = self.exec.overlay.unwrap_or_default().iter().filter(|o| watched(&o.path)).cloned().collect();
        let asked = Asked { ask: Some(served.ask), files, overlay };
        let answer = self.exec.types.served(unit, (&spec.server_slot()?, &served.by), asked, left).ok()?;
        Some(forge_tools::served::output(served, &answer, cwd))
    }

    /// The files the tool's operation `op` names, one per line of its output (from `cwd`, or absolute), as the
    /// repository has them (relative, or absolute outside it); `None` when it does not run.
    fn listed(&self, op: &str, cwd: &Path) -> Option<Vec<String>> {
        let tool = self.bound.resolved().tool.clone();
        let call = OpCall { tool, op: OpName::parse(op).ok()?, args: Vec::new() };
        let bound = self.exec.tools.bind(&self.job.unit.dir, &call).ok()?;
        let inputs = OpInputs { cwd: Some(cwd.to_path_buf()), timeout: Some(self.timeout), ..OpInputs::default() };
        let OpOutcome::Ran(out) = bound.run(&self.exec.tools.runner(), &inputs) else {
            return None;
        };
        let root = self.exec.root;
        let named = |l: &str| {
            let at = cwd.join(l.trim());
            at.strip_prefix(root)
                .map_or_else(|_| at.to_string_lossy().into_owned(), |r| r.to_string_lossy().into_owned())
        };
        Some(out.stdout.lines().filter(|l| !l.trim().is_empty()).map(named).collect())
    }

    /// The directory it runs from: the run's, or with `copies` one holding only Forge's copies of the files, at
    /// their paths, with `neutralise`'s texts replaced (06 Formats, "Runs"); and the directory of copies.
    fn cwd(&self, run_dir: &str, given: &[String]) -> Result<(PathBuf, Option<PathBuf>), String> {
        let cwd = self.exec.unit_dir(run_dir);
        let copies = self.reader.and_then(|r| r.copies.as_ref());
        let (Some(c), Some(mirror)) = (copies, self.report.parent().map(|w| w.join("copies"))) else {
            return Ok((cwd, None));
        };
        let at = mirror.join(self.sub.unwrap_or_default());
        let _ = std::fs::remove_dir_all(&at);
        // the tool runs from it even when no file is copied: a missing directory fails its start as "No such file"
        std::fs::create_dir_all(&at).map_err(|e| format!("{}: {e}", at.display()))?;
        neutralised(given, &cwd, &at, &c.neutralise)?;
        Ok((at, Some(mirror)))
    }

    /// The reader's reading of the output (`run_dir`: where it ran; `mirror`: the copies'), the hits the rule keeps.
    fn read(
        &self,
        r: &Reader,
        out: &ToolOutput,
        files: &[String],
        (run_dir, mirror): (&str, Option<PathBuf>),
    ) -> Ended {
        let exec = self.exec;
        let report = match &r.report {
            ReportFile::Output => None,
            ReportFile::Forge | ReportFile::Named(_) => std::fs::read_to_string(self.report).ok(),
        };
        // the copies stand at their unit-relative paths
        let copies: Vec<PathBuf> = std::iter::once(exec.root.to_path_buf()).chain(mirror).collect();
        let ctx = ReadContext {
            tool: &self.bound.resolved().tool,
            root: exec.repo,
            copies: &copies,
            scratch: Some(exec.scratch),
            dir: Some(run_dir),
            file: files.first().filter(|_| r.each == Each::File).map(String::as_str),
            report: report.as_deref(),
            diagnostics: Some(&self.bound.spec().diagnostics),
            errors: self.bound.spec().errors.as_ref(),
        };
        let hits = match forge_tools::read::read(r, out, &ctx) {
            ReadOutcome::Hits(hits) => hits,
            ReadOutcome::Skipped(note) => return Ended::Skipped(Skip::Unavailable(note)),
        };
        let kept = r.keep.as_deref().map(|entry| data_list(exec, entry));
        let listed = |h: &&Hit| kept.as_ref().is_none_or(|k| h.code.as_ref().is_some_and(|c| k.contains(c)));
        let once = |h: &&Hit| h.once == Once::Each || self.job.reads == Reads::First;
        let hits: Vec<&Hit> = hits.iter().filter(listed).filter(|h| self.keeps(h)).filter(once).collect();
        let keyed = r
            .attribute
            .as_ref()
            .filter(|a| a.rerun)
            .map(|a| Keyed { keys: hits.iter().map(|h| attribution_key(&a.key, h)).collect(), no_base: a.no_base });
        Ended::Read(Readout {
            // the reader made the paths the repository's (06.77)
            findings: hits.iter().map(|h| self.finding(h, false)).collect(),
            status: out.code().unwrap_or(-1),
            output: out.both(),
            attribution: Attribution::ByFile,
            read: Reading::Decided,
            keyed,
        })
    }

    /// The output read as plain diagnostics (06.80).
    fn plain(&self, out: &ToolOutput) -> Ended {
        let output = out.both();
        let hits = read_plain(&self.bound.spec().diagnostics, &output);
        let findings: Vec<Finding> = hits.iter().filter(|h| self.keeps(h)).map(|h| self.finding(h, true)).collect();
        // Diagnostics left out by their codes account for the failure: it is read, not unread (08.47).
        let read = if findings.len() < hits.len() { Reading::Decided } else { Reading::Plain };
        let status = out.code().unwrap_or(-1);
        Ended::Read(Readout { findings, status, output, attribution: Attribution::ByFile, read, keyed: None })
    }

    /// A run that gave no output to read: past the run's budget, past its own timeout, not started, or failed.
    fn failed(&self, f: RunFailure) -> Ended {
        match f {
            RunFailure::TimedOut { .. } if self.timeout < self.own => {
                Ended::Skipped(Skip::BudgetSpent(self.exec.policy.budget))
            }
            RunFailure::TimedOut { .. } => Ended::TimedOut { after: self.own, output: String::new() },
            f @ RunFailure::CouldNotStart { .. } => Ended::Skipped(Skip::CouldNotStart(f.to_string())),
            f => Ended::Failed(f.note()),
        }
    }

    /// Whether the rule and the bound operation keep a hit's code.
    fn keeps(&self, h: &Hit) -> bool {
        self.job.codes.keeps(h.code.as_deref()) && self.bound.keeps(h.code.as_deref())
    }

    /// A hit as the rule's finding: its code as the tool's version spells it; with `map`, its path made the
    /// repository's (a plain diagnostic's, which no reader mapped).
    fn finding(&self, hit: &Hit, map: bool) -> Finding {
        let (exec, job, tool) = (self.exec, self.job, &self.bound.resolved().tool);
        let mut f = hit.finding(job.rule.id.clone());
        if let Some(loc) = f.location.as_mut().filter(|_| map) {
            loc.path = repo_path(exec, job, &loc.path);
        }
        if let (Some(code), Some(spec)) = (&f.code, exec.tools.spec(tool))
            && let Ok(Some(version)) = exec.tools.resolve(&job.unit.dir, tool).map(|r| r.version)
        {
            f.code = Some(forge_tools::ops::canonical_code(spec, code, &version));
        }
        f
    }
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
        let (src, dst) = (run_dir.join(f), mirror.join(f));
        let texts = texts.iter().map(|(a, b)| (a.as_str(), b.as_str()));
        forge_core::fs::copy_replacing(&src, &dst, texts).map_err(|(p, e)| format!("{}: {e}", p.display()))?;
        out.push(dst.display().to_string());
    }
    Ok(out)
}

/// A finding's attribution key: the reader's template over its fields, never its line (06.83).
fn attribution_key(template: &str, hit: &Hit) -> String {
    forge_core::template::render(template, |n| {
        hit.fields.get(n).cloned().or_else(|| match n {
            "path" | "file" => Some(hit.path.clone().unwrap_or_default()),
            "code" => Some(hit.code.clone().unwrap_or_default()),
            "message" => Some(hit.message.clone()),
            _ => Some(String::new()),
        })
    })
}
