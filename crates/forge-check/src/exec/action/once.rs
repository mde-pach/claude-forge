//! One run of a bound tool operation (06 Formats, "Runs"): from the unit's directory, one of its directories or a
//! directory of Forge's copies; its output read by the operation's findings.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use forge_core::hash::short;
use forge_core::output::{Finding, Severity};
use forge_model::UnitId;
use forge_packs::model::items::Takes;
use forge_packs::model::support::Formats;
use forge_packs::model::tool_release::falls_under;
use forge_sdk::action::{Attribution, BaseRun};
use forge_tools::config::says::LayerSays;
use forge_tools::ops::Copies;
use forge_tools::output::ToolOutput;
use forge_tools::read::{Hit, ReadContext, ReadOutcome};
use forge_tools::run_files::{lay, prepared};
use forge_tools::runner::RunFailure;
use forge_tools::{BoundOp, OpInputs, OpOutcome};

use super::{Ended, Keyed, Reading, Readout, command_line};
use crate::exec::{Exec, Job, finding_at};
use crate::outcome::Skip;

/// One run of a bound operation.
pub(super) struct One<'b> {
    pub(super) exec: &'b Exec<'b>,
    pub(super) job: &'b Job<'b>,
    pub(super) bound: &'b BoundOp,
    /// The findings the rule takes.
    pub(super) takes: &'b Takes,
    /// The codes the run is told: those of every rule that shares it (06.72); empty for one that takes every finding.
    pub(super) told: &'b [String],
    /// Of them, the rule's.
    pub(super) own_codes: &'b BTreeSet<String>,
    /// The scratch directory of the rule's runs of the operation.
    pub(super) work: &'b Path,
    pub(super) state_dir: Option<&'b Path>,
    /// The configuration its tool is given in a scratch run (08.26).
    pub(super) config: Option<&'b Path>,
    pub(super) timeout: Duration,
    pub(super) own: Duration,
    /// The directory it runs from, unit-relative (`""`: the unit's).
    pub(super) sub: &'b str,
}

impl One<'_> {
    /// Runs the operation once on `files` and reads its output; the command line it ran.
    pub(super) fn run(&self, files: &[String]) -> (Ended, String) {
        let (exec, job) = (self.exec, self.job);
        let sub = self.sub;
        let in_sub = |f: String| forge_core::relpath::within(sub, &f).map_or_else(|| f.clone(), str::to_owned);
        // the run's directory, repository-relative: the unit's, or the one of its files or of its project
        let run_dir = job.unit.repo_path(sub);
        let given: Vec<String> = files.iter().map(|f| in_sub(job.unit.relative(f))).collect();
        let cwd = exec.unit_dir(&run_dir);
        let op = self.bound.decl();
        // what is no text is not the operation's to read
        let text = files.first().filter(|_| op.reads_stdin());
        let text = text.and_then(|f| std::fs::read_to_string(exec.root.join(f)).ok());
        let laid = prepared((self.bound.spec(), op), self.told, (exec.root, &job.unit.dir));
        // rules that each take their codes of the same run share it (06.72): it has a directory of its own
        let shared = (!self.told.is_empty()).then(|| {
            let asked = (exec.moment(), &run_dir, (&self.bound.resolved().tool, self.bound.op()), &given, &laid);
            short(format!("{asked:?}{:?}{:?}", self.bound.args(), self.bound.selected()).as_bytes())
        });
        let scratch = match &shared {
            Some(run) => exec.scratch_dir(&format!("shared/{run}"), &job.unit.dir),
            None => self.work.to_path_buf(),
        };
        // Forge's copies stand at their paths under it (06 Formats, "Runs")
        let mirror = op.copies.as_ref().map(|c| {
            let copies = scratch.join("copies");
            let dir = copies.join(sub);
            (copies, Copies { hide: c.hide.clone(), dir })
        });
        let inputs = OpInputs {
            files: given,
            base: exec.coverage.change().map(|c| c.base_copies.to_string_lossy().into_owned()),
            scratch: Some(scratch.clone()),
            state_dir: self.state_dir.map(Path::to_path_buf),
            stdin: text.clone().map(String::into_bytes),
            cwd: Some(cwd.clone()),
            timeout: self.timeout.min(exec.deadline.saturating_duration_since(std::time::Instant::now())),
            unit: Some(job.unit.dir.clone()),
            overlay: exec.overlay.map(<[_]>::to_vec),
            copies: mirror.as_ref().map(|(_, c)| c.clone()),
            config: self.config.map(Path::to_path_buf),
        };
        let runner = exec.tools.runner().in_tree(exec.env);
        let command = command_line(&job.unit.dir, &self.bound.invocation(&runner, &inputs).display());
        let run = || lay(&scratch, &laid).map(|()| self.bound.run(&runner, &inputs)).map_err(|e| e.to_string());
        let outcome = match shared {
            Some(key) => exec.shared.outcomes.get(key, run),
            None => run(),
        };
        let ended = match outcome {
            Ok(OpOutcome::Ran(out)) => {
                let changed =
                    mirror.iter().flat_map(|(_, copies)| copies.changed(&cwd, &inputs.files)).collect::<Vec<_>>();
                let copies = mirror.as_ref().map(|(m, _)| m.as_path());
                self.read(&out, (files, text.as_deref(), &changed), (&run_dir, &scratch, copies))
            }
            Ok(OpOutcome::Usage(u)) => Ended::Skipped(Skip::Unavailable(u.note())),
            Ok(OpOutcome::Failed(f)) => self.failed(f),
            Ok(OpOutcome::Unserved(why)) => Ended::Skipped(Skip::Unserved(why)),
            Err(why) => Ended::Skipped(Skip::CouldNotStart(why)),
        };
        (ended, command)
    }

    /// What the operation's findings read in the output (`run_dir`: where it ran; `mirror`: the copies'), of which the
    /// rule takes its own; an operation without findings is judged by its status, its output what it says; one that
    /// prints `text`, its file, formatted, by whether that is another text (04.79).
    fn read(
        &self,
        out: &ToolOutput,
        (files, text, changed): (&[String], Option<&str>, &[&str]),
        (run_dir, scratch, mirror): (&str, &Path, Option<&Path>),
    ) -> Ended {
        let (exec, op) = (self.exec, self.bound.decl());
        let mut readout = Readout {
            findings: Vec::new(),
            status: out.code().unwrap_or(-1),
            output: out.both(),
            attribution: Attribution::ByFile,
            read: Reading::Plain,
            keyed: None,
            layer: LayerSays::default(),
            notes: Vec::new(),
            beside: Vec::new(),
        };
        if op.formats == Some(Formats::Stdin) && out.code() == Some(0) {
            let badly = !out.stdout.is_empty() && text.is_some_and(|text| text != out.stdout);
            let at = files.first().filter(|_| badly);
            let finding = |f| finding_at(&self.job.rule.id, Severity::Error, f, None, self.job.says().to_owned());
            readout.findings.extend(at.map(|f| finding(f)));
            readout.read = Reading::Decided;
            return Ended::Read(readout);
        }
        let of_copies = op.copies.as_ref().map(|_| Arc::default());
        let Some(findings) = op.findings.clone().or(of_copies) else { return Ended::Read(readout) };
        // the copies stand at their unit-relative paths
        let copies: Vec<PathBuf> =
            std::iter::once(exec.root.to_path_buf()).chain(mirror.map(Path::to_path_buf)).collect();
        let ctx = ReadContext {
            copies: &copies,
            changed,
            scratch: Some(scratch),
            dir: Some(run_dir),
            file: files.first().filter(|_| op.takes_a_file()).map(String::as_str),
            ..ReadContext::of(self.bound, exec.repo)
        };
        let mut hits = match forge_tools::read::read(&findings, out, &ctx) {
            ReadOutcome::Hits(hits, unread) => {
                readout.notes.extend(unread);
                hits
            }
            ReadOutcome::Unread => return Ended::Read(readout),
            ReadOutcome::Skipped(note) => return Ended::Skipped(Skip::Unavailable(note)),
        };
        let reported = hits.len();
        readout.layer = LayerSays::take(&mut hits);
        hits.retain(|h| self.takes(h));
        // Findings left out by their codes account for the failure: it is read, not unread (08.47).
        // A changed copy is what the run found, whatever its status.
        if findings.exits.is_some() || hits.len() < reported || !changed.is_empty() {
            readout.read = Reading::Decided;
        }
        readout.keyed = self.takes.only_new.then(|| Keyed {
            keys: hits.iter().map(|h| Some(h.key(&findings.same_as))).collect(),
            new_file_advice: self.takes.new_file_advice,
            base: BaseRun::OnTree,
        });
        readout.findings = hits.iter().map(|h| self.finding(h)).collect();
        Ended::Read(readout)
    }

    /// A run that gave no output to read: past the run's budget, past its own timeout, not started, or failed.
    fn failed(&self, f: RunFailure) -> Ended {
        match f {
            RunFailure::TimedOut { .. } if self.timeout < self.own => {
                Ended::Skipped(Skip::BudgetSpent(self.exec.policy.budget))
            }
            RunFailure::TimedOut { .. } => Ended::TimedOut { after: self.own, output: String::new() },
            f @ RunFailure::CouldNotStart { .. } => Ended::Skipped(Skip::CouldNotStart(f.to_string())),
            // a tool's failure in a rule run is about the rule (08.33)
            f => Ended::Failed(f.note().about(&self.job.rule.id)),
        }
    }

    /// Whether a hit is the rule's: of the codes it takes, and in a scratch run of those switched on. One that says the
    /// tool could not read the file is about every code (06.72).
    fn takes(&self, h: &Hit) -> bool {
        let code = self.code(h);
        let taken = |codes: &Vec<String>| code.as_ref().is_some_and(|code| codes.contains(code));
        let ours = self.job.codes.keeps(code.as_deref()) && self.takes.codes.as_ref().is_none_or(taken);
        h.unread || ours || self.takes_unnamed(h)
    }

    /// Whether a hit whose code no rule of the run names is the rule's (06.173): it is that of the rules that name the
    /// closest group its code falls under; without one, a tool told only their codes found it for one of them, so it
    /// is every rule's.
    fn takes_unnamed(&self, h: &Hit) -> bool {
        let code = self.code(h).unwrap_or_default();
        if self.told.is_empty() || self.told.contains(&code) || self.is_off(h, &code) {
            return false;
        }
        let closest = self.told.iter().filter(|told| falls_under(&code, told)).max_by_key(|told| told.len());
        closest.map_or(self.bound.decl().is_told_codes(), |group| self.own_codes.contains(group))
    }

    /// Whether a pack switches `code`, a hit's, off where its file is (04.47).
    fn is_off(&self, h: &Hit, code: &str) -> bool {
        let plan = self.exec.plan;
        let at = h.path.as_ref().or(self.job.files.first()).map_or(UnitId::ROOT, |f| plan.facts().units().of_path(f));
        plan.activation().is_off(self.exec.catalog, (&self.bound.spec().id, at), code)
    }

    /// A hit's code as the tool file writes it, whatever its release calls it (06.54).
    fn code(&self, h: &Hit) -> Option<String> {
        let code = h.code.as_ref()?;
        let version = self.bound.resolved().version.as_ref();
        Some(version.map_or(code.as_str(), |v| self.bound.spec().codes.canonical(code, v)).to_owned())
    }

    /// A hit as the rule's finding.
    fn finding(&self, hit: &Hit) -> Finding {
        let mut f = hit.finding(self.job.rule.id.clone());
        if f.message.is_empty() {
            self.job.says().clone_into(&mut f.message);
        }
        f.code = self.code(hit);
        f.unread |= self.takes_unnamed(hit);
        f
    }
}
