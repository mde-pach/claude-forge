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
use forge_tools::output::ToolOutput;
use forge_tools::read::{ReadContext, ReadOutcome};
use forge_tools::{OpCall, OpInputs};

use super::action::{Budget, Ended, Performed, Reading, command_line};
use super::{Exec, Job};
use crate::outcome::Skip;

/// A shell action as written.
pub(crate) struct Script<'a> {
    pub(crate) text: &'a str,
    pub(crate) tools: &'a [ToolId],
    pub(crate) read: Option<&'a (ToolId, String)>,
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
        ExitStatus::Exited(0) => Ended::Read {
            findings: Vec::new(),
            status: 0,
            output: both,
            attribution: forge_sdk::action::Attribution::ByFile,
            read: Reading::Decided,
            keyed: None,
        },
        ExitStatus::Exited(SKIP_STATUS) => {
            let why = stdout.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("no reason given").to_owned();
            Ended::Skipped(Skip::ByAction(why))
        }
        ExitStatus::Exited(FOUND_STATUS) => match read(exec, job, script.read, &out, &both) {
            Ok((findings, read)) => {
                let findings = if findings.is_empty() {
                    vec![Finding::new(job.rule.id.clone(), Severity::Error, super::action::excerpt(&both, usize::MAX))]
                } else {
                    findings
                };
                Ended::Read {
                    findings,
                    status: FOUND_STATUS,
                    output: both,
                    attribution: forge_sdk::action::Attribution::ByFile,
                    read,
                    keyed: None,
                }
            }
            Err(note) => Ended::Skipped(Skip::Unavailable(note)),
        },
        ExitStatus::Exited(status) | ExitStatus::Signalled(status) => Ended::Failed(
            Note::new(NoteKind::ForgeFailure, format!("{}: the shell command exited {status}", job.rule.id))
                .about(NoteSubject::Rule(job.rule.id.clone())),
        ),
    };
    Performed { ended, command, notes: Vec::new() }
}

/// The findings of a failing shell action: its reader's (`read: <tool>.<reader>`), else lines `path:line[:col]
/// message`, a line naming no location continuing the finding before it (04.74). Lines read without a reader are
/// an unread output ([`Reading::Plain`], 08.47).
fn read(
    exec: &Exec<'_>,
    job: &Job<'_>,
    reader: Option<&(ToolId, String)>,
    out: &forge_core::world::proc::ProcOutput,
    both: &str,
) -> Result<(Vec<Finding>, Reading), Note> {
    if let Some((tool, name)) = reader
        && let Some(spec) = exec.tools.spec(tool)
        && let Some(r) = forge_packs::ids::OpName::parse(name).ok().and_then(|op| spec.readers.get(&op))
    {
        let copies = [exec.root.to_path_buf()];
        let ctx = ReadContext {
            tool,
            root: exec.repo,
            copies: &copies,
            scratch: Some(exec.scratch),
            dir: Some(&job.unit.dir),
            file: None,
            report: None,
            diagnostics: Some(&spec.diagnostics),
        };
        return match r.read(&ToolOutput::of(out), &ctx) {
            ReadOutcome::Hits(hits) => {
                Ok((hits.iter().map(|h| h.finding(job.rule.id.clone())).collect(), Reading::Decided))
            }
            ReadOutcome::Skipped(note) => Err(note),
        };
    }
    Ok((lines(job, both), Reading::Plain))
}

fn location_line() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(?P<path>[^:\s][^:]*?):(?P<line>[0-9]+)(?::(?P<column>[0-9]+))?:?\s*(?P<message>.*)$").ok()
    })
    .as_ref()
}

fn lines(job: &Job<'_>, text: &str) -> Vec<Finding> {
    let mut out: Vec<Finding> = Vec::new();
    for raw in text.lines() {
        if raw.trim().is_empty() {
            continue;
        }
        let caps = location_line().and_then(|re| re.captures(raw).ok().flatten());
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
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let end = after.find(['}', '{', ' ', '\n', '\t']).filter(|e| after.as_bytes()[*e] == b'}' && *e > 0);
        let Some(end) = end else {
            out.push('{');
            rest = after;
            continue;
        };
        let name = &after[..end];
        match value(exec, job, name, files)? {
            Some(v) => out.push_str(&v),
            None => {
                out.push('{');
                out.push_str(name);
                out.push('}');
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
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
        "state_dir" => {
            let dir = exec.rules_state.join(job.rule.id.as_str());
            std::fs::create_dir_all(&dir).map_err(|e| Skip::CouldNotStart(format!("{}: {e}", dir.display())))?;
            Some(quote(&dir.to_string_lossy()))
        }
        n => {
            if let Some(role) = n.strip_prefix("role:") {
                let files = unit.roles.get(role).cloned().unwrap_or_default();
                Some(quote(&files.iter().map(|f| unit.relative(f)).collect::<Vec<_>>().join("\n")))
            } else if let Some(fact) = n.strip_prefix("fact:") {
                Some(quote(unit.facts.get(fact).map_or("", String::as_str)))
            } else if let Some(key) = n.strip_prefix("setting.") {
                let v = unit.settings.as_ref().and_then(|s| key.split('.').try_fold(s, |v, k| v.get(k)));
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
    let words: Vec<String> = bound.resolved().argv.iter().cloned().chain(bound.words(&OpInputs::default())).collect();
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
