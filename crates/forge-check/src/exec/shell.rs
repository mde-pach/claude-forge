//! Shell actions (04.73, 04.74, 04.130): `sh -c` from the unit's directory, the declared tools on its PATH, Forge's
//! values only through placeholders, expanded and shell-quoted; exit 0 passes, 1 reports, 77 skips, anything else is
//! Forge's failure.

use forge_core::ids::{OpName, ToolId};
use forge_core::output::{Finding, Location, Position, Severity};
use forge_core::pattern::{self, Fixed};
use forge_core::shell::quote;
use forge_core::world::proc::{ExitStatus, Invocation};
use forge_packs::model::shell::{Script, ShellHole};
use forge_tools::config::says::LayerSays;
use forge_tools::run_files::{lay, prepared};
use forge_tools::{OpCall, OpInputs};

use super::action::{Budget, Ended, Performed, Reading, Readout, command_line, repo_path};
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

/// Runs a shell action.
pub(crate) fn run(exec: &Exec<'_>, job: &Job<'_>, script: &Script, budget: Budget<'_>) -> Performed {
    let Budget { files, timeout, own } = budget;
    let text = match expand(exec, job, script, files) {
        Ok(t) => t,
        Err(skip) => {
            return Performed { ended: Ended::Skipped(skip), command: String::new(), notes: Vec::new() };
        }
    };
    let command = command_line(&job.unit.dir, &text);
    let path = match tool_path(exec, job, &script.path) {
        Ok(p) => p,
        Err(skip) => {
            return Performed { ended: Ended::Skipped(skip), command, notes: Vec::new() };
        }
    };
    let inv = exec.env.iter().fold(
        Invocation::new("sh").arg("-c").arg(&text).cwd(exec.unit_dir(&job.unit.dir)).env("PATH", path).timeout(timeout),
        |inv, (name, value)| inv.env(name, value),
    );
    let out = match exec.world.proc.run(&inv) {
        Ok(o) => o,
        Err(e) => {
            return Performed { ended: Ended::Skipped(Skip::CouldNotStart(e.to_string())), command, notes: Vec::new() };
        }
    };
    let stdout = out.stdout_text();
    let both = format!("{stdout}{}", out.stderr_text());
    let ended = match out.status {
        ExitStatus::TimedOut if timeout < own => Ended::Skipped(Skip::BudgetSpent(exec.policy.budget)),
        ExitStatus::TimedOut => Ended::TimedOut { after: own, output: both },
        ExitStatus::Exited(0) => Ended::Read(Readout {
            findings: Vec::new(),
            status: 0,
            output: both,
            attribution: forge_sdk::action::Attribution::ByFile,
            read: Reading::Decided,
            keyed: None,
            layer: LayerSays::default(),
            notes: Vec::new(),
        }),
        ExitStatus::Exited(SKIP_STATUS) => {
            let why = stdout.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("no reason given").to_owned();
            Ended::Skipped(Skip::ByAction(why))
        }
        ExitStatus::Exited(FOUND_STATUS) => {
            let mut findings = lines(exec, job, &both);
            if findings.is_empty() {
                findings.push(Finding::new(
                    job.rule.id.clone(),
                    Severity::Error,
                    super::action::excerpt(&both, usize::MAX),
                ));
            }
            Ended::Read(Readout {
                findings,
                status: FOUND_STATUS,
                output: both,
                attribution: forge_sdk::action::Attribution::ByFile,
                // the lines of a shell command are an unread output (08.47)
                read: Reading::Plain,
                keyed: None,
                layer: LayerSays::default(),
                notes: Vec::new(),
            })
        }
        ExitStatus::Exited(status) | ExitStatus::Signalled(status) => {
            // what its output says, never a line picked by position (06.73)
            let why = forge_core::failure::reason(&out.stderr_text(), &stdout, None);
            Ended::Failed(super::action::failure(job, format!("the shell command exited {status} ({why})")))
        }
    };
    Performed { ended, command, notes: Vec::new() }
}

/// The findings of a shell command's output (04.74): `path:line[:col] message` lines, and `path: message` lines whose
/// path is a file; any other line ends the finding before it.
fn lines(exec: &Exec<'_>, job: &Job<'_>, text: &str) -> Vec<Finding> {
    let is_file = |p: &str| exec.unit_dir(&job.unit.dir).join(p).is_file();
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
            let location = Location { path: repo_path(exec, job, path), position: None };
            out.push(Finding::new(job.rule.id.clone(), Severity::Error, message).at(location));
            continue;
        }
        match caps {
            Some(c) => {
                let path = c.name("path").map_or("", |m| m.as_str());
                let line = c.name("line").and_then(|m| m.as_str().parse().ok()).unwrap_or(1);
                let column = c.name("column").and_then(|m| m.as_str().parse().ok());
                let message = c.name("message").map_or("", |m| m.as_str()).trim();
                let message = if message.is_empty() { job.rule.description.clone() } else { message.to_owned() };
                let location = Location { path: repo_path(exec, job, path), position: Some(Position { line, column }) };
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
pub(crate) fn expand(exec: &Exec<'_>, job: &Job<'_>, script: &Script, files: &[String]) -> Result<String, Skip> {
    let unit = &job.unit;
    script.text.try_fill(|hole| {
        Ok(match hole {
            ShellHole::Files => quoted_list(files.iter().map(|f| unit.relative(f))),
            ShellHole::File => quote(&files.first().map(|f| unit.relative(f)).unwrap_or_default()),
            ShellHole::Base => quote(&exec.base_copies()?.join(&unit.dir).to_string_lossy()),
            ShellHole::Tmp => quote(&exec.scratch.to_string_lossy()),
            ShellHole::StateDir => quote(&state_dir(exec, job)?.to_string_lossy()),
            ShellHole::Role(role) => {
                let files = unit.roles.get(role.as_str()).map(|files| files.join("\n"));
                quote(&files.unwrap_or_default())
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
    lay(&scratch, &prepared(bound.decl(), &[], &exec.unit_dir(&job.unit.dir)))
        .map_err(|e| Skip::CouldNotStart(e.to_string()))?;
    let base = base.map(|b| b.to_string_lossy().into_owned());
    let inputs = OpInputs { state_dir, base, scratch: Some(scratch), ..OpInputs::default() };
    let words: Vec<String> = bound.resolved().argv.iter().cloned().chain(bound.words(&inputs)).collect();
    Ok(forge_core::shell::join(&words))
}

/// The PATH of a shell action: a directory holding one launcher per declared tool, then the runner's search path.
pub(crate) fn tool_path(exec: &Exec<'_>, job: &Job<'_>, tools: &[ToolId]) -> Result<String, Skip> {
    let search = exec.tools.runner().search().value();
    if tools.is_empty() {
        return Ok(search);
    }
    let bin = exec.scratch_dir("bin", &job.unit.dir);
    for t in tools {
        let resolved = exec.tools.resolve(&job.unit.dir, t).map_err(|u| Skip::Unavailable(u.note()))?;
        forge_core::shell::write_launcher(&bin.join(t.as_str()), &resolved.argv)
            .map_err(|e| Skip::CouldNotStart(e.to_string()))?;
    }
    Ok(format!("{}:{search}", bin.display()))
}
