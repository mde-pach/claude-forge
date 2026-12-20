//! Shell actions (04.73, 04.74, 04.130): `sh -c` from the unit's directory, the declared tools on its PATH, Forge's
//! values only through placeholders, expanded and shell-quoted; exit 0 passes, 1 reports, 77 skips, anything else is
//! Forge's failure.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use fancy_regex::Regex;
use forge_core::ids::ToolId;
use forge_core::output::{Finding, Location, Note, NoteKind, NoteSubject, Position, Severity};
use forge_core::shell::quote;
use forge_core::world::proc::{ExitStatus, Invocation};
use forge_tools::{OpCall, OpInputs};

use super::action::{Budget, Ended, Performed, Reading, Readout, command_line};
use super::{Exec, Job};
use crate::outcome::Skip;

/// A shell action as written.
pub(crate) struct Script<'a> {
    pub(crate) text: &'a str,
    pub(crate) tools: &'a [ToolId],
}

/// The exit status that skips the enforcement for this run (04.130).
const SKIP_STATUS: i32 = 77;
/// The exit status that reports findings.
const FOUND_STATUS: i32 = 1;

/// Runs a shell action.
pub(crate) fn run(exec: &Exec<'_>, job: &Job<'_>, script: Script<'_>, budget: Budget<'_>) -> Performed {
    let Budget { files, timeout, own } = budget;
    let text = match expand(exec, job, script.text, files) {
        Ok(t) => t,
        Err(skip) => {
            return Performed { ended: Ended::Skipped(skip), command: String::new(), notes: Vec::new() };
        }
    };
    let command = command_line(&job.unit.dir, &text);
    let path = match tool_path(exec, job, script.tools) {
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
        }),
        ExitStatus::Exited(SKIP_STATUS) => {
            let why = stdout.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("no reason given").to_owned();
            Ended::Skipped(Skip::ByAction(why))
        }
        ExitStatus::Exited(FOUND_STATUS) => {
            let mut findings = lines(job, &both, |p| exec.unit_dir(&job.unit.dir).join(p).is_file());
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
                // lines read without a reader are an unread output (08.47)
                read: Reading::Plain,
                keyed: None,
            })
        }
        ExitStatus::Exited(status) | ExitStatus::Signalled(status) => {
            // what its output says, never a line picked by position (06.73)
            let why = forge_core::failure::reason(&out.stderr_text(), &stdout, None);
            Ended::Failed(
                Note::new(
                    NoteKind::ForgeFailure,
                    format!("{}: the shell command exited {status} ({why})", job.rule.id),
                )
                .about(NoteSubject::Rule(job.rule.id.clone())),
            )
        }
    };
    Performed { ended, command, notes: Vec::new() }
}

fn location_line() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(?P<path>[^:\s][^:]*?):(?P<line>[0-9]+)(?::(?P<column>[0-9]+))?:?\s*(?P<message>.*)$").ok()
    })
    .as_ref()
}

/// A line `path: message` about a whole file, when `path` is a file of the unit (04.74).
fn file_line() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(?P<path>[^:\s][^:]*?): (?P<message>.*)$").ok()).as_ref()
}

/// The findings of a shell command's output (04.74): `path:line[:col] message` lines, and `path: message` lines whose
/// path `is_file`; any other line ends the finding before it.
fn lines(job: &Job<'_>, text: &str, is_file: impl Fn(&str) -> bool) -> Vec<Finding> {
    let mut out: Vec<Finding> = Vec::new();
    for raw in text.lines() {
        if raw.trim().is_empty() {
            continue;
        }
        let caps = location_line().and_then(|re| re.captures(raw).ok().flatten());
        let whole_file = caps.is_none().then(|| file_line().and_then(|re| re.captures(raw).ok().flatten())).flatten();
        if let Some(c) = whole_file.filter(|c| c.name("path").is_some_and(|m| is_file(m.as_str()))) {
            let path = c.name("path").map_or("", |m| m.as_str());
            let message = c.name("message").map_or("", |m| m.as_str()).trim().to_owned();
            let location = Location { path: job.unit.repo_path(path.trim_start_matches("./")), position: None };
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
                let location = Location {
                    path: job.unit.repo_path(path.trim_start_matches("./")),
                    position: Some(Position { line, column }),
                };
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
pub(crate) fn expand(exec: &Exec<'_>, job: &Job<'_>, text: &str, files: &[String]) -> Result<String, Skip> {
    forge_core::template::try_render(text, |name| value(exec, job, name, files))
}

fn quoted_list(items: impl IntoIterator<Item = String>) -> String {
    items.into_iter().map(|i| quote(&i)).collect::<Vec<_>>().join(" ")
}

fn value(exec: &Exec<'_>, job: &Job<'_>, name: &str, files: &[String]) -> Result<Option<String>, Skip> {
    let unit = &job.unit;
    Ok(match name {
        "files" => Some(quoted_list(files.iter().map(|f| unit.relative(f)))),
        "file" => files.first().map(|f| quote(&unit.relative(f))),
        "base" => exec.coverage.change().map(|c| quote(&c.base_copies.join(&unit.dir).to_string_lossy())),
        "tmp" => Some(quote(&exec.scratch.to_string_lossy())),
        "state_dir" => Some(quote(&state_dir(exec, job)?.to_string_lossy())),
        n => {
            if let Some(role) = n.strip_prefix("role:") {
                let files = unit.roles.get(role).cloned().unwrap_or_default();
                Some(quote(&files.iter().map(|f| unit.relative(f)).collect::<Vec<_>>().join("\n")))
            } else if let Some(fact) = n.strip_prefix("fact:") {
                Some(quote(unit.facts.get(fact).map_or("", String::as_str)))
            } else if let Some(key) = n.strip_prefix("setting.") {
                let key = forge_core::keypath::Segments::parse(key).map_err(Skip::DoesNotCompile)?;
                let v = unit.settings.as_ref().and_then(|s| key.get(s));
                Some(quote(&match v {
                    Some(serde_json::Value::String(s)) => s.clone(),
                    Some(serde_json::Value::Null) | None => String::new(),
                    Some(other) => other.to_string(),
                }))
            } else if let Some(op) = n.strip_prefix("op:") {
                Some(op_line(exec, job, op)?)
            } else {
                None
            }
        }
    })
}

/// The rule's state directory (04.131), created.
pub(crate) fn state_dir(exec: &Exec<'_>, job: &Job<'_>) -> Result<std::path::PathBuf, Skip> {
    let dir = exec.rules_state.join(job.rule.id.as_str());
    std::fs::create_dir_all(&dir).map_err(|e| Skip::CouldNotStart(format!("{}: {e}", dir.display())))?;
    Ok(dir)
}

/// `{op:<tool>/<op>}`: the operation's resolved command line.
fn op_line(exec: &Exec<'_>, job: &Job<'_>, text: &str) -> Result<String, Skip> {
    let (tool, op) =
        text.split_once('/').ok_or_else(|| Skip::DoesNotCompile(format!("{{op:{text}}} names no operation")))?;
    let tool = ToolId::parse(tool).map_err(|e| Skip::DoesNotCompile(e.to_string()))?;
    let op = forge_packs::ids::OpName::parse(op).map_err(|e| Skip::DoesNotCompile(e.to_string()))?;
    let bound = exec
        .tools
        .bind(&job.unit.dir, &OpCall { tool, op, args: Vec::new() })
        .map_err(|r| Skip::Unavailable(r.note()))?;
    let mut inputs = OpInputs::default();
    if bound.names("state_dir") {
        inputs.reader.insert("state_dir".to_owned(), state_dir(exec, job)?.to_string_lossy().into_owned());
    }
    let words: Vec<String> = bound.resolved().argv.iter().cloned().chain(bound.words(&inputs)).collect();
    Ok(forge_core::shell::join(&words))
}

/// The PATH of a shell action: a directory holding one launcher per declared tool, then the runner's search path.
pub(crate) fn tool_path(exec: &Exec<'_>, job: &Job<'_>, tools: &[ToolId]) -> Result<String, Skip> {
    let search = exec.tools.runner().search().value();
    if tools.is_empty() {
        return Ok(search);
    }
    let bin = exec.scratch.join("bin").join(job.unit.dir.replace('/', "-"));
    std::fs::create_dir_all(&bin).map_err(|e| Skip::CouldNotStart(format!("{}: {e}", bin.display())))?;
    for t in tools {
        let resolved = exec.tools.resolve(&job.unit.dir, t).map_err(|u| Skip::Unavailable(u.note()))?;
        launcher(&bin.join(t.as_str()), &resolved.argv).map_err(|e| Skip::CouldNotStart(e.to_string()))?;
    }
    Ok(format!("{}:{search}", bin.display()))
}

/// A launcher script running `argv` with the caller's arguments.
fn launcher(path: &Path, argv: &[String]) -> std::io::Result<PathBuf> {
    let text = format!("#!/bin/sh\nexec {} \"$@\"\n", forge_core::shell::join(argv));
    std::fs::write(path, text)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(path.to_path_buf())
}
