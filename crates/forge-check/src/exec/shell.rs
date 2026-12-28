//! Shell actions (04.73, 04.74, 04.130): `sh -c` from the directory of its run, Forge's values only through
//! placeholders, expanded and shell-quoted; exit 0 passes, 1 reports, 77 skips, anything else is Forge's failure. One
//! that says its `findings` is read as a tool's operation is.

use std::path::Path;

use forge_core::ids::{OpName, ToolId};
use forge_core::output::{Finding, Location, Note, Position, Severity};
use forge_core::pattern::{self, Fixed};
use forge_core::relpath::seen_from;
use forge_core::shell::quote;
use forge_core::world::proc::{ExitStatus, Invocation};
use forge_packs::model::shell::{Script, ShellHole};
use forge_packs::model::support::InEach;
use forge_tools::config::says::LayerSays;
use forge_tools::output::ToolOutput;
use forge_tools::read::{ReadContext, ReadOutcome};
use forge_tools::run_files::{lay, prepared};
use forge_tools::{OpCall, OpInputs};

use super::action::{Budget, Ended, Performed, Reading, Readout, command_line, groups, repo_path};
use super::{Exec, Job};
use crate::outcome::Skip;

/// A line `path:line[:col] message` (04.74).
static LOCATION_LINE: Fixed =
    pattern::fixed(r"^(?P<path>[^:\s][^:]*?):(?P<line>[0-9]+)(?::(?P<column>[0-9]+))?:?\s*(?P<message>.*)$");
/// A line `path: message` about a whole file, when `path` is a file of the unit (04.74).
static FILE_LINE: Fixed = pattern::fixed(r"^(?P<path>[^:\s][^:]*?): (?P<message>.*)$");

/// The exit status that skips the enforcement for this run (04.130).
const SKIP_STATUS: i32 = 77;
/// The exit status that reports findings.
const FOUND_STATUS: i32 = 1;

/// One run of a shell action: its files, and the directory it runs from, repository-relative.
struct One<'a> {
    files: &'a [String],
    dir: &'a str,
    /// The file, when it is run in each.
    file: Option<&'a str>,
    /// Whether it is run in each directory of its files.
    of_dir: bool,
}

/// Runs a shell action, once in each of what `in_each` says.
pub(crate) fn run(
    exec: &Exec<'_>,
    job: &Job<'_>,
    (script, in_each): (&Script, Option<&InEach>),
    budget: Budget<'_>,
) -> Result<Performed, Skip> {
    let each = matches!(in_each, Some(InEach::File | InEach::Directory));
    // one that names files, or runs in each of them, is given the rule's when nothing else is
    let files = match budget.files {
        [] if each || script.takes_files() => job.files.as_slice(),
        given => given,
    };
    let runs = groups(job, in_each, files.to_vec()).into_iter().map(|(files, sub)| {
        let dir = job.unit.repo_path(&sub);
        let file = files.first().filter(|_| in_each == Some(&InEach::File)).map(String::as_str);
        once(
            exec,
            job,
            script,
            &One { files: &files, dir: &dir, file, of_dir: in_each == Some(&InEach::Directory) },
            budget,
        )
    });
    let runs = runs.collect::<Result<Vec<_>, _>>()?;
    Ok(runs.into_iter().reduce(Performed::then).unwrap_or_else(|| Performed::ended(Ended::NothingToRead)))
}

/// Runs a shell action once.
fn once(exec: &Exec<'_>, job: &Job<'_>, script: &Script, one: &One<'_>, budget: Budget<'_>) -> Result<Performed, Skip> {
    let Budget { timeout, own, .. } = budget;
    // the time left, of the budget the runs before it spent
    let timeout = exec.timeout(timeout)?;
    let scratch = exec.emptied_dir(&format!("{}/{:?}", job.rule.id, job.part), one.dir);
    let scratch = scratch.map_err(|e| Skip::CouldNotStart(e.to_string()))?;
    let text = expand(exec, job, script, (one, &scratch))?;
    let command = command_line(one.dir, &text);
    let path = exec.tools.runner().search().value();
    let inv = exec.env.iter().fold(
        Invocation::new("sh").arg("-c").arg(&text).cwd(exec.unit_dir(one.dir)).env("PATH", path).timeout(timeout),
        |inv, (name, value)| inv.env(name, value),
    );
    let out = exec.world.proc.run(&inv).map_err(|e| Skip::CouldNotStart(e.to_string()))?;
    let stdout = out.stdout_text();
    let both = format!("{stdout}{}", out.stderr_text());
    // the lines of a shell command are an unread output (08.47)
    let read = |findings, status, read, unread: Option<Note>| {
        Ended::Read(Readout {
            findings,
            status,
            output: both.clone(),
            attribution: forge_sdk::action::Attribution::ByFile,
            read,
            keyed: None,
            layer: LayerSays::default(),
            notes: unread.into_iter().collect(),
            beside: Vec::new(),
        })
    };
    // a failure nothing is read of is its output (04.130)
    let unread =
        || one.about(Finding::new(job.rule.id.clone(), Severity::Error, super::action::excerpt(&both, usize::MAX)));
    let ended = match (out.status, &script.findings) {
        (ExitStatus::TimedOut, _) if timeout < own => Ended::Skipped(Skip::BudgetSpent(exec.policy.budget)),
        (ExitStatus::TimedOut, _) => Ended::TimedOut { after: own, output: both },
        (ExitStatus::Exited(SKIP_STATUS), _) => {
            let why = stdout.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("no reason given").to_owned();
            Ended::Skipped(Skip::ByAction(why))
        }
        (_, Some(findings)) => {
            let ctx = ReadContext {
                tool: None,
                root: exec.repo,
                copies: &[exec.root.to_path_buf()],
                changed: &[],
                scratch: Some(&scratch),
                dir: Some(one.dir),
                file: one.file,
                errors: None,
                not_ready: &[],
            };
            let out = ToolOutput::of(&out);
            match forge_tools::read::read(findings, &out, &ctx) {
                ReadOutcome::Hits(hits, unread) => {
                    let found = hits.iter().map(|h| {
                        let mut f = h.finding(job.rule.id.clone());
                        if f.message.is_empty() {
                            job.says().clone_into(&mut f.message);
                        }
                        f
                    });
                    read(found.collect(), out.code().unwrap_or(-1), Reading::Decided, unread)
                }
                // its `exits` are always said (04.74)
                _ if findings
                    .exits
                    .as_ref()
                    .is_some_and(|e| out.code().is_some_and(|code| e.found.contains(&code))) =>
                {
                    read(vec![unread()], FOUND_STATUS, Reading::Plain, None)
                }
                ReadOutcome::Unread => read(Vec::new(), FOUND_STATUS, Reading::Plain, None),
                ReadOutcome::Skipped(note) => Ended::Skipped(Skip::Unavailable(note)),
            }
        }
        (ExitStatus::Exited(0), None) => read(Vec::new(), 0, Reading::Decided, None),
        (ExitStatus::Exited(FOUND_STATUS), None) => {
            let mut findings: Vec<Finding> = lines(exec, job, one, &both).into_iter().map(|f| one.about(f)).collect();
            if findings.is_empty() {
                findings.push(unread());
            }
            read(findings, FOUND_STATUS, Reading::Plain, None)
        }
        (ExitStatus::Exited(status) | ExitStatus::Signalled(status), None) => {
            // what its output says, never a line picked by position (06.73)
            let why = forge_core::failure::reason(&out.stderr_text(), &stdout, None);
            Ended::Failed(super::action::failure(job, format!("the shell command exited {status} ({why})")))
        }
    };
    Ok(Performed { ended, command, notes: Vec::new() })
}

impl One<'_> {
    /// A finding that names no path is about the file, or the directory, of its run (04.75).
    fn about(&self, mut finding: Finding) -> Finding {
        if finding.location.is_some() {
            return finding;
        }
        match self.file {
            Some(file) => finding.at(Location::file(file.to_owned())),
            None => {
                if self.of_dir && !self.dir.is_empty() {
                    finding.message = format!("{}: {}", self.dir, finding.message);
                }
                finding
            }
        }
    }
}

/// The findings of a shell command's output (04.74): `path:line[:col] message` lines, and `path: message` lines whose
/// path is a file; any other line ends the finding before it.
fn lines(exec: &Exec<'_>, job: &Job<'_>, one: &One<'_>, text: &str) -> Vec<Finding> {
    let is_file = |p: &str| exec.unit_dir(one.dir).join(p).is_file();
    let mut out: Vec<Finding> = Vec::new();
    for raw in text.lines() {
        if raw.trim().is_empty() {
            continue;
        }
        let caps = LOCATION_LINE.captures(raw);
        let whole_file = caps.is_none().then(|| FILE_LINE.captures(raw)).flatten();
        if let Some(c) = whole_file.filter(|c| c.name("path").is_some_and(|m| is_file(m.as_str()))) {
            let path = c.name("path").map_or("", |m| m.as_str());
            let message = c.name("message").map_or("", |m| m.as_str()).trim().to_owned();
            let location = Location { path: repo_path(exec, one.dir, path), position: None };
            out.push(Finding::new(job.rule.id.clone(), Severity::Error, message).at(location));
            continue;
        }
        match caps {
            Some(c) => {
                let path = c.name("path").map_or("", |m| m.as_str());
                let line = c.name("line").and_then(|m| m.as_str().parse().ok()).unwrap_or(1);
                let column = c.name("column").and_then(|m| m.as_str().parse().ok());
                let message = c.name("message").map_or("", |m| m.as_str()).trim();
                let message = if message.is_empty() { job.says().to_owned() } else { message.to_owned() };
                let location =
                    Location { path: repo_path(exec, one.dir, path), position: Some(Position { line, column }) };
                out.push(Finding::new(job.rule.id.clone(), Severity::Error, message).at(location));
            }
            None => match out.last_mut() {
                Some(last) => {
                    last.message.push('\n');
                    last.message.push_str(raw.trim_end());
                }
                None => out.push(Finding::new(job.rule.id.clone(), Severity::Error, raw.trim().to_owned())),
            },
        }
    }
    out
}

/// The script with its placeholders expanded and quoted (04.73).
fn expand(exec: &Exec<'_>, job: &Job<'_>, script: &Script, (one, scratch): (&One<'_>, &Path)) -> Result<String, Skip> {
    let unit = &job.unit;
    // a file outside the repository is named by its whole path
    let named = |f: &String| if f.starts_with('/') { f.clone() } else { seen_from(one.dir, f) };
    script.text.try_fill(|hole| {
        Ok(match hole {
            ShellHole::Files => quoted_list(one.files.iter().map(named)),
            ShellHole::File => quote(&one.files.first().map(named).unwrap_or_default()),
            ShellHole::Base => quote(&exec.base_copies()?.join(one.dir).to_string_lossy()),
            ShellHole::Scratch => quote(&scratch.to_string_lossy()),
            ShellHole::StateDir => quote(&state_dir(exec, job)?.to_string_lossy()),
            ShellHole::Role(role) => {
                let files = unit.roles.get(role.as_str()).into_iter().flatten();
                quote(&files.map(|f| named(&unit.repo_path(f))).collect::<Vec<_>>().join("\n"))
            }
            ShellHole::Fact(fact) => quote(unit.facts.get(fact.as_str()).map_or("", String::as_str)),
            ShellHole::Setting(key) => {
                let of_pack = job.rule.provenance.owner.pack().and_then(|p| exec.settings.get(p));
                quote(&of_pack.and_then(|s| key.get(s)).map(forge_core::keypath::text).unwrap_or_default())
            }
            ShellHole::Op(tool, op) => op_line(exec, job, tool, op)?,
        }
        .into())
    })
}

fn quoted_list(items: impl IntoIterator<Item = String>) -> String {
    items.into_iter().map(|i| quote(&i)).collect::<Vec<_>>().join(" ")
}

/// The rule's state directory (04.131), created.
pub(crate) fn state_dir(exec: &Exec<'_>, job: &Job<'_>) -> Result<std::path::PathBuf, Skip> {
    let dir = exec.world.home.rule_state_dir(exec.repo_id, &job.rule.id);
    forge_core::fs::private_dir(&dir).map_err(|e| Skip::CouldNotStart(e.to_string()))?;
    Ok(dir)
}

/// `{op:<tool>/<op>}`: the operation's resolved command line.
fn op_line(exec: &Exec<'_>, job: &Job<'_>, tool: &ToolId, op: &OpName) -> Result<String, Skip> {
    let call = OpCall { tool: tool.clone(), op: op.clone(), args: Vec::new() };
    let bound = exec.tools.bind(&job.unit.dir, &call).map_err(|r| Skip::Unavailable(r.note()))?;
    let state_dir = bound.keeps_state().then(|| state_dir(exec, job)).transpose()?;
    let base = bound.reads_base().then(|| exec.base_copies()).transpose()?;
    let scratch = exec.scratch_dir(&format!("{}/{tool}/{op}", job.rule.id), &job.unit.dir);
    lay(&scratch, &prepared((bound.spec(), bound.decl()), &[], (exec.root, &job.unit.dir)))
        .map_err(|e| Skip::CouldNotStart(e.to_string()))?;
    let base = base.map(|b| b.to_string_lossy().into_owned());
    let inputs = OpInputs { state_dir, base, scratch: Some(scratch), ..OpInputs::default() };
    Ok(forge_core::shell::join(&bound.command_line(&inputs)))
}
